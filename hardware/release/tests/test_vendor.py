"""Exercise the diagnostic record without a board, SDK build or network."""

import io
import json
import os
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

from hardware import vendor
from hardware.release.partitions import partition_tool


class VendorTests(unittest.TestCase):
    def setUp(self):
        folder = Path(self.enterContext(TemporaryDirectory())).resolve()
        self.project = folder / "01_system_info"
        self.out = self.project / "build"
        (self.out / "config").mkdir(parents=True)
        self.info = {
            "target": "esp32p4",
            "git_revision": vendor.PINS["esp_idf"]["ref"],
            "min_rev": "301",
            "max_rev": "399",
        }
        self.config = {
            "ESP_BOARD_NAME": vendor.BOARD,
            "ESPTOOLPY_FLASHSIZE": "32MB",
            "ESPTOOLPY_FLASHMODE": "dio",
            "ESPTOOLPY_FLASHFREQ": "80m",
            "BOOTLOADER_OFFSET_IN_FLASH": 0x2000,
            "PARTITION_TABLE_OFFSET": 0x8000,
        }
        self.args = {
            "flash_settings": {"flash_size": "32MB", "flash_mode": "dio", "flash_freq": "80m"},
            "write_flash_args": ["--flash-mode", "dio", "--flash-size", "32MB", "--flash-freq", "80m"],
            "flash_files": {},
        }
        for kind, address in (("bootloader", "0x2000"), ("partition-table", "0x8000"), ("app", "0x10000")):
            name = kind + ".bin"
            self.args[kind] = {"offset": address, "file": name}
            self.args["flash_files"][address] = name
            data = bytearray(256)
            data[15:17] = (301).to_bytes(2, "little")
            data[17:19] = (399).to_bytes(2, "little")
            if kind == "app":
                data[32:36] = bytes.fromhex("3254cdab")
                data[80:112] = vendor.EXAMPLES[self.project.name].encode().ljust(32, bytes(1))
                data[144:176] = self.info["git_revision"].encode().ljust(32, bytes(1))
            (self.out / name).write_bytes(data)
        (self.project / "dependencies.lock").write_text("dependencies: {lvgl/lvgl: {version: 9.5.0}}")
        self.write_table("factory,app,factory,0x10000,1M")
        self.write_commands()
        self.enterContext(patch.object(vendor, "checked_size", return_value=256))

    def write_table(self, csv):
        table = partition_tool().PartitionTable.from_csv(csv)
        (self.out / "partition-table.bin").write_bytes(table.to_binary())

    def write_commands(self):
        lines = ["--flash-mode dio --flash-freq 80m --flash-size 32MB"]
        lines.extend(
            f"{offset} {name}"
            for offset, name in sorted(self.args["flash_files"].items(), key=lambda item: int(item[0], 0))
        )
        for name in ("flash_args", "flash_project_args"):
            (self.out / name).write_text("\n".join(lines) + "\n", encoding="ascii")

    def move(self, kind, offset):
        image = self.args[kind]
        self.args["flash_files"][offset] = self.args["flash_files"].pop(image["offset"])
        image["offset"] = offset
        self.write_commands()

    def record(self):
        for name, value in (
            ("config/sdkconfig.json", self.config),
            ("project_description.json", self.info),
            ("flasher_args.json", self.args),
        ):
            (self.out / name).write_text(json.dumps(value))
        record, _ = vendor.read_build(self.project)
        return record

    def test_manifest_detects_a_same_size_replacement(self):
        original = self.record()
        self.assertEqual(original["components"], {"lvgl/lvgl": "9.5.0"})
        self.assertEqual(original["files"]["app.bin"]["offset"], "0x10000")
        app = self.out / "app.bin"
        app.write_bytes(app.read_bytes()[:-4] + b"swap")
        self.assertNotEqual(original, self.record())

    def test_emulator_receives_only_checked_images_in_an_erased_flash_map(self):
        manifest = self.project.parent / "baseline.json"
        manifest.write_text(json.dumps(self.record()))
        with patch.dict(os.environ, ESP_EMU_DIR="demo"), patch.object(vendor.subprocess, "run") as run:
            vendor.check_saved(self.project, manifest)
            run.assert_not_called()
            vendor.check_saved(self.project, manifest, emulate=True)
            run.assert_called_once()
            flash = run.call_args.kwargs["input"]
            for kind in ("bootloader", "partition-table", "app"):
                entry = self.args[kind]
                offset = int(entry["offset"], 0)
                image = (self.out / entry["file"]).read_bytes()
                self.assertEqual(flash[offset : offset + len(image)], image)
            self.assertEqual(flash[0x9000:0x10000], bytes([255]) * 0x7000)
            self.assertEqual(len(flash), 0x10000 + 256)

    def test_refuse_to_emulate_after_an_unrecorded_change(self):
        manifest = self.project.parent / "baseline.json"
        manifest.write_text(json.dumps(self.record()))
        app = self.out / "app.bin"
        app.write_bytes(app.read_bytes()[:-4] + b"swap")
        with patch.object(vendor.subprocess, "run") as run:
            with self.assertRaisesRegex(ValueError, "changed"):
                vendor.check_saved(self.project, manifest, emulate=True)
            run.assert_not_called()

    def test_recheck_does_not_create_a_missing_record(self):
        manifest = self.project.parent / "baseline.json"
        self.record()
        argv = ["vendor", self.project.name, str(self.project.parent), "--check"]
        with (
            patch.object(vendor.sys, "argv", argv),
            patch.object(vendor.sys, "stderr", new_callable=io.StringIO) as errors,
            patch.object(vendor, "prepare") as prepare,
            self.assertRaises(SystemExit) as exit_status,
        ):
            vendor.main()
        self.assertEqual(exit_status.exception.code, 1)
        self.assertIn("Diagnostic rejected", errors.getvalue())
        prepare.assert_not_called()
        self.assertFalse(manifest.exists())

    def test_wifi_needs_a_physical_radio(self):
        argv = ["vendor", "03_wifi", str(self.project.parent), "--emulate"]
        with (
            patch.object(vendor.sys, "argv", argv),
            patch.object(vendor.sys, "stderr", new_callable=io.StringIO) as errors,
            patch.object(vendor.subprocess, "run") as run,
            self.assertRaises(SystemExit),
        ):
            vendor.main()
        self.assertIn("physical companion radio", errors.getvalue())
        run.assert_not_called()

    def test_recipe_change_without_image_changes(self):
        original = self.record()
        self.args["app"]["encrypted"] = "true"
        self.assertNotEqual(original, self.record())

    def test_stale_sdk_commands_cannot_pass_a_saved_check(self):
        manifest = self.project.parent / "baseline.json"
        manifest.write_text(json.dumps(self.record()))
        for name in ("flash_args", "flash_project_args"):
            path = self.out / name
            original = path.read_text()
            for stale in (
                original.replace("0x10000", "0x20000").replace("0x8000", "0x10000"),
                original.replace("app.bin", "other.bin"),
                original.replace("80m", "40m"),
                original.replace("--flash-freq 80m", "--flash-mode dio"),
                original + "0x9000 extra.bin\n",
                original + "--flash-mode dio\n",
            ):
                with self.subTest(name=name, stale=stale), patch.object(vendor.subprocess, "run") as run:
                    path.write_text(stale)
                    with self.assertRaisesRegex(ValueError, name):
                        vendor.check_saved(self.project, manifest, emulate=True)
                    run.assert_not_called()
            path.write_text(original)

    def test_missing_sdk_command_prevents_recording(self):
        (self.out / "flash_args").unlink()
        with self.assertRaisesRegex(FileNotFoundError, "flash_args"):
            self.record()

    def test_mismatched_flash_options_before_recording(self):
        self.config["ESPTOOLPY_FLASHMODE"] = "qio"
        with self.assertRaisesRegex(ValueError, "flash settings"):
            self.record()
        self.config["ESPTOOLPY_FLASHMODE"] = "dio"
        self.args["write_flash_args"][-1] = "40m"
        with self.assertRaisesRegex(ValueError, "write_flash_args"):
            self.record()

    def test_mixed_diagnostic_tables(self):
        self.write_table("factory,app,factory,0x20000,1500K")
        with self.assertRaisesRegex(ValueError, "factory partition"):
            self.record()
        self.move("app", "0x20000")
        self.move("partition-table", "0x10000")
        with self.assertRaisesRegex(ValueError, "configuration"):
            self.record()
        self.config["PARTITION_TABLE_OFFSET"] = 0x10000
        self.assertEqual(self.record()["files"]["app.bin"]["offset"], "0x20000")

    def test_rejects_inconsistent_factory_map(self):
        for csv, reason in (
            ("nvs,data,nvs,0x9000,16K", "factory partition"),
            ("ota_0,app,ota_0,0x10000,1M", "factory partition"),
            ("nvs,data,nvs,0x8000,16K\nfactory,app,factory,0x10000,1M", "overlapping"),
            ("factory,app,factory,0x10000,32M", "Damaged"),
        ):
            with self.subTest(csv=csv):
                self.write_table(csv)
                with self.assertRaisesRegex(ValueError, reason):
                    self.record()

    def test_truncated_or_modified_table(self):
        path = self.out / "partition-table.bin"
        data = path.read_bytes()
        for invalid in (data[:-1], data[:12] + b"X" + data[13:], data[:-1] + b"X"):
            path.write_bytes(invalid)
            with self.assertRaises(ValueError):
                self.record()

    def test_app_must_fit_factory_partition(self):
        with patch.object(vendor, "checked_size", side_effect=len):
            app = self.out / "app.bin"
            app.write_bytes(app.read_bytes().ljust(1024 * 1024, bytes(1)))
            self.record()
            app.write_bytes(app.read_bytes() + bytes(1))
            with self.assertRaisesRegex(ValueError, "factory partition"):
                self.record()

    def test_unexpected_write_to_settings(self):
        self.args["flash_files"]["0x9000"] = "extra.bin"
        (self.out / "extra.bin").write_bytes(b"data")
        with self.assertRaisesRegex(ValueError, "Expected only"):
            self.record()

    def test_image_must_match_example_sdk_and_revision(self):
        for name, offset in (("app", 32), ("app", 80), ("app", 144), ("app", 15), ("bootloader", 17)):
            path = self.out / (name + ".bin")
            original = path.read_bytes()
            with self.subTest(name=name, offset=offset):
                changed = bytearray(original)
                changed[offset] ^= 1
                path.write_bytes(changed)
                with self.assertRaises(ValueError):
                    self.record()
                path.write_bytes(original)

    def test_wrong_bootloader_offset(self):
        self.move("bootloader", "0x1000")
        with self.assertRaisesRegex(ValueError, "configuration"):
            self.record()

    def test_other_board(self):
        self.config["ESP_BOARD_NAME"] = "other"
        with self.assertRaisesRegex(ValueError, "board"):
            self.record()

    def test_revision(self):
        self.info["min_rev"] = "100"
        with self.assertRaisesRegex(ValueError, "v3.1"):
            self.record()

    def test_overlapping_ranges(self):
        self.args["flash_files"]["0x8001"] = "unused.bin"
        (self.out / "unused.bin").write_bytes(b"overlap")
        with self.assertRaisesRegex(ValueError, "overlapping"):
            self.record()

    def test_incomplete_image(self):
        (self.out / "app.bin").write_bytes(b"demo-tail")
        with self.assertRaisesRegex(ValueError, "incomplete"):
            self.record()

    def test_long_windows_linker_command(self):
        script = self.out / "esp-idf/esp_system/ld/sections.ld"
        script.parent.mkdir(parents=True)
        script.with_suffix(".ld.in").touch()
        batch = self.out / "CMakeFiles/sections.ld-test.bat"
        batch.parent.mkdir()
        command = "python sdk/tools/ldgen/ldgen.py --config config --fragments-list "
        tail = " --output sections.ld || (set FAIL_LINE=3& goto :ABORT)"
        batch.write_text(command + "short" + tail)
        with patch.dict(os.environ, IDF_PATH="sdk"), patch.object(vendor.subprocess, "run") as run:
            self.assertFalse(vendor.retry_linker_script(self.out))
            run.assert_not_called()
            batch.write_text(command + "x" * 8192 + tail)
            run.side_effect = lambda *_args, **_kwargs: script.touch()
            self.assertTrue(vendor.retry_linker_script(self.out))
            self.assertFalse(vendor.retry_linker_script(self.out))
            run.assert_called_once()
            self.assertTrue(run.call_args.args[0].endswith(" --output sections.ld"))

    def test_outside_build(self):
        self.args["flash_files"]["0x11000"] = "../dependencies.lock"
        with self.assertRaisesRegex(ValueError, "outside"):
            self.record()
