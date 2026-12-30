"""Compare the shared All off trace with requests received on two loopback ports."""

import json
import os
import re
import socket
import subprocess
import sys
from http.server import BaseHTTPRequestHandler, HTTPServer
from threading import Thread

OUTLETS = {"switch.private_z": "Plug A", "switch.private_a": "Plug B"}
TOKEN = "shutdown-test-token"


class Room:
    def __init__(self, case):
        self.case = case
        self.now = -125  # The fixture reads the main zone at the start of every 125 ms tick.
        self.events = []
        self.power = "ON"
        self.final_guard = False
        self.plugs = dict.fromkeys(OUTLETS.values(), "on")

    def record(self, event):
        self.events.append((self.now, event))


class Handler(BaseHTTPRequestHandler):
    @property
    def room(self):
        return self.server.room

    def reply(self, text):
        data = text.encode()
        self.send_response(200)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def log_message(self, *args):
        pass


class Denon(Handler):
    def do_POST(self):
        self.rfile.read(int(self.headers["Content-Length"]))
        if self.path != "/goform/AppCommand.xml":
            return self.send_error(404)
        self.room.now += 125
        # The first zone poll after both final HA reads is the last tick
        # before dispatch. Swap the receiver only at the final model guard.
        if self.room.power == "ON" and sum(name == "Plug B=off" for _, name in self.room.events) == 2:
            self.room.final_guard = True
        if self.room.power == "OFF":
            self.room.record("Standby confirmed")
        self.reply(
            f"<rx><cmd><zone1>{self.room.power}</zone1></cmd><cmd><zone1><source>BD</source>"
            "</zone1></cmd><cmd><zone1><volume>-32.5</volume></zone1></cmd>"
            "<cmd><zone1>off</zone1></cmd><cmd><surround>Stereo</surround></cmd></rx>"
        )
        return None

    def do_GET(self):
        if self.path == "/goform/Deviceinfo.xml":
            changed = self.room.case == "wrong model" and self.room.final_guard
            self.room.record("Guard" if self.room.final_guard else "Identify")
            self.room.final_guard = False
            model = "OTHER" if changed else "AVR-X3900H"
            return self.reply(f"<Device_Info><ModelName>{model}</ModelName></Device_Info>")
        if self.path == "/goform/formiPhoneAppPower.xml?1+PowerStandby":
            self.room.record("Denon off")
            self.room.power = "OFF"
            return self.reply("<ok/>")
        self.send_error(404)
        return None


class HomeAssistant(Handler):
    def do_GET(self):
        entity = self.path.rsplit("/", 1)[-1]
        if self.path != "/api/states/" + entity or entity not in OUTLETS:
            return self.send_error(404)
        plug = OUTLETS[entity]
        state = self.room.plugs[plug]
        if plug == "Plug B" and state == "off" and self.room.case == "unreachable":
            self.room.record("Plug B unavailable")
            return self.send_error(503)
        self.room.record(f"{plug}={state}")
        self.reply(json.dumps({"entity_id": entity, "state": state}))
        return None

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        if (
            self.path != "/api/services/switch/turn_off"
            or set(body) != {"entity_id"}
            or self.headers.get("Authorization") != "Bearer " + TOKEN
        ):
            return self.send_error(400)
        plug = OUTLETS[body["entity_id"]]
        self.room.record(plug + " off")
        self.room.plugs[plug] = "off"
        if plug == "Plug B" and self.room.case in ("lost reply", "unreachable"):
            self.connection.shutdown(socket.SHUT_RDWR)
            self.connection.close()
            return None
        self.reply("[]")
        return None


def check(case, denon, ha):
    room = denon.room = ha.room = Room(case)
    run = subprocess.run(
        [sys.argv[1], str(denon.server_port), str(ha.server_port)],
        check=False,
        env={**os.environ, "PUCK_HA_TOKEN": TOKEN},
        timeout=15,
        capture_output=True,
        text=True,
    )
    print(case, run.stdout, sep="\n")
    trace = run.stdout
    observed = [event for _, event in room.events if event != "Identify"]

    def times(event):
        return [t for t, name in room.events if name == event]

    # The HTTP/1.0 fixture closes each response. Every zone read must be verified.
    assert times("Identify") == list(range(-125, room.now, 125)), room.events
    expected = ["Plug A=on", "Plug A off", "Plug A=off", "Plug B=on", "Plug B off"]
    if case == "unreachable":
        expected += ["Plug B unavailable"] * 3
        assert run.returncode == 2 and "Denon standby blocked" in trace
        assert "timed out on attempt 3/3" in trace
        retries = re.findall(
            r"\[(\d+) ms\] LOOPBACK  Read retry (\d/2)  Waiting for Plug B confirmation", trace
        )
        sent = times("Plug B off")[0]
        assert retries == [(str(sent + 4000), "1/2"), (str(sent + 8000), "2/2")]
        assert times("Plug B unavailable")[1:] == [sent + 4000, sent + 8000]
    else:
        expected += ["Plug B=off", "Plug A=off", "Plug B=off", "Guard"]
        if case == "wrong model":
            assert run.returncode == 1 and "Check Denon model" in run.stderr
        else:
            expected += ["Denon off", "Standby confirmed"]
            assert run.returncode == 0 and "Off ready" in trace
    assert observed == expected, (case, room.events, run.stderr)
    if case != "unreachable":
        # Both final GETs must start after the lead measured from B's first Off report.
        first_off, recheck_b = times("Plug B=off")
        assert first_off + 3000 <= times("Plug A=off")[-1] <= recheck_b

    writes = [
        (t, event, "Denon" if event == "Denon off" else "Home Assistant")
        for t, event in room.events
        if event.endswith(" off")
    ]
    logged = [
        (int(t), event, via)
        for t, event, via in re.findall(r"OUTPUT \[(\d+) ms\] LOOPBACK  .*?Sent (.*?) via (.*?) HTTP", trace)
    ]
    assert logged == writes and trace.count("Sent ") == len(writes), (logged, writes)
    assert "switch.private_" not in trace and TOKEN not in trace


with HTTPServer(("127.0.0.1", 0), Denon) as avr, HTTPServer(("127.0.0.1", 0), HomeAssistant) as ha:
    for service in (avr, ha):
        Thread(target=service.serve_forever, daemon=True).start()
    try:
        for case in ("normal", "lost reply", "unreachable", "wrong model"):
            check(case, avr, ha)
    finally:
        avr.shutdown()
        ha.shutdown()
