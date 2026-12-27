"""Exercise the serial recipe from an existing board build without booting, flashing or rebuilding."""

import io
import subprocess
import sys
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch
from zipfile import ZipFile

from esptool import FatalError

from hardware.release import build, bundle
from hardware.release.tests.check_release import keys
from hardware.release.verify import SLOT, inspect_app


class SerialTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.folder = Path(cls.enterClassContext(TemporaryDirectory()))
        # Use the real package writer, changing only the build step. The IDF output stays read-only.
        data = (build.OUT / "media_puck.bin").read_bytes()
        cls.app = inspect_app(data, signed=False)
        key, cls.public = keys(cls.folder, "disposable")
        with patch.object(build, "build_app", return_value=(cls.app, data)):
            image, cls.recovery = build.package(cls.app.version, cls.app.note, key, cls.public, cls.folder)
        cls.signed = image.read_bytes()
        cls.parts = bundle.serial_parts(build.OUT)

    def test_inspect_without_extraction(self):
        before = set(self.folder.iterdir())
        result = subprocess.run(
            [
                sys.executable,
                "-B",
                "-m",
                "hardware.release.bundle",
                self.recovery,
                "--public-key",
                self.public,
            ],
            check=True,
            capture_output=True,
            text=True,
        )
        self.assertIn(self.app.build, result.stdout)
        self.assertIn("Only the app is signed", result.stdout)
        self.assertEqual(result.stdout.count("\n0x"), 4)
        self.assertEqual(set(self.folder.iterdir()), before)

    def test_recovery_preserves_unrelated_ranges(self):
        original = self.recovery.read_bytes()
        app, files = bundle.verify_serial(self.recovery, self.public)
        self.assertEqual(self.recovery.read_bytes(), original)
        self.assertEqual(app, self.app)
        self.assertEqual(files["media_puck.bin"], self.signed)
        self.assertEqual(
            files["flash_args"].splitlines(),
            [
                b"--flash-mode dio --flash-freq 80m --flash-size keep",
                b"0x2000 bootloader/bootloader.bin",
                b"0x8000 partition_table/partition-table.bin",
                b"0x1d000 ota_data_initial.bin",
                b"0x20000 media_puck.bin",
            ],
        )
        for name, data in files.items():
            target = self.folder / name
            target.parent.mkdir(exist_ok=True)
            target.write_bytes(data)
        # merge-bin only writes a temporary local file. A real recovery uses separate ranges.
        subprocess.run(
            [
                sys.executable,
                "-m",
                "esptool",
                "--chip",
                "esp32p4",
                "merge-bin",
                "-o",
                "test.bin",
                "@flash_args",
            ],
            cwd=self.folder,
            check=True,
        )
        merged = (self.folder / "test.bin").read_bytes()
        self.assertEqual(merged[0x9000:0x1D000], b"\xff" * 0x14000)
        self.assertEqual(merged[0x1F000:0x20000], b"\xff" * 0x1000)
        self.assertEqual(merged[0x20000:], self.signed)
        self.assertLessEqual(len(merged), 0x420000)

    def test_stale_build_and_unexpected_partition_changes(self):
        from gen_esp32part import PartitionTable

        table = PartitionTable.from_csv((build.BOARD / "partitions.csv").read_text())
        name = "partition_table/partition-table.bin"
        self.assertEqual(self.parts[name], table.to_binary(), "Rebuild the board after a layout change")
        remotes = table.pop()
        self.assertEqual((remotes.name, remotes.offset, remotes.size), ("remotes", 0x1020000, 256 * 1024))
        with self.assertRaisesRegex(ValueError, "layout"):
            bundle.check_parts({**self.parts, name: table.to_binary()})
        table.append(remotes)
        for field, value in [
            ("offset", 0x1021000),
            ("size", 128 * 1024),
            ("subtype", 0x41),
            ("readonly", True),
        ]:
            with (
                self.subTest(field=field),
                patch.object(remotes, field, value),
                self.assertRaises(ValueError),
            ):
                bundle.check_parts({**self.parts, name: table.to_binary()})

    def test_wrong_recipe_or_slot_data_even_with_matching_checksums(self):
        for name, data in [
            ("flash_args", self.parts["flash_args"].replace(b"0x20000 ", b"0x9000  ")),
            ("ota_data_initial.bin", bytes(8192)),
            ("partition_table/partition-table.bin", bytes(3072)),
            ("bootloader/bootloader.bin", self.parts["bootloader/bootloader.bin"] + b"\xff"),
        ]:
            with self.subTest(name=name), self.assertRaises(ValueError):
                stream = io.BytesIO()
                bundle.write_serial(stream, {**self.parts, name: data}, self.signed)
                bundle.verify_serial(stream, self.public)

    def test_incomplete_or_unexpected_contents(self):
        with ZipFile(self.recovery) as archive:
            files = {name: archive.read(name) for name in archive.namelist()}
        for change in [
            {"SHA256SUMS": b"incomplete"},
            {"extra.bin": b"unrelated"},
            {"media_puck.bin": bytes(SLOT + 1)},
            {"flash_args": None},
        ]:
            stream = io.BytesIO()
            with ZipFile(stream, "w") as archive:
                for name, data in (files | change).items():
                    if data is not None:
                        archive.writestr(name, data)
            with self.subTest(name=next(iter(change))), self.assertRaises(ValueError):
                bundle.verify_serial(stream, self.public)

    def test_archive_requires_the_trusted_app_signer(self):
        _, other = keys(self.folder, "other")
        with self.assertRaises((FatalError, ValueError)):
            bundle.verify_serial(self.recovery, other)
