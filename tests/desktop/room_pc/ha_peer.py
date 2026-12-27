"""Loopback Home Assistant server for the live dial, pairing and scene tests."""

import asyncio

from aiohttp import web

TOKEN = "private-accessory-test-token"
LAMP = "light.private_ceiling"
SCENE = "scene.private_movie"
PLUG = "switch.private_lamp"
SUBS = {"sub_a": "switch.private_left", "sub_b": "switch.private_right"}


class HaPeer:
    def __init__(self):
        self.states = dict.fromkeys([*SUBS.values(), LAMP, PLUG], "off")
        self.requests = []
        self.unreachable = set()
        self.delayed = set()
        self.pending = {}
        self.stuck = self.lost_reply = self.refuse = False
        self.received = asyncio.Event()
        self.release = asyncio.Event()
        self.release.set()

    async def serve(self, test):
        server = web.Application()
        server.router.add_route("*", "/{path:.*}", self.handle)
        runner = web.AppRunner(server, access_log=None)
        await runner.setup()
        test.addAsyncCleanup(runner.cleanup)
        await web.TCPSite(runner, "127.0.0.1", 0).start()
        return f"http://127.0.0.1:{runner.addresses[0][1]}"

    async def handle(self, request):
        if request.headers.get("Authorization") != "Bearer " + TOKEN:
            raise web.HTTPUnauthorized
        if request.method == "GET":
            self.requests.append(request.path)
            rows = [{"entity_id": k, "state": v} for k, v in self.states.items()]
            if request.path == "/api/states":
                return web.json_response(rows)
            for item in rows:
                if request.path == "/api/states/" + item["entity_id"]:
                    entity = item["entity_id"]
                    if entity in self.unreachable:
                        raise web.HTTPServiceUnavailable
                    # The first check still returns the old state. Apply the
                    # relay change only after taking this response's snapshot.
                    if entity in self.pending:
                        self.states[entity] = self.pending.pop(entity)
                    return web.json_response(item)
            raise web.HTTPNotFound
        body = await request.json()
        self.requests.append((request.path, body))
        entity = body["entity_id"]
        domain = entity.split(".", 1)[0]
        value = request.path.rsplit("_", 1)[-1]
        if request.path != f"/api/services/{domain}/turn_{value}" or value not in ("on", "off"):
            raise web.HTTPBadRequest
        self.received.set()
        await self.release.wait()
        if self.refuse:
            raise web.HTTPBadRequest
        if domain == "scene":
            if entity != SCENE or value != "on":
                raise web.HTTPBadRequest
        elif entity in self.delayed:
            self.pending[entity] = value
        elif not self.stuck:
            self.states[entity] = value
        if self.lost_reply:
            request.transport.close()
        return web.json_response([])

    def writes(self):
        return [call for call in self.requests if isinstance(call, tuple)]
