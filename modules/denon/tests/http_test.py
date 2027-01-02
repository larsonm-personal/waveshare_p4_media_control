"""Exercise the compiled Denon tools against a loopback AVR."""

import subprocess
import sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from threading import Thread
from xml.etree import ElementTree as ET

MODEL = "/goform/Deviceinfo.xml"
ZONE = "/goform/AppCommand.xml"
DETAILS = "/goform/AppCommand0300.xml"


class AVR(BaseHTTPRequestHandler):
    def do_GET(self):
        self.server.requests.append(self.path)
        if self.path.startswith("/goform/formiPhoneAppDirect.xml?"):
            changes = {
                "SIMPLAY": ("source", "MPLAY"),
                "MSDIRECT": ("mode", "Direct"),
                "PSDRC%20MID": ("dyncomp", "2"),
                "PSDYNVOL%20HEV": ("dynamicvol", "3"),
                "PSLOM%20OFF": ("loudness", "0"),
                "PSDYNEQ%20ON": ("dynamiceq", "1"),
            }
            change = changes.get(self.path.split("?")[1])
            if not change:
                return self.send_error(400)
            if self.server.case != "lost_unchanged":
                setattr(self.server, *change)
            if self.server.case in ("lost_applied", "lost_unchanged"):
                self.close_connection = True
                return None
            if self.server.case == "switch_after":
                self.server.source = "MPLAY"  # The replacement source also reports the requested value.
            if self.server.case == "codec_after":
                self.server.codec = "DTS-HD MA"
            if self.server.case == "mode_after":
                self.server.mode = "Direct"
            return self.reply("<ok/>")
        if self.path != MODEL:
            return self.send_error(404)
        if self.server.case == "interfaces":
            model, field = self.server.samples.pop(0)
            return self.reply(
                f"<Device_Info><ModelName>{model}</ModelName><MacAddress>{field}</MacAddress></Device_Info>"
            )
        # The first diagnostic sample has finished. A remote changes just
        # one field before the sender gets a chance to recheck the receiver.
        if self.server.requests.count(ZONE) == 2:
            change = {
                "switch_before": ("source", "MPLAY"),
                "codec_before": ("codec", "DTS-HD MA"),
                "compression_before": ("dyncomp", "1"),
                "loudness_before": ("loudness", "0"),
                "eq_before": ("dynamiceq", "1"),
                "volume_before": ("dynamicvol", "1"),
                "matched_before": ("dyncomp", "2"),
            }.get(self.server.case)
            if change:
                setattr(self.server, *change)
        self.reply("<Device_Info><ModelName>AVR-X3900H</ModelName></Device_Info>")
        return None

    def do_POST(self):
        self.server.requests.append(self.path)
        tx = ET.fromstring(self.rfile.read(int(self.headers["Content-Length"])))
        case = self.server.case
        if self.path == "/goform/AppCommand0300.xml":
            if [c.findtext("name") for c in tx] != [
                "GetAudioInfo",
                "GetVideoInfo",
                "GetSurroundParameter",
                "GetAudyssey",
                "GetInputSignal",
            ] or tx[-1].find("list/param").get("name") != "inputsigall":
                return self.send_error(400)
            # Simulate a remote changing the input while the earlier signal is in flight.
            if case == "switch_input":
                self.server.source = "MPLAY"
            if case == "no_diagnostics":
                return self.send_error(404)
            return self.reply(
                "<rx><cmd><name>GetAudioInfo</name><list>"
                f'<param name="signal">{self.server.codec}</param></list></cmd>'
                '<cmd><name>GetInputSignal</name><list><param name="inputsigb2" control="2">FL</param>'
                '<param name="inputsigd2" control="2">FR</param></list></cmd>'
                '<cmd><name>GetVideoInfo</name><list><param name="hdmisigin">2160p HDR10</param></list></cmd>'
                "<cmd><name>GetSurroundParameter</name><list>"
                f'<param name="dyncomp" control="1">{self.server.dyncomp}</param>'
                f'<param name="loudness">{self.server.loudness}</param></list></cmd>'
                "<cmd><name>GetAudyssey</name><list>"
                f'<param name="dynamicvol">{self.server.dynamicvol}</param>'
                f'<param name="dynamiceq">{self.server.dynamiceq}</param></list></cmd></rx>'
            )
        if self.path != "/goform/AppCommand.xml" or [c.text for c in tx] != [
            "GetAllZonePowerStatus",
            "GetAllZoneSource",
            "GetAllZoneVolume",
            "GetAllZoneMuteStatus",
            "GetSurroundModeStatus",
        ]:
            return self.send_error(400)
        if case == "redirect":
            self.send_response(302)
            self.send_header("Location", "/must-not-follow")
            return self.end_headers()
        if case == "malformed":
            return self.reply("<rx>")
        if case == "oversize":
            return self.reply("x" * 262145)
        power = "OFF" if case == "off" else "ON"
        guarded = self.server.requests.count(ZONE) > 1
        level = "-31.5" if case == "level_before" and guarded else "-32.5"
        mute = "on" if case == "mute_before" and guarded else "off"
        self.reply(
            f"<rx><cmd><zone1>{power}</zone1></cmd><cmd><zone1><source>{self.server.source}</source>"
            f"</zone1></cmd><cmd><zone1><volume>{level}</volume></zone1></cmd>"
            f"<cmd><zone1>{mute}</zone1></cmd><cmd><surround>{self.server.mode}</surround></cmd></rx>"
        )
        return None

    def reply(self, text):
        data = text.encode()
        self.send_response(200)
        self.send_header("Content-Type", "text/xml")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


with ThreadingHTTPServer(("127.0.0.1", 0), AVR) as server:
    server.dyncomp, server.dynamicvol = "0", "0"
    server.mode, server.codec = "Stereo", "PCM"
    server.loudness, server.dynamiceq = "1", "0"
    Thread(target=server.serve_forever, daemon=True).start()
    try:
        model = "AVR-X3900H"
        first, second = "02AABBCCDD01", "02AABBCCDD02"
        server.case, server.requests = "interfaces", []
        server.samples = [
            (model, first),
            (model, first.lower()),
            (model, second),
            ("OTHER", first),
            (model, ""),
            (model, first),
        ]
        reader = [sys.argv[1], "--compare-interface", "127.0.0.1", model, str(server.server_port)]
        run = subprocess.run(
            reader,
            input="=\n127.0.0.1\n=\n=\n=\n\n=\n",
            timeout=10,
            capture_output=True,
            text=True,
            check=True,
        )
        if server.requests != [MODEL] * 6 or server.samples:
            raise AssertionError(server.requests)
        results = [line.split()[0].rstrip(".") for line in run.stdout.splitlines()[2:]]
        if results != ["Same", "Different", "Inconclusive", "Inconclusive", "Same"]:
            raise AssertionError(results)
        if any(
            secret in (run.stdout + run.stderr).upper()
            for secret in (first, second, "127.0.0.1", "<DEVICE_INFO>")
        ):
            raise AssertionError("private interface data in output")
        server.samples = [(model, "")]
        server.requests = []
        run = subprocess.run(reader, input="=\n", check=False, timeout=10, capture_output=True, text=True)
        if run.returncode != 1 or server.requests != [MODEL]:
            raise AssertionError("missing field allowed a comparison")

        for case in (
            "on",
            "off",
            "zone_only",
            "switch_input",
            "wrong_model",
            "malformed",
            "oversize",
            "redirect",
            "no_diagnostics",
        ):
            server.source = "BD"
            server.case, server.requests = case, []
            model = "AVR-X3900H" if case != "wrong_model" else "OTHER"
            flags = ["--zone"] if case == "zone_only" else []
            run = subprocess.run(
                [sys.argv[1], *flags, "127.0.0.1", model, str(server.server_port)],
                check=False,
                timeout=10,
                capture_output=True,
                text=True,
            )
            expected = [MODEL]
            if case != "wrong_model":
                expected.append(ZONE)
            if case in ("on", "no_diagnostics", "switch_input"):
                expected.extend([MODEL, DETAILS, MODEL, ZONE])
            if expected != server.requests:
                raise AssertionError((case, server.requests))
            success = case in ("on", "off", "zone_only", "switch_input", "no_diagnostics")
            if (run.returncode == 0) != success:
                raise AssertionError((case, run.stderr))
            if success and ("-32.5 dB" not in run.stdout or ("standby" in run.stdout) != (case == "off")):
                raise AssertionError((case, run.stdout))
            for fact in ("Signal PCM", "Input channels FL FR", "Range in HDR10"):
                if (fact in run.stdout) != (case == "on"):
                    raise AssertionError((case, run.stdout))
            if case == "switch_input" and ("Input MPLAY" not in run.stdout or "Compression" in run.stdout):
                raise AssertionError(run.stdout)
        for case, key, value, expected in [
            ("on", "input", "Media Player", "SIMPLAY"),
            ("on", "input", "BD", None),
            ("on", "mode", "stereo", None),
            ("on", "mode", "direct", "MSDIRECT"),
            ("pcm", "compression", "medium", None),
            ("lm_off", "compression", "medium", None),
            ("dts", "compression", "auto", None),
            ("on", "compression", "medium", "PSDRC%20MID"),
            ("on", "loudness", "off", "PSLOM%20OFF"),
            ("on", "dynamic-eq", "on", "PSDYNEQ%20ON"),
            ("on", "dynamic-volume", "heavy", "PSDYNVOL%20HEV"),
            ("off", "input", "BD", None),
            ("no_diagnostics", "compression", "low", None),
            ("switch_before", "compression", "medium", None),
            ("compression_before", "compression", "medium", None),
            ("matched_before", "compression", "medium", None),
            ("codec_before", "compression", "medium", None),
            ("eq_before", "dynamic-volume", "heavy", None),
            ("volume_before", "dynamic-eq", "on", None),
            ("loudness_before", "loudness", "off", None),
            ("level_before", "input", "Media Player", None),
            ("mute_before", "mode", "direct", None),
            ("lost_applied", "compression", "medium", "PSDRC%20MID"),
            ("lost_unchanged", "compression", "medium", "PSDRC%20MID"),
            ("codec_after", "dynamic-eq", "on", "PSDYNEQ%20ON"),
            ("switch_after", "compression", "medium", "PSDRC%20MID"),
            ("mode_after", "compression", "medium", "PSDRC%20MID"),
            ("codec_after", "compression", "medium", "PSDRC%20MID"),
            ("switch_after", "mode", "direct", "MSDIRECT"),
        ]:
            server.case, server.requests = case, []
            server.source = "BD"
            server.mode, server.dyncomp = "Stereo", "0"
            server.dynamicvol, server.dynamiceq = "0", "0"
            server.codec = {"pcm": "PCM", "dts": "DTS:X"}.get(case, "Dolby TrueHD")
            server.loudness = "0" if case == "lm_off" else "1"
            run = subprocess.run(
                [sys.argv[2], "127.0.0.1", key, value, str(server.server_port)],
                check=False,
                timeout=10,
                capture_output=True,
                text=True,
            )
            writes = [p.split("?")[1] for p in server.requests if "?" in p]
            success = case in ("on", "lost_applied")
            if writes != ([expected] if expected else []) or (run.returncode == 0) != success:
                raise AssertionError((case, key, value, writes, run.stdout, run.stderr))
            if case.endswith("_before") and "No command sent" not in run.stderr:
                raise AssertionError((case, run.stderr))
            if case.startswith("lost_"):
                if "acknowledge" not in run.stderr or server.requests[-1] != ZONE:
                    raise AssertionError((case, run.stderr, server.requests))
                if server.requests.count(DETAILS) != (3 if success else 6):
                    raise AssertionError((case, server.requests))
            # WinHTTP gives us no connection identity. Every operation, including
            # a write or its readback, must have its own model check.
            if (
                server.requests[::2] != [MODEL] * (len(server.requests) // 2)
                or MODEL in server.requests[1::2]
            ):
                raise AssertionError((key, server.requests))
            if key in ("input", "mode") and DETAILS in server.requests:
                raise AssertionError((key, server.requests))
            if expected and ("Confirmed" in run.stdout) != success:
                raise AssertionError((case, run.stdout))
    finally:
        server.shutdown()
