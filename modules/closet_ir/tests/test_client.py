"""Offline tests for the saved IR catalog. These never open a network connection."""

import json
import os
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import AsyncMock, Mock, patch

from modules.closet_ir import cli, ir_library, waveform
from modules.closet_ir.ir import Node

try:
    from aioesphomeapi.model import InfraredCapability, InfraredInfo, RadioFrequencyInfo
except ImportError:
    InfraredInfo = None


def capture():
    return {"boot": 81, "id": 32, "length": 4, "next_offset": -1, "timings_us": [9000, -4500, 560, -65500]}


class LibraryTests(unittest.IsolatedAsyncioTestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.path = Path(folder.name) / "commands.local.json"

    def save(self):
        ir_library.save("denon.info", 81, 32, capture(), 38000, self.path)

    def test_identifiers_and_length(self):
        for boot_id, capture_id, size in [(80, 32, 4), (81, 33, 4), (81, 32, 5)]:
            with self.assertRaises(ValueError):
                ir_library.save(
                    "denon.info", boot_id, capture_id, {**capture(), "length": size}, 38000, self.path
                )
        self.assertFalse(self.path.exists())

    def test_invalid_or_unsafe_frames(self):
        for timings in [
            [],
            [1, -1],
            [-1, 2, -3],
            [1, 1, 1],
            [1, 0, 1],
            [1, -1, True],
            [9000, -4500, 100001],
            [99999, -99999] * 7,
        ]:
            with self.assertRaises(ValueError):
                waveform.checked_signal({"timings_us": timings, "carrier_hz": 38000})
        with self.assertRaises(ValueError):
            waveform.checked_signal({"timings_us": [1, -2, 1], "carrier_hz": 80000})

    def test_no_accidental_replace_or_credential_fields(self):
        self.save()
        with self.assertRaises(ValueError):
            self.save()
        library = json.loads(self.path.read_text(encoding="utf-8"))
        self.assertEqual(
            library["commands"]["denon.info"],
            {"timings_us": [9000, -4500, 560], "carrier_hz": 38000, "capture": {"boot": 81, "id": 32}},
        )

    def test_an_interrupted_save_preserves_library_and_unrelated_temporary_files(self):
        self.save()
        previous = self.path.read_bytes()
        sibling = self.path.with_suffix(".json.tmp")
        sibling.write_bytes(b"private")
        for owner, method in [(Path, "replace"), (os, "fsync")]:
            with (
                patch.object(owner, method, side_effect=OSError("save interrupted")),
                self.assertRaises(OSError),
            ):
                ir_library.save("denon.back", 81, 32, capture(), 38000, self.path)
            self.assertEqual(self.path.read_bytes(), previous)
            self.assertEqual(sibling.read_bytes(), b"private")
            self.assertEqual(set(self.path.parent.iterdir()), {self.path, sibling})
        ir_library.save("denon.back", 81, 32, capture(), 38000, self.path)
        self.assertEqual(set(ir_library.load(self.path)), {"denon.info", "denon.back"})
        self.assertEqual(sibling.read_bytes(), b"private")

    def test_only_capture_metadata_stays_in_the_library(self):
        frame = {**capture(), "similar": True, "node": "private", "age_ms": 3402, "unexpected": "unused"}
        result = ir_library.save("denon.info", 81, 32, frame, 38000, self.path)
        stored = ir_library.entry("denon.info", self.path)
        self.assertEqual(stored.pop("capture"), {"boot": 81, "id": 32, "similar": True})
        self.assertEqual(result, stored)
        self.assertEqual(ir_library.lookup("denon.info", self.path), stored)
        self.assertEqual(set(stored), {"timings_us", "carrier_hz"})
        for bad in [{"id": True}, {"id": 0}, {"id": 2**31}, {"boot": -1}, {"similar": 1}]:
            with self.assertRaises(ValueError):
                ir_library.capture_record({**frame, **bad})

    def test_reusable_node_requires_an_identity_without_a_cli_default(self):
        with self.assertRaises(TypeError):
            Node(key="fake")
        with self.assertRaisesRegex(ValueError, "expected ESPHome node name"):
            Node(" ", "fake")
        self.save()
        signal = ir_library.lookup("denon.info", self.path)
        self.assertEqual(waveform.preview(signal), {"carrier_hz": 38000, "timing_count": 3})

    async def test_preview_never_connects(self):
        self.save()
        with (
            patch.object(cli, "Node", side_effect=AssertionError("unexpected network call")),
            patch("getpass.getpass", side_effect=AssertionError("unexpected key prompt")),
        ):
            self.assertEqual(await cli.run(["--library", str(self.path), "list"]), ["denon.info"])
            preview = await cli.run(["--library", str(self.path), "send", "denon.info"])
            self.assertEqual(preview["status"], "preview only")
            with self.assertRaises(ValueError):
                await cli.run(["--library", str(self.path), "send", "missing.button", "--transmit"])

    async def test_save_and_one_explicit_send(self):
        with patch.dict(os.environ, {"ESPHOME_IR_KEY": "fake"}), patch.object(cli, "Node") as constructor:
            node = constructor.return_value.__aenter__.return_value
            node.frame = AsyncMock(return_value=capture())
            node.transmit = Mock()
            await cli.run(["--library", str(self.path), "save", "panasonic.info", "81", "32"])
            node.transmit.assert_not_called()
            await cli.run(["--library", str(self.path), "send", "panasonic.info", "--transmit"])
            node.transmit.assert_called_once_with({"timings_us": [9000, -4500, 560], "carrier_hz": 38000})

    async def test_replay_requires_explicit_transmission(self):
        args = ["replay", "81", "32"]
        with patch.dict(os.environ, {"ESPHOME_IR_KEY": "fake"}), patch.object(cli, "Node") as constructor:
            node = constructor.return_value.__aenter__.return_value
            node.frame = AsyncMock(return_value=capture())
            node.call = AsyncMock()
            node.require_transmitter = Mock()
            preview = await cli.run(args)
            self.assertEqual(
                preview,
                {
                    "boot_id": 81,
                    "capture_id": 32,
                    "carrier_hz": 38000,
                    "timing_count": 3,
                    "status": "preview only",
                },
            )
            node.call.assert_not_called()
            node.transmit.assert_not_called()
            for change in ({"boot": 82}, {"id": 99}, {"error": "not_found"}, {"length": 3}):
                node.frame.return_value = {**capture(), **change}
                with self.assertRaises(ValueError):
                    await cli.run([*args, "--transmit"])
            node.call.assert_not_called()
            node.frame.return_value = capture()
            # Eviction after the read is reported by the device. Never retry or send raw.
            node.call.return_value = {"error": "not_found"}
            result = await cli.run([*args, "--transmit"])
            self.assertEqual(result, {"error": "not_found"})
            node.call.assert_awaited_once_with("replay", boot_id=81, capture_id=32, carrier_hz=38000)
            node.transmit.assert_not_called()

    @unittest.skipUnless(InfraredInfo, "Install requirements.txt for ESPHome model checks")
    async def test_second_node_and_wrong_identity(self):
        from aioesphomeapi import BadNameAPIError

        args = ["--expected-name", "studio-ir", "replay", "81", "32", "--transmit"]
        tx = InfraredInfo(key=72, device_id=1, capabilities=InfraredCapability.TRANSMITTER)
        services = [SimpleNamespace(name=name) for name in ("ir_get", "ir_replay")]

        def reply(data):
            return SimpleNamespace(success=True, response_data=json.dumps(data))

        with patch.dict(os.environ, {"ESPHOME_IR_KEY": "fake"}), patch("aioesphomeapi.APIClient") as api:
            client = api.return_value
            client.connect = AsyncMock()
            client.disconnect = AsyncMock()
            client.list_entities_services = AsyncMock(return_value=([tx], services))
            client.execute_service = AsyncMock(side_effect=[reply(capture()), reply({"submitted": 32})])
            self.assertEqual(await cli.run(args), {"submitted": 32})
            api.assert_called_once_with("studio-ir.local", 6053, noise_psk="fake", expected_name="studio-ir")
            self.assertEqual(
                [call.args[0].name for call in client.execute_service.await_args_list],
                ["ir_get", "ir_replay"],
            )

            client.execute_service.reset_mock()
            client.execute_service.side_effect = [reply(capture())]
            client.list_entities_services.return_value = ([tx, tx], services)
            with self.assertRaisesRegex(RuntimeError, "exactly one"):
                await cli.run(args)
            client.execute_service.assert_awaited_once_with(
                services[0], {"capture_id": 32, "offset": 0}, return_response=True
            )

            client.execute_service.reset_mock()
            client.connect.side_effect = BadNameAPIError("Name mismatch", "other-node")
            with self.assertRaisesRegex(RuntimeError, "Unexpected ESPHome node"):
                await cli.run(["--host", "test.invalid", *args])
            api.assert_called_with("test.invalid", 6053, noise_psk="fake", expected_name="studio-ir")
            client.execute_service.assert_not_called()
            client.infrared_rf_transmit_raw_timings.assert_not_called()

    async def test_page_integrity(self):
        node = Node.__new__(Node)
        start = {**capture(), "next_offset": 2, "timings_us": [9000, -4500]}
        end = {**capture(), "timings_us": [560, -65500]}
        node.call = AsyncMock(side_effect=[start.copy(), end])
        self.assertEqual((await node.frame())["timings_us"], capture()["timings_us"])
        for change in (
            {"boot": 82},
            {"id": 33},
            {"timings_us": []},
            {"timings_us": "bad"},
            {"next_offset": 2},
            {"error": "not_found"},
        ):
            node.call = AsyncMock(side_effect=[{**start, "timings_us": [9000, -4500]}, {**end, **change}])
            with self.assertRaises(RuntimeError):
                await node.frame()

    @unittest.skipUnless(InfraredInfo, "Install requirements.txt for ESPHome model checks")
    def test_native_proxy_selects_only_ir_transmitter(self):
        node = Node.__new__(Node)
        node.client = Mock()
        ir_tx = InfraredInfo(key=72, device_id=1, capabilities=InfraredCapability.TRANSMITTER)
        node.entities = [
            RadioFrequencyInfo(key=73, capabilities=1),
            InfraredInfo(key=71, capabilities=InfraredCapability.RECEIVER),
        ]
        signal = {"timings_us": [9000, -4500, 560], "carrier_hz": 38000}
        with self.assertRaises(RuntimeError):
            node.transmit(signal)
        node.entities.append(ir_tx)
        node.transmit(signal)
        node.entities.append(ir_tx)
        with self.assertRaises(RuntimeError):
            node.transmit(signal)
        node.client.infrared_rf_transmit_raw_timings.assert_called_once_with(
            key=72, device_id=1, carrier_frequency=38000, timings=signal["timings_us"], repeat_count=1
        )
