"""Check the existing board build and exercise the pre-signing guard on copied manifests."""

import json
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

from hardware.release import build
from hardware.release.verify import inspect_app


class BoardInputTests(unittest.TestCase):
    def test_board_excludes_test_network(self):
        build.check_board_inputs(build.OUT)
        data = (build.OUT / "media_puck.bin").read_bytes()
        inspect_app(data, signed=False)
        trial = build.BOARD.parent / "tests/board/peripherals/webmin.test.json"
        fixture = json.loads(trial.read_bytes())
        for name in ("wifi_ssid", "password_hash"):
            with self.subTest(field=name):
                self.assertFalse(fixture[name].encode() in data, f"Test {name} found in board app")
        self.assertFalse(b"OTA LAN opened on lo0" in data, "Test loopback listener found in board app")

    def setUp(self):
        self.folder = Path(self.enterContext(TemporaryDirectory()))
        self.manifest = self.folder / "project_description.json"
        self.project = json.loads((build.OUT / self.manifest.name).read_bytes())

    def check_copy(self):
        self.manifest.write_text(json.dumps(self.project), encoding="utf-8")
        build.check_board_inputs(self.folder)

    def test_virtual_clients_and_network_cannot_enter_through_another_component(self):
        trial = Path(self.project["project_path"]).parent / "tests/board"
        for path in ("peripherals/station.cpp", "clients/browser.cpp", "equipment/ha_fixture.cpp"):
            self.project["build_component_info"]["extra"] = {"sources": [str(trial / path)]}
            with self.subTest(path=path), self.assertRaisesRegex(ValueError, "Test input"):
                self.check_copy()

    def test_embedded_examples_are_rejected_even_without_test_sources(self):
        sources = self.project["build_component_info"]["main"]["sources"]
        for name in ("webmin.test.json", "cacert.pem", "servercert.pem", "prvtkey.pem"):
            sources.append(str(Path(self.project["build_dir"]) / (name + ".S")))
            with self.subTest(name=name), self.assertRaisesRegex(ValueError, "Test input"):
                self.check_copy()
            sources.pop()

    def test_incomplete_description_is_not_evidence_of_a_clean_build(self):
        self.project["build_component_info"].clear()
        with self.assertRaisesRegex(ValueError, "Missing board entry"):
            self.check_copy()
        del self.project["build_component_info"]
        with self.assertRaisesRegex(ValueError, "Missing ESP-IDF"):
            self.check_copy()
