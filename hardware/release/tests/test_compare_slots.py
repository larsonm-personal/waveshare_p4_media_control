"""Exercise the read-only stick bench check without a board or a firmware build."""

import unittest
from contextlib import redirect_stdout
from hashlib import sha256
from io import StringIO
from pathlib import Path
from tempfile import TemporaryDirectory

from hardware.release.compare_slots import compare
from hardware.release.partitions import partition_tool


class CaptureTests(unittest.TestCase):
    def setUp(self):
        folder = Path(self.enterContext(TemporaryDirectory()))
        self.before, self.after = folder / "before.bin", folder / "after.bin"
        layout = Path(__file__).resolve().parents[2] / "partitions.csv"
        self.table = partition_tool().PartitionTable.from_csv(layout.read_text())
        for path in (self.before, self.after):
            with path.open("wb") as file:
                file.truncate(32 * 1024 * 1024)
                file.seek(0x8000)
                file.write(self.table.to_binary())
        self.output = self.enterContext(redirect_stdout(StringIO()))

    def change(self, offset, data=b"X"):
        with self.after.open("r+b") as file:
            file.seek(offset)
            file.write(data)

    def test_ignores_unrelated_data_and_reports_whole_slot_hash(self):
        for offset in [0x9000, 0x1F000, 0xC20000, 0x1620000]:
            self.change(offset, b"private")
        compare(self.before, self.after)
        report = self.output.getvalue()
        self.assertEqual(report.count("unchanged"), 3)
        self.assertEqual(report.count(sha256(bytes(6 * 1024 * 1024)).hexdigest()), 2)
        self.assertNotIn("private", report)

    def test_checks_first_and_last_byte_of_each_range(self):
        for name, start, end in [
            ("otadata", 0x1D000, 0x1F000),
            ("ota_0", 0x20000, 0x620000),
            ("ota_1", 0x620000, 0xC20000),
        ]:
            for offset in (start, end - 1):
                with self.subTest(offset=offset):
                    self.change(offset)
                    with self.assertRaisesRegex(ValueError, f"in {name}$"):
                        compare(self.before, self.after)
                    self.change(offset, b"\0")

    def test_reports_both_slot_and_boot_change(self):
        self.change(0x1E000)
        self.change(0x630000)
        with self.assertRaisesRegex(ValueError, "otadata, ota_1"):
            compare(self.before, self.after)

    def test_rejects_different_layout_even_with_valid_table_checksum(self):
        self.table[-1].name = "other"
        self.change(0x8000, self.table.to_binary())
        with self.assertRaisesRegex(ValueError, "layout 3"):
            compare(self.before, self.after)

    def test_rejects_duplicate_path_and_short_capture(self):
        with self.assertRaisesRegex(ValueError, "separate"):
            compare(self.before, self.before)
        with self.after.open("r+b") as file:
            file.truncate(0xC20000)
        with self.assertRaisesRegex(ValueError, "32 MiB"):
            compare(self.before, self.after)
