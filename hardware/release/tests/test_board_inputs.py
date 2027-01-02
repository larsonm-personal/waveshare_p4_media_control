"""Check the existing board build and exercise the pre-signing guard on copied manifests."""

import json
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

from hardware.release import build
from hardware.release.verify import inspect_app


class BoardInputTests(unittest.TestCase):
    def test_board_excludes_test_network(self):
        build.check_config(build.OUT)
        build.check_board_inputs(build.OUT)
        data = (build.OUT / "media_puck.bin").read_bytes()
        inspect_app(data, signed=False)
        for token in (b"Puck test network", b"TEST2-TRJAL-ABCD3-45678"):
            self.assertFalse(token in data, "Test login found in board app")
        self.assertFalse(b"OTA LAN opened on lo0" in data, "Test loopback listener found in board app")
        self.assertNotIn(b"Trial listener attempt", data, "Recovery adapter found in board app")
        self.assertNotIn(b"ha.fixture.test", data, "Recovery trust found in board app")

    def test_normal_board_omits_panel_collectors(self):
        config = build.check_config(build.OUT)
        self.assertFalse(
            config.get("FREERTOS_GENERATE_RUN_TIME_STATS"), "Runtime counters in normal firmware"
        )
        data = (build.OUT / "media_puck.bin").read_bytes()
        for marker in (b"PUCK-GFX", b"PUCK-INPUT", b"PUCK-PRESS"):
            self.assertNotIn(marker, data, "Panel instrumentation found in ordinary board app")

    def setUp(self):
        self.folder = Path(self.enterContext(TemporaryDirectory()))
        self.manifest = self.folder / "project_description.json"
        self.project = json.loads((build.OUT / self.manifest.name).read_bytes())

    def check_copy(self, graphics="off", ble="off"):
        self.manifest.write_text(json.dumps(self.project), encoding="utf-8")
        build.check_board_inputs(self.folder, graphics=graphics, ble=ble)

    def test_panel_trial_needs_matching_features_adapter_and_variant(self):
        self.project["build_dir"] = str(self.folder)
        adapter = Path(self.project["project_path"]) / "main/physical/graphics.c"
        sources = self.project["build_component_info"]["main"]["sources"]
        sources[:] = [source for source in sources if Path(source) != adapter]
        features = self.folder / "puck-features.txt"
        features.write_text("graphics,board,panel-stats")
        (self.folder / "CMakeCache.txt").write_text("PUCK_GRAPHICS:STRING=50\nPUCK_BOARD_BLE:STRING=off")
        with self.assertRaisesRegex(ValueError, "Rust features"):
            self.check_copy()
        with self.assertRaisesRegex(ValueError, "panel instrumentation"):
            self.check_copy("50")

        sources.append(str(adapter))
        self.check_copy("50")
        with self.assertRaisesRegex(ValueError, "graphics variant"):
            self.check_copy("50-ppa")
        for value in ("graphics,board", "graphics,board,panel-stats,emulator"):
            features.write_text(value)
            with self.subTest(features=value), self.assertRaisesRegex(ValueError, "Rust features"):
                self.check_copy("50")
        features.write_text("graphics,board")
        with self.assertRaisesRegex(ValueError, "panel instrumentation"):
            self.check_copy()

    def test_radio_trial_requires_matching_role_and_adapter(self):
        self.project["build_dir"] = str(self.folder)
        sources = self.project["build_component_info"]["main"]["sources"]
        adapter = Path(self.project["project_path"]).parent / "rust/bridge/bluetooth.c"
        for role in ("input", "output", "dual-experimental"):
            (self.folder / "CMakeCache.txt").write_text(
                f"PUCK_GRAPHICS:STRING=off\nPUCK_BOARD_BLE:STRING={role}"
            )
            (self.folder / "puck-features.txt").write_text(",".join(["graphics", "board", *build.BLE[role]]))
            with self.assertRaisesRegex(ValueError, "Bluetooth adapter"):
                self.check_copy(ble=role)
            sources.append(str(adapter))
            self.check_copy(ble=role)
            with self.assertRaisesRegex(ValueError, "Rust features"):
                self.check_copy()
            sources.pop()
        self.assertEqual(build.board_output(2, "input").name, "build-ble-hmac-2")
        self.assertEqual(build.board_output(None, "output").name, "build-ble")

    def test_virtual_clients_and_network_cannot_enter_through_another_component(self):
        trial = Path(self.project["project_path"]).parent / "tests"
        for path in ("board/browser.c", "board/peripherals.c", "board/mdns.c", "standalone/trial/adapter.c"):
            self.project["build_component_info"]["extra"] = {"sources": [str(trial / path)]}
            with self.subTest(path=path), self.assertRaisesRegex(ValueError, "Test input"):
                self.check_copy()

    def test_embedded_examples_are_rejected_even_without_test_sources(self):
        sources = self.project["build_component_info"]["main"]["sources"]
        for name in ("cacert.pem", "servercert.pem", "prvtkey.pem", "trial_ca.pem"):
            sources.append(str(Path(self.project["build_dir"]) / (name + ".S")))
            with self.subTest(name=name), self.assertRaisesRegex(ValueError, "Test input"):
                self.check_copy()
            sources.pop()

    def test_board_requires_the_clock_and_date_checks(self):
        path = Path("config/sdkconfig.json")
        (self.folder / path.parent).mkdir()
        config = json.loads((build.OUT / path).read_bytes())
        for name in ("MBEDTLS_HAVE_TIME_DATE", "LWIP_DHCP_GET_NTP_SRV"):
            with self.subTest(name=name), self.assertRaisesRegex(ValueError, name):
                (self.folder / path).write_text(json.dumps(config | {name: False}), encoding="utf-8")
                build.check_config(self.folder)

    def test_incomplete_description_is_not_evidence_of_a_clean_build(self):
        self.project["build_component_info"].clear()
        with self.assertRaisesRegex(ValueError, "Missing board SDK adapter"):
            self.check_copy()
        del self.project["build_component_info"]
        with self.assertRaisesRegex(ValueError, "Missing ESP-IDF"):
            self.check_copy()
