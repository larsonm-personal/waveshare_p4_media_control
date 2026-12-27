"""Check the switch adapter's actual Windows HTTP requests on loopback."""

import json
import os
import socket
import subprocess
import sys
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer


class Switches(BaseHTTPRequestHandler):
    def reply(self, data):
        body = json.dumps(data).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        self.server.calls.append(("GET", self.path, self.headers.get("Authorization")))
        entity = self.path.rsplit("/", 1)[-1]
        if entity == "switch.private_missing":
            self.send_error(503)
            return
        if entity == "switch.private_blocked":
            self.send_error(401)
            return
        if entity == "switch.private_swapped":
            entity = "switch.private_other"
        self.reply({"entity_id": entity, "state": self.server.states.get(entity, "on")})

    def do_POST(self):
        data = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        self.server.calls.append(
            ("POST", self.path, self.headers.get("Authorization"), self.headers.get("Content-Type"), data)
        )
        entity = data["entity_id"]
        if entity == "switch.private_refused":
            self.send_error(401)
            return
        state = "on" if self.path.endswith("/turn_on") else "off"
        if entity == "switch.private_stuck":
            self.reply([])  # Accepted, but the outlet hasn't changed.
            return
        self.server.states[entity] = state
        if entity == "switch.private_z":
            self.connection.shutdown(socket.SHUT_RDWR)
            self.connection.close()
            return
        self.reply([{"entity_id": entity, "state": state}])

    def log_message(self, *args):
        pass


def read(name):
    return ("GET", f"/api/states/switch.private_{name}", "Bearer switch-test-token")


def write(name, state):
    return (
        "POST",
        f"/api/services/switch/turn_{state}",
        "Bearer switch-test-token",
        "application/json",
        {"entity_id": f"switch.private_{name}"},
    )


with ThreadingHTTPServer(("127.0.0.1", 0), Switches) as server:
    server.calls = []
    server.states = {"switch.private_lamp": "off"}
    threading.Thread(target=server.serve_forever, daemon=True).start()
    try:
        subprocess.run(
            [sys.argv[1], str(server.server_port)],
            check=True,
            timeout=15,
            env={**os.environ, "PUCK_HA_TOKEN": "switch-test-token"},
        )
    finally:
        server.shutdown()
    expected = [
        read("z"),
        write("z", "off"),
        read("z"),
        read("a"),
        write("a", "off"),
        read("a"),
        read("z"),
        read("a"),
        read("missing"),
        read("missing"),
        read("missing"),
        read("swapped"),
        read("blocked"),
        read("lamp"),
        write("lamp", "on"),
        read("lamp"),
        read("lamp"),
        read("stuck"),
        write("stuck", "off"),
        read("stuck"),
        *([read("stuck"), write("stuck", "off"), read("stuck")] * 2),
        read("refused"),
        write("refused", "off"),
        (
            "POST",
            "/api/services/light/turn_on",
            "Bearer switch-test-token",
            "application/json",
            {"entity_id": "light.reading"},
        ),
    ]
    if server.calls != expected:
        raise AssertionError("Unexpected switch requests, order or authorization")
