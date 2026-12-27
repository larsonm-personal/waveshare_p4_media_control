"""Serve the room UI and enforce access before dispatching equipment requests."""

import asyncio
import hashlib
import hmac
import secrets
import time

import aiohttp
from aiohttp import web

from .errors import Problem, SettingsError
from .network import LOCAL, PORT
from .paths import HERE, ROOT, SIM
from .storage.profile import NVS_SIZE

STATIC = HERE / "web"
FILES = {
    "/": STATIC / "room.html",
    "/discovery.js": STATIC / "discovery.js",
    "/home_assistant.js": STATIC / "home_assistant.js",
    "/setup.js": STATIC / "setup.js",
    "/remote_face.js": ROOT / "desktop/remotes/face.js",
    "/remote_button_edits.js": ROOT / "desktop/remotes/button_edits.js",
    "/ir_editor.js": STATIC / "ir_editor.js",
    "/roku_editor.js": STATIC / "roku_editor.js",
    "/remote_editor.js": STATIC / "remote_editor.js",
    "/remote_viewport.js": ROOT / "desktop/remotes/viewport.js",
    "/remote_view.js": STATIC / "remote_view.js",
    "/room.css": STATIC / "room.css",
    "/room.js": STATIC / "room.js",
    "/keyboard_usage.js": ROOT / "desktop/firmware/shared/keyboard_usage.js",
    "/live.js": STATIC / "live.js",
    "/readings.js": STATIC / "readings.js",
    "/routes.js": STATIC / "routes.js",
    "/recording.js": STATIC / "recording.js",
    "/comparison.js": STATIC / "comparison.js",
    "/audio.js": STATIC / "audio.js",
    "/picture.js": STATIC / "picture.js",
    "/bridge.js": STATIC / "bridge.js",
    "/panel_pixels.js": ROOT / "desktop/firmware/shared/panel_pixels.js",
    "/shell.css": ROOT / "desktop/firmware/shared/shell.css",
}
ADMIN_WEB = ROOT / "modules/local_admin/web"
for name in (
    "device_choice.js",
    "dial_knob.js",
    "dial_svg.js",
    "ring_picker.js",
    "pages_editor.js",
    "settings_editor.js",
    "webmin.css",
):
    FILES["/" + name] = ADMIN_WEB / name
for name in ("dial-icons.woff", "Montserrat-Medium.ttf"):
    FILES["/" + name] = ROOT / "build/desktop/room_pc" / name
COOKIE = "puck_session"
LOCAL_URL = "http://" + LOCAL


def revision(data):
    return '"' + hashlib.sha256(data).hexdigest() + '"'


def failure(message, status=400):
    return web.json_response({"error": message}, status=status)


class Portal:
    def __init__(self, lan, profile):
        self.lan = lan
        self.profile = profile
        self.ticket = secrets.token_urlsafe(32)
        self.local_session = secrets.token_urlsafe(32)
        self.last_seen = time.monotonic()

    def refresh_assets(self):
        # Publish the page and all its scripts together. Existing tabs identify
        # themselves on their next poll, before an old control can submit input.
        assets = {path: file.read_bytes() for path, file in FILES.items() if file.is_file()}
        if hasattr(self, "assets") and self.assets.keys() - assets.keys():
            raise ValueError("Missing Webmin asset")
        if b"__PUCK_BUILD__" not in assets["/"]:
            raise ValueError("Missing dashboard build marker")
        self.build = secrets.token_hex(8)
        assets["/"] = assets["/"].replace(b"__PUCK_BUILD__", self.build.encode(), 1)
        self.assets = assets

    def runner(self, api, cleanup, *, simulator):
        app = web.Application(client_max_size=NVS_SIZE + 1, middlewares=[self.guard])
        self.refresh_assets()
        for path in self.assets:
            app.router.add_get(path, self.static)
        app.router.add_get("/api/ready", self.ready)
        app.router.add_post("/api/login", self.login)
        app.router.add_post("/api/logout", self.logout)
        if simulator:
            app.router.add_get("/sim", self.simulator)
            app.router.add_get("/api/boot", self.boot)
            app.router.add_post("/api/save", self.save)
        app.router.add_route("*", "/api/{action}", api)
        app.on_cleanup.append(cleanup)
        return web.AppRunner(app, access_log=None, shutdown_timeout=2)

    @web.middleware
    async def guard(self, request, handler):
        # Decide from the socket, never from Forwarded or a caller-supplied host.
        local = not request.secure
        if local:
            if request.remote != "127.0.0.1" or request.host != LOCAL:
                return failure("Use the desktop shortcut.", 403)
            origin = LOCAL_URL
        else:
            lan = self.lan
            if (
                not lan.active
                or request.host != f"{lan.wifi.ip}:{PORT}"
                or not lan.wifi.accepts(request.remote)
            ):
                return failure("Sharing is closed.", 403)
            origin = "https://" + request.host
        if request.path.startswith("/api/") and (
            request.headers.get("X-Puck") != "1"
            or (request.method != "GET" and request.headers.get("Origin") != origin)
        ):
            return failure("Open the room on this server.", 403)
        cookie = request.cookies.get(COOKIE, "")
        authorized = (
            hmac.compare_digest(cookie.encode(), self.local_session.encode())
            if local
            else self.lan.authorized(cookie)
        )
        if request.path not in (*FILES, "/api/login", "/api/ready") and not authorized:
            return failure("Open Media Puck again or sign in.", 401)
        if authorized:
            self.last_seen = time.monotonic()
        if request.headers.get("X-Puck-Build", self.build) != self.build:
            return web.json_response({"reload": True}, status=409)
        try:
            response = await handler(request)
        except web.HTTPException:
            raise
        except (Problem, SettingsError) as error:
            response = failure(str(error))
        except aiohttp.ClientConnectorCertificateError:
            response = failure("The Home Assistant certificate did not match or is not trusted.")
        except (aiohttp.ClientError, TimeoutError):
            response = failure("No response. Check the server address, scheme and port.")
        except (ValueError, KeyError, TypeError):
            response = failure("Check the settings and try again.")
        except Exception:
            # Device and TLS errors can contain private data. Do not log their text.
            response = failure("Could not complete the operation. Check the connection and local files.", 500)
        response.headers.update(
            {
                "Cache-Control": "no-store",
                "Referrer-Policy": "no-referrer",
                "X-Content-Type-Options": "nosniff",
                "X-Frame-Options": "SAMEORIGIN",
                "Cross-Origin-Resource-Policy": "same-origin",
            }
        )
        if request.path != "/sim":
            response.headers["Content-Security-Policy"] = (
                "default-src 'self'; img-src 'self' data:; frame-ancestors 'none'; "
                "object-src 'none'; base-uri 'none'; form-action 'none'"
            )
        return response

    async def static(self, request):
        types = {
            ".html": "text/html",
            ".css": "text/css",
            ".js": "text/javascript",
            ".woff": "font/woff",
            ".ttf": "font/ttf",
        }
        return web.Response(body=self.assets[request.path], content_type=types[FILES[request.path].suffix])

    async def simulator(self, _request):
        html = await asyncio.to_thread(SIM.read_bytes)
        return web.Response(
            body=html.replace(b"</head>", b'<script src="/bridge.js"></script></head>', 1),
            content_type="text/html",
            charset="utf-8",
        )

    async def ready(self, request):
        if request.secure:
            return failure("Unknown request.", 404)
        return web.json_response({"id": revision(self.ticket.encode())})

    async def login(self, request):
        local = not request.secure
        form = await request.json()
        if local:
            if not hmac.compare_digest(form["ticket"].encode(), self.ticket.encode()):
                return failure("Reopen Media Puck to sign in.", 401)
            session = self.local_session
        else:
            session = await self.lan.login(form["password"])
        response = web.json_response({})
        response.set_cookie(COOKIE, session, httponly=True, secure=not local, samesite="Strict")
        return response

    async def logout(self, request):
        owner = request.cookies.get(COOKIE) if request.secure else None
        if owner and owner == self.lan.pairing_owner:
            self.lan.pairing_owner = None
        self.lan.sessions.pop(owner, None)
        response = web.json_response({})
        response.del_cookie(COOKIE)
        return response

    async def boot(self, _request):
        data = self.profile.load_nvs()
        return web.Response(body=data, headers={"ETag": revision(data)})

    async def save(self, request):
        data = await request.read()
        if len(data) != NVS_SIZE:
            return failure("Unexpected virtual storage size.")
        if request.headers.get("If-Match") != revision(self.profile.load_nvs()):
            return failure("Saved settings changed in another tab. Reload before editing.", 409)
        self.profile.save_nvs(data)
        return web.json_response({"revision": revision(data)})
