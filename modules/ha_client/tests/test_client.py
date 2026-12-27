"""Run this suite from the parent of ha_client, with only its own requirements."""

import asyncio
import json
import unittest
from pathlib import Path

from aiohttp import web
from aiohttp.test_utils import TestServer
from ha_client import (
    AccessDenied,
    Error,
    activate_scene,
    read_entities,
    read_ir_commands,
    read_remotes,
    send_ir,
    set_power,
    valid_token,
)


class ClientTests(unittest.IsolatedAsyncioTestCase):
    async def asyncSetUp(self):
        self.calls = []
        app = web.Application()
        app.router.add_route("*", "/{rest:.*}", self.handle)
        server = TestServer(app)
        await server.start_server()
        self.addAsyncCleanup(server.close)
        self.origin = str(server.make_url("/"))
        self.release = asyncio.Event()
        self.addCleanup(self.release.set)

    async def handle(self, request):
        self.calls.append((request.method, request.path))
        if request.headers.get("Authorization") != "Bearer fixture":
            return web.Response(status=401)
        if request.method == "POST":
            self.body = await request.json()
            if request.path == "/api/services/puck_ir/list_commands":
                self.assertIn("return_response", request.query)
                return web.json_response(
                    {"changed_states": [{"private": "omit"}], "service_response": self.pack},
                    status=self.status,
                )
            if self.body["entity_id"] == "scene.lost":
                request.transport.close()
            # A service reply is never evidence of a confirmed change.
            return web.json_response([{"entity_id": "switch.a", "state": "on"}])
        if request.path.endswith("redirect"):
            raise web.HTTPFound("/unexpected")
        if request.path.endswith("absent"):
            raise web.HTTPNotFound()
        if request.path.endswith("failed"):
            raise web.HTTPServiceUnavailable()
        if request.path.endswith("denied"):
            raise web.HTTPForbidden()
        if request.path.endswith("stalled"):
            await self.release.wait()
        item = {"entity_id": "switch.a", "state": "off", "attributes": {"friendly_name": "Left"}}
        if request.path == "/api/states":
            return web.json_response(
                [
                    item,
                    {"entity_id": "light.lamp"},
                    {"entity_id": "sensor.ignored"},
                    {"entity_id": "remote.den", "attributes": {"friendly_name": "IR hub"}},
                    {"entity_id": "infrared.ir_tx", "attributes": {"device_class": "emitter"}},
                    {"entity_id": "infrared.ir_rx", "attributes": {"device_class": "receiver"}},
                    {"entity_id": "scene.movie", "state": "2026-01-01"},
                ]
            )
        return web.json_response(item)

    async def test_ir_list_is_one_read_for_one_emitter(self):
        self.status = 200
        entity = "infrared.ir_tx"
        expected = {
            "entity_id": entity,
            "ha_version": "2026.11.0",
            "unavailable": False,
            "devices": {"disc": ["Play", "Previous chapter"]},
        }
        self.pack = {**expected, "private": "omit"}
        self.assertEqual(await read_ir_commands(self.origin, "fixture", entity), expected)
        self.assertEqual(self.body, {"entity_id": entity})
        for other in ("remote.den", "infrared.ir_tx/other"):
            with self.assertRaises(Error):
                await read_ir_commands(self.origin, "fixture", other)
        self.assertEqual(self.calls, [("POST", "/api/services/puck_ir/list_commands")])
        for invalid in (
            {"entity_id": "infrared.other"},
            {"devices": {"disc": {"raw": [300, -300]}}},
            {"devices": {"disc": ["b64:raw"]}},
        ):
            self.pack = {**expected, **invalid}
            with self.assertRaises(Error):
                await read_ir_commands(self.origin, "fixture", entity)

    async def test_ir_list_permission_is_specific_to_the_emitter(self):
        self.status = 200
        for code, message in (
            ("denied", "cannot control"),
            ("no_pack", "key file"),
            ("not_emitter", "IR emitter"),
        ):
            self.pack = {"error": code}
            with self.assertRaisesRegex(Error, message) as failed:
                await read_ir_commands(self.origin, "fixture", "infrared.ir_tx")
            self.assertNotIsInstance(failed.exception, AccessDenied)
        self.status = 404
        with self.assertRaisesRegex(Error, "update puck_ir"):
            await read_ir_commands(self.origin, "fixture", "infrared.ir_tx")
        with self.assertRaises(AccessDenied):
            await read_ir_commands(self.origin, "wrong", "infrared.ir_tx")

    async def test_named_keys(self):
        targets = await read_remotes(self.origin, "fixture")
        self.assertEqual(set(targets), {"remote.den", "infrared.ir_tx"})
        self.assertEqual(targets["remote.den"]["label"], "IR hub")
        for entity, service in (("remote.den", "remote"), ("infrared.ir_tx", "puck_ir")):
            self.assertEqual(await send_ir(self.origin, "fixture", entity, "TV", "Channel up"), "sent")
            self.assertEqual(self.calls[-1], ("POST", f"/api/services/{service}/send_command"))
            self.assertEqual(self.body, {"entity_id": entity, "device": "TV", "command": "Channel up"})
        for entity, command in (("light.lamp", "Up"), ("remote.den", "b64:abc"), ("remote.den", "/up")):
            with self.assertRaises(Error):
                await send_ir(self.origin, "fixture", entity, "TV", command)
        self.assertEqual(len(self.calls), 3)

    async def test_read_only(self):
        with self.assertRaises(AccessDenied):
            await read_entities(self.origin, "bad")
        entities = await read_entities(self.origin, "fixture")
        self.assertEqual(list(entities), ["switch.a", "light.lamp", "scene.movie"])
        self.assertEqual(entities["scene.movie"]["state"], "ready")
        with self.assertRaises(Error):
            await read_entities(self.origin, "fixture", ["switch.redirect"])
        self.assertEqual(
            self.calls,
            [("GET", "/api/states"), ("GET", "/api/states"), ("GET", "/api/states/switch.redirect")],
        )

    async def test_specific_reads_check_the_returned_entity(self):
        self.assertEqual(await read_entities(self.origin, "fixture", ["switch.absent"]), {})
        with self.assertRaises(Error):
            await read_entities(self.origin, "fixture", ["switch.b"])

    async def test_partial_reads_isolate_missing_and_slow_outlets(self):
        names = ["switch.a", "switch.failed", "switch.stalled", "switch.absent", "switch.b"]
        states = await read_entities(self.origin, "fixture", names, allow_partial=True, request_timeout=0.5)
        self.assertEqual(states, {"switch.a": {"state": "off", "label": "Left"}})
        self.assertEqual(len(self.calls), len(names))
        with self.assertRaises(Error):
            await read_entities(self.origin, "fixture", ["switch.failed"], allow_partial=True)
        with self.assertRaises(Error):
            await read_entities(self.origin, "fixture", ["switch.a", "switch.failed"])

    async def test_partial_reads_stop_on_account_rejection(self):
        with self.assertRaises(AccessDenied):
            await read_entities(
                self.origin, "fixture", ["switch.failed", "switch.a", "switch.denied"], allow_partial=True
            )

    async def test_power_needs_a_fresh_read(self):
        self.assertEqual(await set_power(self.origin, "fixture", "switch.a", "on"), "sent")
        self.assertEqual(self.body, {"entity_id": "switch.a"})
        latest = await read_entities(self.origin, "fixture", ["switch.a"])
        self.assertEqual(latest["switch.a"], {"state": "off", "label": "Left"})
        self.assertEqual(await set_power(self.origin, "fixture", "light.lamp", "off"), "sent")
        self.assertEqual(self.body, {"entity_id": "light.lamp"})
        self.assertEqual(
            self.calls,
            [
                ("POST", "/api/services/switch/turn_on"),
                ("GET", "/api/states/switch.a"),
                ("POST", "/api/services/light/turn_off"),
            ],
        )

    async def test_lost_scene_reply_is_not_replayed(self):
        self.assertEqual(await activate_scene(self.origin, "fixture", "scene.lost"), "uncertain")
        self.assertEqual(self.body, {"entity_id": "scene.lost"})
        self.assertEqual(self.calls, [("POST", "/api/services/scene/turn_on")])

    async def test_invalid_fields_never_reach_the_server(self):
        with self.assertRaises(Error):
            await read_entities(self.origin + "path", "fixture")
        with self.assertRaises(Error):
            await set_power(self.origin, "fixture", "switch.a", "toggle")
        with self.assertRaises(Error):
            await activate_scene(self.origin, "fixture", "switch.a")
        with self.assertRaises(Error):
            await read_entities(self.origin, " fixture")
        self.assertEqual(self.calls, [])


class ValidationTests(unittest.TestCase):
    def test_token_payloads(self):
        cases = Path(__file__).with_name("token_cases.json")
        for case in json.loads(cases.read_text(encoding="ascii")):
            with self.subTest(case=case):
                token = case["token"] * case.get("repeat", 1)
                self.assertEqual(valid_token(token), case["valid"])
