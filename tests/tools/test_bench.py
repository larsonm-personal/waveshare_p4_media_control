"""Exercise the comparison without a clock, device or firmware toolchain."""

import io
import struct
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from tempfile import TemporaryDirectory

from tools import bench


def run(time=100, code=1000):
    return {
        "version": 1,
        "host": ["test"],
        "samples_us": {"home": [time] * 8 + [5000]},
        "firmware": {"release": {"code": code, "image": 2000, "sha256": "example"}},
    }


class BenchmarkTests(unittest.TestCase):
    def test_median_and_thresholds(self):
        with redirect_stdout(io.StringIO()) as output:
            self.assertFalse(bench.compare(run(115, 1020), run()))
            self.assertTrue(bench.compare(run(116), run()))
            self.assertTrue(bench.compare(run(code=1021), run()))
            self.assertFalse(bench.compare(run(50, 900), run()))
        self.assertEqual(output.getvalue().count("CHECK"), 2)
        self.assertIn("116.00", output.getvalue())
        self.assertIn("1,021", output.getvalue())
        self.assertIn("+21", output.getvalue())

    def test_incompatible_runs(self):
        for change in ({"version": 0}, {"host": ["other"]}, {"firmware": {}}, {"samples_us": {"home": []}}):
            with self.subTest(change=change), self.assertRaises(ValueError):
                bench.compare(run(), run() | change)

    def test_size_rejects_instrumented_images(self):
        with TemporaryDirectory() as directory:
            folder = Path(directory)
            for profile, build, probe in (
                ("live", "PUCK_LIVE_ROOM", "PUCK_TIMING:BOOL=ON"),
                ("live", "PUCK_LIVE_ROOM", "PUCK_CHECK_ADAPTERS:UNINITIALIZED=1"),
                ("release", "PUCK_BOARD_RELEASE", "PUCK_GRAPHICS:STRING=direct-ppa"),
            ):
                with self.subTest(probe=probe):
                    (folder / "CMakeCache.txt").write_text(
                        f"IDF_TARGET:STRING=esp32p4\n{build}:BOOL=ON\n{probe}\n", encoding="ascii"
                    )
                    with self.assertRaisesRegex(ValueError, probe.split(":")[0]):
                        bench.firmware(folder, profile)

    def test_code_excludes_assets_and_debug(self):
        header = bytearray(52)
        header[:6] = b"\x7fELF\x01\x01"
        struct.pack_into("<H", header, 18, 243)
        struct.pack_into("<I", header, 32, 52)
        struct.pack_into("<HH", header, 46, 40, 4)
        for flags, size in ((6, 50), (7, 30), (2, 300), (0, 400)):
            header += struct.pack("<10I", 0, 1, flags, 0, 0, size, 0, 0, 0, 0)
        with TemporaryDirectory() as folder:
            elf = Path(folder) / "app.elf"
            elf.write_bytes(header)
            self.assertEqual(bench.code_bytes(elf), 80)
            elf.write_bytes(header[:-40])
            with self.assertRaises(ValueError):
                bench.code_bytes(elf)
