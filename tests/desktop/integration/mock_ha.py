"""Run the compiled Windows client against an isolated loopback HA stand-in."""

import json
import os
import socket
import subprocess
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

# Exercise the full Windows environment buffer and verify the exact outgoing header.
TOKEN = "local.test_~-".ljust(1024, "A")


class FakeHA(BaseHTTPRequestHandler):
    def do_GET(self):
        self.server.requests.append((self.path, self.headers.get("Authorization")))
        entity = self.path.rsplit("/", 1)[-1]
        if entity == "media_player.slow" and not self.server.stalled:
            self.server.stalled = True
            self.send_response(200)
            self.send_header("Content-Length", "100")
            self.end_headers()
            time.sleep(4.5)
        elif entity == "media_player.closed":
            self.connection.shutdown(socket.SHUT_RDWR)
            self.connection.close()
        elif entity == "media_player.blocked":
            self.send_error(401)
        elif entity == "media_player.redirect":
            self.send_response(302)
            self.send_header("Location", "/must-not-follow")
            self.end_headers()
        else:
            state = {
                "entity_id": entity,
                "state": "on",
                "attributes": {"volume_level": 0.48, "source": "HDMI 2"},
            }
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.end_headers()
            self.wfile.write(b"{" if entity == "media_player.bad" else json.dumps(state).encode())


with ThreadingHTTPServer(("127.0.0.1", 0), FakeHA) as server:
    server.requests = []
    server.stalled = False
    threading.Thread(target=server.serve_forever, daemon=True).start()
    try:
        subprocess.run(
            [sys.argv[1], str(server.server_port)],
            check=True,
            timeout=20,
            env={**os.environ, "PUCK_HA_TOKEN": TOKEN},
        )
    finally:
        server.shutdown()
    expected = [
        (f"/api/states/media_player.{name}", "Bearer " + TOKEN)
        for name in ("denon", "lg", "slow", "denon", "lg", "slow", "blocked", "redirect", "bad", "closed")
    ]
    if server.requests != expected:
        raise AssertionError("Unexpected request path, authentication or redirect")
