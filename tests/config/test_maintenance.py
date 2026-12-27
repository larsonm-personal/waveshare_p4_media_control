"""Test the build-only maintenance UI contract without running ESP-IDF."""

import tempfile
import unittest
from pathlib import Path

from hardware.main.updates.compile_layout import compile_layout, read_pages

FACTORY = Path(__file__).parents[2] / "src/defaults/pages/setup"


class MaintenanceLayoutTests(unittest.TestCase):
    def setUp(self):
        self.pages = read_pages(FACTORY)

    def test_emit_configured_layout(self):
        self.pages["menu"][0].update(label="Local setup", center=[0, -52])
        header = compile_layout(self.pages)
        self.assertIn('{Lan, "lan", "Local setup", 0, -52, 234, 50}', header)
        self.assertIn('{Approve, "approve", "Verify & install", 0, 168, 209, 50}', header)

    def test_local_actions_stay_on_their_own_screens(self):
        for screen in ("menu", "login", "sharing", "details", "transfer", "failed"):
            with self.subTest(screen=screen):
                pages = read_pages(FACTORY)
                pages[screen][0]["action"] = "approve"
                with self.assertRaisesRegex(ValueError, "action"):
                    compile_layout(pages)
        self.pages["review"].pop(1)
        with self.assertRaisesRegex(ValueError, "cancel"):
            compile_layout(self.pages)

    def test_layout_needs_all_exits_and_unique_keys(self):
        with tempfile.TemporaryDirectory() as directory:
            folder = Path(directory)
            (folder / "menu.json").write_text('[{"action":"lan","action":"room"}]', encoding="ascii")
            with self.assertRaisesRegex(ValueError, "Duplicate"):
                read_pages(folder)
        with self.assertRaisesRegex(ValueError, "Unknown maintenance screen"):
            compile_layout({**self.pages, "extra": []})
        del self.pages["failed"]
        with self.assertRaisesRegex(ValueError, "screen"):
            compile_layout(self.pages)

    def test_only_printable_labels_and_integer_pairs_reach_the_header(self):
        for change in (
            {"center": [0, -15.5]},
            {"center": [True, 0]},
            {"size": [100]},
            {"label": ""},
        ):
            with self.subTest(change=change):
                pages = read_pages(FACTORY)
                pages["menu"][0].update(change)
                with self.assertRaisesRegex(ValueError, "menu"):
                    compile_layout(pages)
