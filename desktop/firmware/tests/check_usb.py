"""Run the real espp Python client against the signed, emulated P4."""

import json
import subprocess
import sys
from pathlib import Path

from desktop.firmware.usb.upload import ReviewLink, show_review, upload
from hardware.release.verify import inspect_app
from third_party.python.espp_ota import OtaError, frame, protocol


class Board:
    def __init__(self, proc):
        self.proc = proc

    def command(self, name):
        self.proc.stdin.write(name + "\n")
        self.proc.stdin.flush()
        for line in self.proc.stdout:
            if line.startswith("USB "):
                return line[4:].strip()
        raise RuntimeError("ESP-EMU exited during " + name.split()[0])


class Cable:
    """Only raw transfers cross this interface. Split long replies like USB."""

    def __init__(self, board):
        self.board = board
        self.pending = b""
        self.connected = True
        self.final = False
        self.requests = []
        assert board.command("arm") == "ready"

    def write(self, data, timeout_ms):
        assert timeout_ms > 0
        if not self.connected:
            raise ConnectionError("Cable removed")
        self.requests.append(data[4])
        self.board.command("out " + data.hex())

    def read(self, max_len, timeout_ms):
        assert timeout_ms > 0
        if not self.connected:
            raise ConnectionError("Cable removed")
        if not self.pending:
            self.pending = bytes.fromhex(self.board.command("in"))
        n = min(max_len, 512)
        data, self.pending = self.pending[:n], self.pending[n:]
        if self.final and not self.pending:
            self.connected = False
        return data


def check_comparison(data, app, offer):
    """An incorrect or malformed review must never reach the prompt."""
    shown = []
    monitor = ReviewLink(None, data, app, shown.append)
    for changed in [
        {"product": "Other"},
        {"board": "Different board"},
        {"profile": "Different profile"},
        {"channel": "Other channel"},
        {"kind": "Update" if offer["kind"] != "Update" else "Downgrade"},
        {"sha256": "0" * 64},
        {"bytes": len(data) + 1},
        {"source": "USB drive"},
        {"verification": "passed"},
        {"proposed": {**offer["proposed"], "summary": "Other file"}},
        {"proposed": {**offer["proposed"], "built": "Unknown date"}},
        {"current": {**offer["current"], "build": "Invalid"}},
        {"current": None},
    ]:
        try:
            monitor.review(json.dumps({**offer, **changed}))
        except OtaError:
            assert not shown
        else:
            raise AssertionError("Incorrect USB comparison was displayed")
    monitor.review(json.dumps(offer))
    assert shown == [offer]
    try:
        monitor.review(json.dumps(offer))
    except OtaError:
        assert shown == [offer]
    else:
        raise AssertionError("Duplicate USB comparison was displayed")


def exchange(board, file, action, lose_reply=False):
    data = file.read_bytes()
    app = inspect_app(data, signed=True, trial="ota-simulator")
    cable = Cable(board)
    print(f"\n{file.name}  {action}", flush=True)

    def on_review(offer):
        check_comparison(data, app, offer)
        show_review(offer)
        assert cable.requests[-1] == protocol.MessageType.FINISH
        board.command(action)  # Test gesture, never part of the uploader.
        cable.final = True
        if lose_reply:
            cable.connected = False

    try:
        upload(cable, data, app, on_review)
    except OtaError as error:
        if lose_reply:
            assert "before retrying" in str(error), error
        elif action in ("cancel", "expire"):
            assert "Installation stopped" in str(error), error
        else:
            raise
        print(error, flush=True)
    else:
        assert action == "approve" and not lose_reply
    assert set(cable.requests) <= {1, 2, 3, 4}  # BEGIN, DATA, FINISH, optional ABORT.
    assert cable.requests.count(protocol.MessageType.BEGIN) == 1
    if action == "approve":
        assert board.command("boot") == app.build
    elif action == "expire":
        assert board.command("back") == "Review expired"


def check(board, folder):
    first, second = folder / "trial-1.0.0.bin", folder / "trial-1.1.0.bin"
    # No host action may mark a pending app valid.
    cable = Cable(board)
    cable.write(protocol.make_mark_valid(), 5000)
    (response,) = frame.StreamParser().feed(cable.read(512, 5000))
    assert protocol.parse_error(response).message == "Unsupported USB command"
    assert board.command("back") == "Unsupported USB command"

    cable = Cable(board)
    cable.write(protocol.make_begin(second.stat().st_size), 5000)
    assert protocol.parse_u32(frame.StreamParser().feed(cable.read(512, 5000))[0]) == 0
    with second.open("rb") as image:
        cable.write(protocol.make_data(image.read(4096)), 5000)
        assert protocol.parse_u32(frame.StreamParser().feed(cable.read(512, 5000))[0]) == 4096
        # Leave the next DATA frame one byte short, with flash already open.
        # The next connection must start with a clean parser and writer.
        cable.write(protocol.make_data(image.read(4096))[:-1], 5000)
    cable.connected = False
    assert board.command("back") == "USB link timed out"
    print("Host boot confirmation refused. Mid-frame disconnect released the writer.", flush=True)

    exchange(board, second, "approve")
    exchange(board, first, "cancel")
    exchange(board, first, "expire")
    exchange(board, first, "approve", lose_reply=True)
    print("USB uploader passed local approval, cancellation, timeout and lost reply.")


if __name__ == "__main__":
    emulator, image = sys.argv[1:]
    node = Path(__file__).with_name("usb_board.mjs")
    with subprocess.Popen(
        ["node", node, emulator, image],
        text=True,
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        encoding="utf-8",
    ) as proc:
        try:
            check(Board(proc), Path(image).parent)
        finally:
            proc.stdin.close()
