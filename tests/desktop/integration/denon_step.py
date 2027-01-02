"""Drive only a hidden copy of puck.exe against a loopback main zone."""

import ctypes as ct
import json
import shutil
import subprocess
import sys
import time
from ctypes import wintypes as win
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path
from tempfile import TemporaryDirectory
from threading import Event, Thread
from types import SimpleNamespace

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "desktop" / "players"))
from room_watch import follow

MODEL = "/goform/Deviceinfo.xml"
ZONE = "/goform/AppCommand.xml"
DETAILS = "/goform/AppCommand0300.xml"
STEP = "/goform/formiPhoneAppVolume.xml?1+-45.5"


class Receiver(BaseHTTPRequestHandler):
    def do_GET(self):
        self.server.requests.append(self.path)
        if self.path == MODEL:
            return self.reply("<Device_Info><ModelName>AVR-X3900H</ModelName></Device_Info>")
        if self.path == STEP and self.server.case == "lost":
            # The next zone read will reflect the change, even without a reply here.
            self.close_connection = True
            return None
        if self.path == STEP and self.server.case != "failed":
            return self.reply("<ok/>")
        self.send_error(503)
        return None

    def do_POST(self):
        self.rfile.read(int(self.headers["Content-Length"]))
        paths = self.server.requests
        paths.append(self.path)
        if self.path == DETAILS and self.server.case == "record":
            return self.reply(
                "<rx><cmd><name>GetAudioInfo</name><list>"
                '<param name="signal">PCM</param><param name="room">private-room</param>'
                "</list></cmd></rx>"
            )
        if self.path != ZONE:
            return self.send_error(404)
        if self.server.case == "record" and paths.count(ZONE) == 3:
            return self.send_error(503, "private-error")
        # Change the level only after the worker has re-identified the receiver.
        db = -45.0
        if self.server.case == "reverse" and paths.count(MODEL) == 2:
            self.server.checking.set()
            if not self.server.release.wait(timeout=3):
                return self.send_error(503)
        if self.server.case == "remote" and paths.count(MODEL) >= 2:
            db = -47.0
        elif self.server.case == "disconnect" and paths.count(MODEL) == 2:
            # The final guard loses its connection. A new model check can recover.
            self.close_connection = True
            return None
        elif STEP in paths and self.server.case != "failed":
            db = -45.5
            if self.server.case == "input":
                self.server.route = "MPLAY"
            if self.server.case == "takeover" and paths[paths.index(STEP) + 1 :].count(ZONE) > 1:
                db = -47.0
        route = "private-input" if self.server.case == "record" else self.server.route
        self.reply(
            f"<rx><cmd><zone1>ON</zone1></cmd><cmd><zone1><source>{route}</source></zone1></cmd>"
            f"<cmd><zone1><volume>{db}</volume></zone1></cmd><cmd><zone1>off</zone1></cmd>"
            "<cmd><surround>Stereo</surround></cmd></rx>"
        )
        return None

    def reply(self, xml):
        data = xml.encode()
        self.send_response(200)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def log_message(self, *args):
        pass


user = ct.WinDLL("user32", use_last_error=True)
user.FindWindowExW.argtypes = (win.HWND, win.HWND, win.LPCWSTR, win.LPCWSTR)
user.FindWindowExW.restype = win.HWND
user.GetWindowThreadProcessId.argtypes = (win.HWND, ct.POINTER(win.DWORD))
user.SendMessageTimeoutW.argtypes = (
    win.HWND,
    win.UINT,
    win.WPARAM,
    win.LPARAM,
    win.UINT,
    win.UINT,
    ct.POINTER(ct.c_size_t),
)


def window(pid):
    hwnd = None
    while hwnd := user.FindWindowExW(None, hwnd, "PuckSimulator", None):
        owner = win.DWORD()
        user.GetWindowThreadProcessId(hwnd, ct.byref(owner))
        if owner.value == pid:
            return hwnd
    return None


def wait_for(predicate):
    end = time.monotonic() + 5
    while time.monotonic() < end:
        if result := predicate():
            return result
        time.sleep(0.025)
    raise AssertionError("Timed out waiting for test window or receiver")


def follow_inputs(proc, server):
    # Hold a Cast reply across the first switch. The real viewer must still
    # request the disc and the launcher must discard the old Cast reading.
    started, release, disc_closed = Event(), Event(), Event()
    reports = []

    def cast():
        started.set()
        release.wait(timeout=10)
        yield {"playback": {"state": "PLAYING"}}

    def disc():
        try:
            while True:
                yield {"playback": {"state": "PAUSED"}}
        finally:
            disc_closed.set()

    def forward(line):
        reports.append(json.loads(line))
        proc.stdin.write(line)

    feed = SimpleNamespace(stdout=proc.stdout, stdin=SimpleNamespace(write=forward))
    thread = Thread(target=follow, args=(feed, {"cast": cast, "disc": disc}))
    thread.start()
    try:
        wait_for(started.is_set)
        server.route = "BD"
        wait_for(lambda: reports)
        assert reports[0] == {"session": 2, "playback": {"state": "PAUSED"}}, reports
        release.set()
        server.route = "TV Audio"
        wait_for(disc_closed.is_set)
        server.route = "Media Player"
        wait_for(lambda: reports[-1]["session"] == 4)
        assert reports[-1]["playback"]["state"] == "PLAYING"
        assert {row["session"] for row in reports} == {2, 4}, reports
    finally:
        release.set()
    return thread


def shield_keys(proc, server, send):
    # Use the real two-way pipe. Only the first tap should reach the launcher.
    events = []
    reader = Thread(target=events.extend, args=(proc.stdout,))
    reader.start()
    status = {"is_on": True, "app_id": "example.video", "revision": 4}

    def report():
        proc.stdin.write((json.dumps(status) + "\n").encode())
        send(0x113, 1)
        send(0x00F)  # Present the reported app before pressing a key.

    report()
    send(0x100, 39)  # Right on the matching input
    wait_for(lambda: events)
    assert events == [b"4 right\n"], events
    assert server.requests.count(ZONE) >= 2
    status["result"] = "Preview only"
    report()

    # The display still shows Media Player. Only a new read can detect the switch.
    before = server.requests.count(ZONE)
    server.route = "BD"
    send(0x100, 32)  # Space
    wait_for(lambda: server.requests.count(ZONE) > before)
    return reader, events


def exercise(exe, server, case, *args):
    server.requests = paths = []
    server.case = case
    if case == "reverse":
        server.checking = Event()
        server.release = Event()
    server.route = "Media Player" if case in ("follow", "shield") else "BD"
    hidden = subprocess.STARTUPINFO()
    hidden.dwFlags |= subprocess.STARTF_USESHOWWINDOW
    hidden.wShowWindow = subprocess.SW_HIDE
    mode = args[0] if args else ""
    feed = (
        subprocess.PIPE
        if case in ("room", "follow", "tv", "shield") or mode in ("--cast-feed", "--disc-feed", "--heos-feed")
        else None
    )
    changes = subprocess.PIPE if case in ("follow", "shield") else None
    proc = subprocess.Popen(
        [exe, *args], cwd=exe.parent, startupinfo=hidden, stdin=feed, stdout=changes, bufsize=0
    )
    try:
        hwnd = wait_for(lambda: window(proc.pid))

        def send(message, wparam=0, lparam=0):
            if not user.SendMessageTimeoutW(hwnd, message, wparam, lparam, 2, 3000, None):
                raise ct.WinError(ct.get_last_error())

        def tap(x, y):
            send(0x201, 1, x | y << 16)  # button down
            send(0x202, 0, x | y << 16)
            send(0x00F)  # paint the updated controls

        def wheel(detents):
            send(0x20A, (detents * 120 & 0xFFFF) << 16)

        def output_log():
            edit = user.FindWindowExW(hwnd, None, "Edit", None)
            buf = ct.create_unicode_buffer(65536)
            assert edit and user.SendMessageTimeoutW(edit, 0x00D, len(buf), ct.addressof(buf), 2, 3000, None)
            return buf.value

        if case == "demo" and not mode:
            send(0x00F)  # Present the dial before tapping its LVGL controls.
            wheel(1)
            tap(302, 297)
            wait_for(lambda: "SIM  Sent Denon volume +0.5 dB" in output_log())
            assert "Play/Pause to Shield" in output_log(), output_log()
            wait_for(lambda: "Denon reported -31.5 dB" in output_log())
            send(0x100, ord("H"))
            send(0x100, ord("L"))
            wheel(-1)
            wait_for(lambda: "Refreshing without retry" in output_log())
            assert output_log().count("Sent Denon volume -0.5 dB to -34.0") == 1
            for _ in range(201):
                send(0x100, 32)  # Immediate playback events fill the bounded log.
            assert len(output_log().splitlines()) == 200
            send(0x111, 401)  # Clear the window log.
            assert not output_log()

        if case == "demo" and mode == "--denon-replay":
            for key in (32, 37, 39, 36):  # Space, left, right, Home.
                send(0x100, key)
        if case != "demo":
            wait_for(lambda: ZONE in paths)
            time.sleep(0.15)
            send(0x113, 1)  # collect the initial read
        if case == "shield":
            reader, events = shield_keys(proc, server, send)
        if case == "tv":
            proc.stdin.write(b'{"power":"Active","input_id":"HDMI3"}\n')
            send(0x113, 1)
        if case == "room" or mode in ("--cast-feed", "--disc-feed", "--heos-feed"):
            proc.stdin.write(b'{"playback":{"state":"PAUSED","position_ms":3000,"duration_ms":8000}}\n')
            proc.stdin.flush()
            send(0x113, 1)
        send(0x00F)
        wheel(-1)  # locked
        tap(710, 425)
        send(0x100, 27)  # Escape
        wheel(-1)
        tap(710, 425)
        send(0x008)  # lost focus
        wheel(-1)
        time.sleep(0.15)
        assert STEP not in paths, (case, paths)
        if mode == "--denon-step":
            assert paths == [MODEL, ZONE], (case, paths)
        tap(710, 425)
        if case == "success":
            tap(302, 475)
            wait_for(lambda: STEP in paths)
        wheel(-8)
        if case == "reverse":
            # Reverse during the actual final main-zone read. Neither
            # this turn nor a subsequent downward turn can send a step.
            try:
                assert server.checking.wait(timeout=2)
                wheel(1)
            finally:
                server.release.set()
        wheel(-2)
        if mode == "--denon-step":
            wait_for(lambda: paths.count(MODEL) >= 2 and paths[-1] != MODEL)
            if case == "success":
                wait_for(lambda: paths[-1] == ZONE)
        time.sleep(0.35)
        wheel(-1)
        if case == "record":
            wait_for(lambda: len(Path(args[-1]).read_bytes().splitlines()) >= 3)
        if case in ("room", "tv"):
            before = paths.count(ZONE)
            proc.stdin.close()
            wait_for(lambda: paths.count(ZONE) > before)  # Losing a feed leaves the AVR polling.
        if case == "follow":
            reader = follow_inputs(proc, server)
        if case in ("success", "takeover"):
            wait_for(lambda: "confirmed -45.5 dB" in output_log())
            assert output_log().count("LIVE  Sent Denon volume -0.5 dB to -45.5 dB via HTTP") == 1
        if case == "takeover":
            wait_for(lambda: "Denon now reports -47.0 dB" in output_log())
            wheel(-1)
        if case in ("lost", "failed"):
            level = "-45.5" if case == "lost" else "-45.0"
            wait_for(lambda: f"Denon now reports {level} dB" in output_log())
            assert "Denon request failed. No write retry." in output_log()
            assert "confirmed -45.5 dB" not in output_log()
        if case == "input":
            wait_for(lambda: "source, mode or mute changed" in output_log())
            assert "confirmed -45.5 dB" not in output_log()
        if case in ("remote", "disconnect", "reverse"):
            assert STEP not in paths, (case, paths)
            wait_for(lambda: "No step sent" in output_log())
            assert "Sent Denon volume" not in output_log()
            if case == "disconnect":
                wait_for(lambda: "Denon now reports -45.0 dB" in output_log())
        if mode == "--denon-step":
            assert output_log().count("ms from gesture") == 1, output_log()
        if case == "shield":
            assert "Shield preview. No key sent." in output_log()
        send(0x010)  # close this copy only
        assert proc.wait(timeout=5) == 0
        if case in ("follow", "shield"):
            reader.join(timeout=3)
            assert not reader.is_alive()
        if case == "shield":
            assert events == [b"4 right\n"], events
            assert set(paths) == {MODEL, ZONE}, paths
    finally:
        if proc.poll() is None:
            proc.kill()
            proc.wait()
    if case == "demo":
        assert not paths, paths
    elif case in ("observer", "room", "tv", "follow", "record", "shield"):
        assert set(paths) <= {MODEL, ZONE, DETAILS}, paths
    else:
        writes = [path for path in paths if path not in (MODEL, ZONE)]
        assert writes == ([] if case in ("remote", "disconnect", "reverse") else [STEP]), (case, paths)
        if writes:
            i = paths.index(STEP)
            # This HTTP/1.0 receiver closes every response. Check the final
            # guard, the write and the readback, even with a lost reply.
            assert paths[i - 3 : i] == [MODEL, ZONE, MODEL], paths
            assert paths[i + 1 : i + 3] == [MODEL, ZONE], paths


with TemporaryDirectory() as folder, HTTPServer(("127.0.0.1", 0), Receiver) as server:
    exe = Path(shutil.copyfile(sys.argv[1], Path(folder) / "puck.exe"))
    config = {"denon": {"host": "127.0.0.1", "port": server.server_port, "model": "AVR-X3900H"}}
    exe.with_name("config.example.json").write_text("{}")
    exe.with_name("config.local.json").write_text(json.dumps(config))
    Thread(target=server.serve_forever, daemon=True).start()
    try:
        exercise(exe, server, "demo", "--denon-step-demo")
        exercise(exe, server, "observer", "--denon")
        exercise(exe, server, "demo", "--room-demo")
        exercise(exe, server, "demo", "--tv-demo")
        exercise(exe, server, "tv", "--tv-feed")
        exercise(exe, server, "shield", "--shield-feed", "Media Player")
        exercise(exe, server, "room", "--room-feed", "BD")
        exercise(exe, server, "room", "--disc-feed", "BD")
        exercise(exe, server, "room", "--heos-feed", "BD")
        exercise(exe, server, "follow", "--room-watch", "Media Player", "BD")
        for case in ("success", "reverse", "remote", "failed", "lost", "disconnect", "input", "takeover"):
            exercise(exe, server, case, "--denon-step", "-45")

        log = exe.with_name("receiver.local.jsonl")
        exercise(exe, server, "record", "--denon-record", log)
        assert server.requests[:6] == [MODEL, ZONE, MODEL, DETAILS, MODEL, ZONE]
        data = log.read_bytes()
        assert b"private-" not in data and b"127.0.0.1" not in data
        rows = [json.loads(line) for line in data.splitlines()]
        assert rows[0]["zone"]["input"] == rows[1]["zone"]["input"] == "Input 1"
        assert rows[0]["zone"]["muted"] is False and rows[1]["signal"]["codec"] == "PCM"
        assert rows[1]["at_ms"] >= rows[0]["at_ms"] + rows[1]["read_ms"]
        assert rows[2]["unavailable"] and "zone" not in rows[2]
        # Replay has no dependency on either config file and must issue no requests.
        exe.with_name("config.local.json").write_text("not JSON")
        exercise(exe, server, "demo", "--shield-demo")
        exercise(exe, server, "demo", "--denon-replay", log)
        # Offline rehearsals use the embedded factory image even with a broken local file.
        exe.with_name("config.example.json").unlink()
        for behavior in ("standby", "both"):
            exercise(exe, server, "demo", "--tv-link", behavior)
        preview = exe.with_name("display only.json")
        settings = json.dumps(
            {
                "display": {
                    "elapsed_time": True,
                    "show_video": False,
                    "theme": {"colors": {"accent": "#FFBB65"}},
                }
            }
        )
        preview.write_text(settings)
        for flags in [
            ("--tv-demo",),
            ("--room-demo",),
            ("--cast-feed",),
            ("--disc-feed",),
            ("--heos-feed",),
            ("--denon-replay", log),
            ("--shield-demo",),
            ("--denon-demo",),
            ("--denon-step-demo",),
        ]:
            exercise(exe, server, "demo", *flags, "--display", preview)
        assert preview.read_text() == settings and log.read_bytes() == data
        assert exe.with_name("config.local.json").read_text() == "not JSON"
        exe.with_name("config.local.json").unlink()
        exercise(exe, server, "demo", "--hid-demo")
        exercise(exe, server, "demo")
        assert not exe.with_name("config.local.json").exists()
    finally:
        server.shutdown()
