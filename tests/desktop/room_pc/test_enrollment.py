"""Exercise pairing through the same room API as the PC and LAN Webmin."""

import asyncio
import json
import time
import unittest
from types import SimpleNamespace
from unittest.mock import AsyncMock, Mock, patch

from aiowebostv import WebOsClient
from androidtvremote2 import AndroidTVRemote
from denon_peer import DenonPeer
from room_fixture import SWITCHES, WIFI, RoomTest

from desktop.room_pc import app, portal
from desktop.room_pc.emulator.p4 import IMAGE
from desktop.room_pc.equipment import denon, devices, discovery, enrollment, shield
from desktop.room_pc.errors import Problem
from desktop.room_pc.paths import READER
from desktop.room_pc.storage.credentials import seal
from desktop.room_pc.storage.profile import Profile
from modules import android_tv, lg_webos
from modules.android_tv.tests.peer import AndroidTVPeer

TV = "192.168.1.3"
SHIELD = "192.168.1.4"
HA = {"origin": "https://192.168.1.5:8123", "token": "fixture"}


async def subscribed_tv(host, key, observe):
    reading = lg_webos.Reading(model=key, power="Active", on=True)
    session = SimpleNamespace(host=host, connected=True, snapshot=lambda: reading)
    observe({"on": True, "model": key}, session)
    await asyncio.Future()


class PairingApi(RoomTest):
    async def asyncSetUp(self):
        self.room = app.Room(self.profile, load=False)
        self.room.wifi = AsyncMock(return_value=WIFI)
        lan = self.room.lan
        lan.site = object()
        lan.wifi = WIFI
        lan.checked_at = time.monotonic()
        lan.sessions = {"phone": lan.checked_at + 60, "tablet": lan.checked_at + 60}
        lan.pairing_owner = "phone"
        self.addAsyncCleanup(self.room.monitor.stop)
        self.addCleanup(self.room.pairings.clear)

    async def post(self, action, attempt="one", owner="phone", **fields):
        return await self.room.api(
            SimpleNamespace(
                match_info={"action": action},
                method="POST",
                secure=owner is not None,
                cookies={portal.COOKIE: owner},
                json=AsyncMock(return_value={"attempt": attempt, **fields}),
            )
        )


class EnrollmentTests(PairingApi):
    async def test_revoked_approval_cannot_replace_live_tv_even_after_reauthorization(self):
        saved = {"host": TV, "key": seal("saved", "lg/" + TV)}
        self.profile.set("tv", saved)
        self.profile.set("denon", {"host": "192.168.1.10", "model": "AVR"})
        waiting, retrying, late, approve = (asyncio.Event() for _ in range(4))
        self.addCleanup(late.set)  # Release the simulated late reply even if an assertion fails.

        async def pair_tv(host):
            if host == "192.168.1.6":
                waiting.set()
                try:
                    await late.wait()
                except asyncio.CancelledError:
                    # Simulate an approval already on its way back from the TV.
                    await late.wait()
                return {"model": "stale"}, "stale"
            retrying.set()
            await approve.wait()
            return {"model": "replacement"}, "replacement"

        watch = self.room.monitor
        with (
            patch.object(devices, "read_tv", subscribed_tv),
            patch.object(devices, "pair_tv", pair_tv),
            patch.object(devices, "receiver", return_value={"on": False}) as receiver,
        ):
            async with asyncio.timeout(5):
                watch.start(WIFI, continuous=True)
                original = watch.tasks["tv"]
                first = asyncio.create_task(self.post("tv", host="192.168.1.6", replace=TV))
                await waiting.wait()
                receiver.return_value = {"on": True}
                watch.poll()
                await watch.tasks["denon"]
                self.assertEqual(self.room.devices.readings()["denon"], {"on": True})

                await self.post("allow-pairing", owner=None, allow=False)
                self.room.lan.pairing_owner = "phone"
                second = asyncio.create_task(self.post("tv", "two", host="192.168.1.7", replace=TV))
                await retrying.wait()
                late.set()
                with self.assertRaisesRegex(Problem, "cancelled"):
                    await first
                with self.assertRaises(Problem):
                    await self.post("cancel-pairing", device="tv")
                self.assertEqual(Profile(self.path).data["tv"], saved)
                self.assertIs(watch.tasks["tv"], original)
                self.assertFalse(original.done())
                self.assertEqual(self.room.devices.tv.host, TV)
                self.assertEqual(self.room.devices.readings()["tv"]["model"], "saved")

                approve.set()
                self.assertEqual((await second).status, 200)
                await asyncio.sleep(0)
                self.assertTrue(original.cancelled())
                self.assertEqual(receiver.await_count, 2)
                self.assertEqual(self.room.devices.tv.host, "192.168.1.7")
                self.assertEqual(Profile(self.path).data["tv"]["model"], "replacement")

    async def test_local_cancel_interrupts_wait_and_does_not_revoke_webmin(self):
        started = asyncio.Event()

        saved = {"host": TV, "key": seal("saved", "lg/" + TV)}
        self.profile.set("tv", saved)

        async def wait_for_tv(client):
            self.assertIsNone(client.client_key)
            started.set()
            await asyncio.Future()

        with (
            patch.object(WebOsClient, "connect", wait_for_tv),
            patch.object(WebOsClient, "disconnect") as close,
        ):
            async with asyncio.timeout(5):
                task = asyncio.create_task(self.post("tv", owner=None, host=TV))
                await started.wait()
                with self.assertRaises(Problem):
                    await self.post("cancel-pairing", device="tv")
                self.assertEqual((await self.post("cancel-pairing", owner=None, device="tv")).status, 200)
                with self.assertRaisesRegex(Problem, "cancelled"):
                    await task
        close.assert_awaited_once()
        self.assertEqual(self.room.lan.pairing_owner, "phone")
        self.assertEqual(Profile(self.path).data["tv"], saved)

    async def test_shield_code_belongs_to_requester_and_cancel_keeps_switch_picker(self):
        attempt = Mock(spec=android_tv.Pairing)
        with (
            patch.object(android_tv, "begin_pairing", return_value=attempt),
            patch.object(devices, "read_entities", return_value=SWITCHES),
        ):
            await self.post("shield-start", host=SHIELD)
            await self.post("switches", **HA)
            finish = {"host": SHIELD, "code": "123ABC"}
            self.assertEqual((await self.post("shield", owner="tablet", **finish)).status, 403)
            with self.assertRaises(Problem):
                await self.post("shield", owner=None, **finish)
            with self.assertRaises(Problem):
                await self.post("shield", "stale", **finish)
            attempt.cancel.assert_not_called()
            await self.post("cancel-pairing", device="shield")
            attempt.cancel.assert_called_once()
            with self.assertRaises(Problem):
                await self.post("shield", **finish)
            attempt.finish.assert_not_awaited()
            self.assertIsNotNone(self.room.devices.candidate)
            await self.post("cancel-pairing", device="home_assistant")
            self.assertIsNone(self.room.devices.candidate)
            self.assertFalse(self.room.pairings.pending)
            self.assertEqual(self.room.lan.pairing_owner, "phone")

    async def test_switch_picker_expires_and_is_cleared_on_owner_change(self):
        with patch.object(devices, "read_entities", return_value=SWITCHES):
            with patch.dict(enrollment.SECONDS, home_assistant=0):
                await self.post("switches", **HA)
                await asyncio.sleep(0.01)
            self.assertIsNone(self.room.devices.candidate)
            await self.post("switches", "two", **HA)
            self.assertIsNotNone(self.room.devices.candidate)
            self.room.lan.pairing_owner = "tablet"
            self.assertIsNone(self.room.devices.candidate)
            self.assertNotIn("home_assistant", self.profile.data)

    @unittest.skipUnless(READER.is_file(), "Build puck_receiver first")
    async def test_denon_address_change_requires_selection_and_fresh_model_check(self):
        old, moved, other = "192.168.1.7", "192.168.1.8", "192.168.1.9"
        selected, duplicate = DenonPeer(), DenonPeer()
        hosts = {moved: await selected.serve(self), other: await duplicate.serve(self)}
        model = selected.model
        self.profile.set("denon", {"host": old, "model": model})
        self.profile.set("tv", {"host": TV, "key": seal("key", "lg/" + TV)})
        before = self.profile.file.read_bytes()
        rows = [{"device": "denon", "name": model, "model": model, "host": host} for host in hosts]

        # Redirect the native client's network socket only, leaving the real
        # verification, profile and room addresses intact.
        async def read(host, expected):
            if host == old:
                raise Problem("Unreachable")
            return await denon.receiver(hosts[host], expected)

        with (
            patch.object(devices, "receiver", read),
            patch.object(devices, "read_tv", subscribed_tv),
            patch.object(discovery, "scan", return_value=(rows, [])),
        ):
            watch = self.room.monitor
            watch.start(WIFI, continuous=True)
            stream = watch.tasks["tv"]
            await watch.tasks["denon"]
            self.assertIn("error", self.room.devices.readings()["denon"])
            matches = json.loads((await self.post("discover", device="denon")).body)["devices"]
            self.assertEqual([item["host"] for item in matches], [moved, other])
            self.assertFalse(any(item["saved"] for item in matches))
            with self.assertRaisesRegex(Problem, "Review"):
                await self.post("denon", host=moved, model=model)
            self.assertEqual(selected.identifications, 0)
            selected.model = "AVR-X1800H"
            with self.assertRaisesRegex(Problem, "model"):
                await self.post("denon", host=moved, model=model, replace=old)
            self.assertEqual(self.profile.file.read_bytes(), before)
            selected.model = model
            response = await self.post("denon", host=moved, model=model, replace=old)
            self.assertEqual(json.loads(response.body)["savedAddresses"]["denon"], moved)
            self.assertEqual(selected.identifications, 2)
            self.assertIs(stream, watch.tasks["tv"])
            self.assertFalse(stream.done())
            # A tab still showing the original address cannot replace the new one.
            with self.assertRaisesRegex(Problem, "Review"):
                await self.post("denon", host=other, model=model, replace=old)
            self.assertEqual(duplicate.identifications, 0)
            self.assertFalse(selected.writes or duplicate.writes)
        saved = Profile(self.path).data
        self.assertEqual(saved["denon"], {"host": moved, "model": model})
        self.assertEqual(saved["tv"], json.loads(before)["tv"])

    async def test_review_is_session_bound_and_a_changed_origin_needs_a_token(self):
        old = "https://192.168.1.5:9443"
        self.profile.set(
            "home_assistant", {"origin": old, "token": seal("private", "ha/" + old), "switches": {}}
        )
        before = self.profile.file.read_bytes()
        for owner in ("tablet", "phone"):
            state = json.loads((await self.room.live_state(False, owner=owner)).body)
            self.assertNotIn("profile", state)
            if owner == "phone":
                self.assertEqual(state["savedAddresses"], {"home_assistant": old})
            else:
                self.assertNotIn("savedAddresses", state)
        with patch.object(devices, "read_entities", return_value=SWITCHES) as read:
            with self.assertRaisesRegex(Problem, "Review"):
                await self.post("switches", **HA)
            with self.assertRaisesRegex(Problem, "token"):
                await self.post("switches", owner=None, origin=HA["origin"], replace=old, token="")
            read.assert_not_awaited()
            await self.post("switches", replace=old, **HA)
            read.assert_awaited_once_with(HA["origin"], HA["token"])
            await self.post("cancel-pairing", device="home_assistant")
        self.assertEqual(self.profile.file.read_bytes(), before)

    async def test_revoke_while_drawing_omits_saved_addresses(self):
        self.profile.set("shield", {"host": SHIELD, "key": "private"})

        async def frame(_readings):
            self.room.lan.pairing_owner = None
            return {}

        self.room.dial = SimpleNamespace(frame=frame)
        state = json.loads((await self.room.live_state(False, owner="phone")).body)
        self.assertFalse(state["pairing"])
        self.assertNotIn("savedAddresses", state)
        self.assertNotIn("roles", state)


@unittest.skipUnless(IMAGE.is_file(), "Build the live ESP32-P4 firmware first")
class ReopenTests(AndroidTVPeer, PairingApi):
    player_host = SHIELD

    async def asyncSetUp(self):
        await PairingApi.asyncSetUp(self)
        await AndroidTVPeer.asyncSetUp(self)

    async def test_saved_lg_and_shield_get_new_readings_without_pairing_again(self):
        # Stand in for the screens and their approval prompts only. Let the
        # installed clients handle LG state, Android credentials and app reports.
        registrations = []

        async def connect_lg(client):
            registrations.append(client.client_key)
            client.tv_info.system = {"modelName": "Sample TV"}
            client.tv_state.channels = []
            await client.set_power_state({"state": "Active"})
            if client.client_key is None:
                client.client_key = "sample-lg-key"
                await client.set_current_app_state("example.menu")
            else:
                await client.set_inputs_state([{"appId": "external.av", "id": "HDMI3", "label": "AVR"}])
                await client.set_current_app_state("external.av")
            return True

        with (
            patch.object(WebOsClient, "connect", connect_lg),
            patch.object(WebOsClient, "is_connected", return_value=True),
            patch.object(AndroidTVRemote, "async_start_pairing") as prompt,
            patch.object(AndroidTVRemote, "async_finish_pairing") as approve,
        ):
            initial = await self.post("tv", host=TV)
            self.assertEqual(json.loads(initial.body)["readings"]["tv"]["app_id"], "example.menu")
            await self.post("shield-start", host=SHIELD)
            await self.post("shield", host=SHIELD, code="123ABC")
            await self.room.close_watch(None)

            # Reopen from disk with no access to the previous clients or samples.
            room = app.Room(Profile(self.path))
            self.addAsyncCleanup(room.close_watch, None)
            self.assertIsNotNone(room.dial, room.settings_error)
            room.wifi = AsyncMock(return_value=WIFI)
            # The transport opens before the room monitor publishes its first app report.
            received = asyncio.Event()
            reading = shield.reading

            def report(state):
                sample = reading(state)
                received.set()
                return sample

            with patch.object(shield, "reading", report):
                await room.start_live()
                await asyncio.wait_for(received.wait(), timeout=5)
            response = await room.live_state(False)
            state = json.loads(response.body)
            self.assertEqual(registrations, [None, "sample-lg-key"])
            self.assertEqual(state["readings"]["tv"]["input_id"], "HDMI3")
            self.assertEqual(state["readings"]["shield"]["app_id"], self.initial_app)
            self.assertEqual(state["dial"]["page"], "home")
            self.assertNotIn("sample-lg-key", response.text)
            self.assertNotIn("PRIVATE KEY", response.text)
            self.assertNotIn("certificate", response.text)
            prompt.assert_awaited_once()
            approve.assert_awaited_once_with("123ABC")
            self.assertFalse(self.keys)
