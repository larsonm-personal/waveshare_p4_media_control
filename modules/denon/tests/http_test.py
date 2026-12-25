"""Exercise the compiled WinHTTP reader against a loopback AVR."""
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import subprocess
import sys
from threading import Thread
from xml.etree import ElementTree as ET


class AVR(BaseHTTPRequestHandler):
    def do_GET(self):
        self.server.requests.append(self.path)
        if self.path.startswith("/goform/formiPhoneAppDirect.xml?"):
            changes = {"SIMPLAY": ("source", "MPLAY"),
                       "PSDRC%20MID": ("dyncomp", "2"),
                       "PSDYNVOL%20HEV": ("dynamicvol", "3")}
            change = changes.get(self.path.split("?")[1])
            if not change:
                return self.send_error(400)
            setattr(self.server, *change)
            return self.reply("<ok/>")
        if self.path != "/goform/Deviceinfo.xml":
            return self.send_error(404)
        self.reply("<Device_Info><ModelName>AVR-X3900H</ModelName></Device_Info>")

    def do_POST(self):
        self.server.requests.append(self.path)
        tx = ET.fromstring(self.rfile.read(int(self.headers["Content-Length"])))
        case = self.server.case
        if self.path == "/goform/AppCommand0300.xml":
            if [c.findtext("name") for c in tx] != [
                    "GetAudioInfo", "GetVideoInfo", "GetSurroundParameter", "GetAudyssey"]:
                return self.send_error(400)
            # Simulate a remote changing the input while the earlier signal is in flight.
            if case == "switch_input":
                self.server.source = "MPLAY"
            if case == "no_diagnostics":
                return self.send_error(404)
            return self.reply('<rx><cmd><name>GetAudioInfo</name><list>'
                              '<param name="signal">PCM</param></list></cmd>'
                              '<cmd><name>GetSurroundParameter</name><list>'
                              f'<param name="dyncomp" control="1">{self.server.dyncomp}</param></list></cmd>'
                              '<cmd><name>GetAudyssey</name><list>'
                              f'<param name="dynamicvol">{self.server.dynamicvol}</param></list></cmd></rx>')
        if self.path != "/goform/AppCommand.xml" or [c.text for c in tx] != [
            "GetAllZonePowerStatus", "GetAllZoneSource", "GetAllZoneVolume",
            "GetAllZoneMuteStatus", "GetSurroundModeStatus"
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
        self.reply(f"<rx><cmd><zone1>{power}</zone1></cmd><cmd><zone1><source>{self.server.source}</source>"
                   "</zone1></cmd><cmd><zone1><volume>-32.5</volume></zone1></cmd>"
                   "<cmd><zone1>off</zone1></cmd><cmd><surround>Stereo</surround></cmd></rx>")

    def reply(self, text):
        data = text.encode()
        self.send_response(200)
        self.send_header("Content-Type", "text/xml")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


with ThreadingHTTPServer(("127.0.0.1", 0), AVR) as server:
    server.dyncomp, server.dynamicvol = "0", "0"
    Thread(target=server.serve_forever, daemon=True).start()
    try:
        zone = "/goform/AppCommand.xml"
        diagnostics = "/goform/AppCommand0300.xml"
        for case in ("on", "off", "zone_only", "switch_input", "wrong_model", "malformed",
                     "oversize", "redirect", "no_diagnostics"):
            server.source = "BD"
            server.case, server.requests = case, []
            model = "AVR-X3900H" if case != "wrong_model" else "OTHER"
            flags = ["--zone"] if case == "zone_only" else []
            run = subprocess.run([sys.argv[1], *flags, "127.0.0.1", model, str(server.server_port)],
                                 timeout=10, capture_output=True, text=True)
            expected = ["/goform/Deviceinfo.xml"]
            if case != "wrong_model":
                expected.append(zone)
            if case in ("on", "no_diagnostics", "switch_input"):
                expected.extend([diagnostics, zone])
            if expected != server.requests:
                raise AssertionError((case, server.requests))
            success = case in ("on", "off", "zone_only", "switch_input", "no_diagnostics")
            if (run.returncode == 0) != success:
                raise AssertionError((case, run.stderr))
            if success and ("-32.5 dB" not in run.stdout or ("standby" in run.stdout) != (case == "off")):
                raise AssertionError((case, run.stdout))
            if ("Signal PCM" in run.stdout) != (case == "on"):
                raise AssertionError((case, run.stdout))
            if case == "switch_input" and ("Input MPLAY" not in run.stdout or "Compression" in run.stdout):
                raise AssertionError(run.stdout)
        server.source = "BD"
        for case, key, value, expected in [
            ("on", "input", "Media Player", "SIMPLAY"),
            ("on", "input", "MPLAY", None),
            ("on", "mode", "stereo", None),
            ("on", "compression", "medium", "PSDRC%20MID"),
            ("on", "dynamic-volume", "heavy", "PSDYNVOL%20HEV"),
            ("off", "input", "BD", None),
            ("no_diagnostics", "compression", "low", None)
        ]:
            server.case, server.requests = case, []
            run = subprocess.run([sys.argv[2], "127.0.0.1", key, value, str(server.server_port)],
                                 timeout=10, capture_output=True, text=True)
            writes = [p.split("?")[1] for p in server.requests if "?" in p]
            if writes != ([expected] if expected else []) or (run.returncode == 0) != (case == "on"):
                raise AssertionError((key, value, writes, run.stderr))
            if key in ("input", "mode") and diagnostics in server.requests:
                raise AssertionError((key, server.requests))
            if expected and "Confirmed" not in run.stdout:
                raise AssertionError(run.stdout)
    finally:
        server.shutdown()
