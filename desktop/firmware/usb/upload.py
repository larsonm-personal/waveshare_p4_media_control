"""Send one signed board app to an explicitly selected USB vendor interface."""

import argparse
import json
import re
from datetime import UTC, datetime
from hashlib import sha256
from pathlib import Path

try:
    from hardware.release.verify import STAMP, FatalError, inspect_app, validate_text, verify
    from third_party.python.espp_ota import OtaClient, OtaError, UsbVendorTransport, frame, protocol
except ImportError as exc:
    if __name__ == "__main__":
        raise SystemExit(f"{exc} Run the uploader in the IDF environment.") from exc
    raise


class ReviewLink:
    """Check each acknowledgement and the local review while espp drives the transfer."""

    def __init__(self, link, data, app, show):
        self.link, self.show = link, show
        self.size = len(data)
        self.expected = {
            "product": "Media puck",
            "source": "USB tool",
            "verification": "pending",
            "board": app.board,
            "profile": app.profile,
            "channel": app.channel,
            "bytes": self.size,
            "sha256": sha256(data).hexdigest(),
        }
        self.proposed = {
            "build": app.build,
            "version": app.version,
            "built": app.built,
            "summary": app.note,
            "sdk": app.sdk,
        }
        self.parser = frame.StreamParser()
        self.sent = 0
        self.finishing = False
        self.reviewed = False
        self.accepted = False
        self.aborting = False

    def write(self, data, timeout_ms):
        # espp writes one complete request at a time. Count its payload,
        # including the final short chunk, without assuming a packet size.
        (request,) = frame.StreamParser().feed(data)
        self.aborting = request.type == protocol.MessageType.ABORT
        if request.type == protocol.MessageType.BEGIN:
            self.parser.reset()
            self.sent = 0
        elif request.type == protocol.MessageType.DATA:
            self.sent += len(request.payload)
        elif request.type == protocol.MessageType.FINISH:
            self.finishing = True
        self.link.write(data, timeout_ms)

    def read(self, max_len, timeout_ms):
        data = self.link.read(max_len, timeout_ms)
        if self.aborting:
            # A best-effort ABORT reply says nothing about a lost FINISH.
            return data
        replies = self.parser.feed(data)
        if self.parser.dropped_bytes:
            raise OtaError("Damaged USB reply")
        for index, reply in enumerate(replies):
            if not reply.is_reply:
                continue
            if (reply.module, reply.type) == (1, 1):
                if not self.finishing:
                    raise OtaError("Unexpected USB comparison before FINISH")
                self.review(reply.payload)
            elif reply.module == protocol.MODULE and reply.type in (
                protocol.MessageType.OK,
                protocol.MessageType.ERROR,
            ):
                # espp queues surplus frames for the next request. No reply
                # to that request can legitimately have arrived yet.
                if index + 1 != len(replies) or self.parser.buffered():
                    raise OtaError("Extra data after USB acknowledgement")
                if reply.type == protocol.MessageType.ERROR:
                    self.finishing = False
                elif protocol.parse_u32(reply) != self.sent:
                    raise OtaError("Unexpected USB byte count")
                elif self.finishing:
                    if not self.reviewed or self.sent != self.size:
                        raise OtaError("Unexpected FINISH acknowledgement")
                    self.accepted = True
        return data

    def review(self, payload):
        try:
            offer = json.loads(payload)
            # Only the installed build comes from the device. Check each
            # field shown for the proposed build against the selected file.
            current = offer["current"]
            validate_text(current["version"], current["summary"])
            datetime.strptime(current["built"], STAMP).replace(tzinfo=UTC)
            if not re.fullmatch(r"[0-9a-f]{12}", current["build"]):
                raise ValueError("Invalid current build")
            old = tuple(map(int, current["version"].split(".")))
            new = tuple(map(int, self.proposed["version"].split(".")))
            kind = "Update" if new > old else "Downgrade" if new < old else "Rebuild"
            if (
                self.reviewed
                or offer["kind"] != kind
                or any(offer[key] != value for key, value in self.expected.items())
                or any(offer["proposed"][key] != value for key, value in self.proposed.items())
            ):
                raise OtaError("Comparison differs from the selected file. Cancel on the puck.")
            self.show(offer)
        except (KeyError, TypeError, ValueError) as exc:
            raise OtaError("Invalid USB comparison") from exc
        self.reviewed = True


def show_review(offer):
    print(f"\n{offer['kind']}  {offer['product']}  {offer['board']}  {offer['channel']}")
    for name in ("current", "proposed"):
        app = offer[name]
        print(f"{name.title():9} {app['version']}  {app['build']}  {app['built']}")
    print(offer["proposed"]["summary"])
    print(f"{offer['bytes']:,} bytes  SHA-256 {offer['sha256']}")
    print("Device signature check pending. Approve or cancel on the puck.", flush=True)


def upload(link, data, app, show=show_review, progress=None):
    monitor = ReviewLink(link, data, app, show)
    # The puck serves module 0 directly. Leave time for its two-minute
    # approval window plus signature checking. Never send MARK_VALID.
    client = OtaClient(
        monitor, module=protocol.MODULE, progress=progress, data_timeout_ms=15000, finish_timeout_ms=150000
    )
    try:
        client.flash(data)
        if not monitor.accepted:
            raise OtaError("Missing FINISH acknowledgement")
    except (OSError, RuntimeError) as exc:
        if monitor.finishing:
            raise OtaError(f"{exc}. Check the dial for build {app.build} before retrying.") from exc
        raise


def number(value):
    return int(value, 0)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("app", type=Path)
    parser.add_argument("--vid", type=number, required=True)
    parser.add_argument("--pid", type=number, required=True)
    parser.add_argument("--serial", required=True, help="USB serial number of this puck")
    parser.add_argument("--interface", type=number, help="Vendor interface number")
    parser.add_argument("--public-key", type=Path, help="Check the signature locally before sending")
    args = parser.parse_args()
    try:
        data = args.app.read_bytes()
        app = verify(data, args.public_key) if args.public_key else inspect_app(data, signed=True)
        print(f"Sending {app.board}  {app.version}  {app.build} to {args.serial}")
        with UsbVendorTransport(args.vid, args.pid, args.serial, args.interface) as link:
            upload(
                link,
                data,
                app,
                progress=lambda n, total: print(f"\rTransferred {n * 100 // total:3}% ", end="", flush=True),
            )
        print(f"Install accepted. Check for build {app.build} on the dial after restart.")
    except (OSError, RuntimeError, ValueError, FatalError) as error:
        parser.exit(1, f"\n{error}\n")


if __name__ == "__main__":
    main()
