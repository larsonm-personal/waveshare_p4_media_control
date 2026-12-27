"""Loopback receiver for the Windows Denon client and live room tests."""

from aiohttp import web

# Synthetic diagnostics. Output speakers and HDMI output are deliberately different.
STEREO_HDMI = (
    '<cmd><name>GetInputSignal</name><list><param name="inputsigb2" control="2">FL</param>'
    '<param name="inputsigc2" control="1">C</param>'
    '<param name="inputsigd2" control="2">FR</param></list></cmd>'
    '<cmd><name>GetActiveSpeaker</name><list><param name="activespc2" control="2">C</param></list></cmd>'
    '<cmd><name>GetVideoInfo</name><list><param name="hdmisigin">2160p HDR10</param>'
    '<param name="hdmisigout">1080p SDR</param></list></cmd>'
)


class DenonPeer:
    """Expose only main-zone reads, diagnostics and discrete commands."""

    def __init__(self):
        self.model = "AVR-X3900H"
        self.db = -42.5
        self.muted = True
        self.online = True
        self.power = "ON"
        self.identifications = 0
        self.source = "MPLAY"
        self.mode = "Dolby Atmos"
        self.codec = "Dolby TrueHD"
        self.compression = "0"
        self.loudness = "1"
        self.dynamic_volume = "3"
        self.diagnostics = True
        self.formats = ""
        self.lost_reply = False
        self.stuck = False
        self.writes = []
        self.reads = 0

    async def serve(self, test):
        server = web.Application()
        server.router.add_route("*", "/{path:.*}", self.handle)
        runner = web.AppRunner(server, access_log=None)
        await runner.setup()
        test.addAsyncCleanup(runner.cleanup)
        await web.TCPSite(runner, "127.0.0.1", 0).start()
        return f"127.0.0.1:{runner.addresses[0][1]}"

    async def handle(self, request):
        if not self.online:
            raise web.HTTPServiceUnavailable
        if request.path == "/goform/Deviceinfo.xml":
            self.identifications += 1
            return web.Response(text=f"<Device_Info><ModelName>{self.model}</ModelName></Device_Info>")
        if request.path == "/goform/AppCommand.xml":
            return web.Response(
                text=f"<rx><cmd><zone1>{self.power}</zone1></cmd>"
                f"<cmd><zone1><source>{self.source}</source></zone1></cmd>"
                f"<cmd><zone1><volume>{self.db}</volume></zone1></cmd>"
                f"<cmd><zone1>{'on' if self.muted else 'off'}</zone1></cmd>"
                f"<cmd><surround>{self.mode}</surround></cmd></rx>"
            )
        if request.path == "/goform/AppCommand0300.xml":
            self.reads += 1
            if not self.diagnostics:
                raise web.HTTPNotFound
            return web.Response(
                text="<rx><cmd><name>GetAudioInfo</name><list>"
                f'<param name="signal">{self.codec}</param></list></cmd>'
                f"{self.formats}<cmd><name>GetSurroundParameter</name><list>"
                f'<param name="dyncomp" control="1">{self.compression}</param>'
                f'<param name="loudness">{self.loudness}</param></list></cmd>'
                "<cmd><name>GetAudyssey</name><list>"
                f'<param name="dynamicvol">{self.dynamic_volume}</param>'
                '<param name="dynamiceq">1</param></list></cmd></rx>'
            )
        self.writes.append((request.raw_path, self.reads))
        # The receiver gives no observable menu position for these single presses.
        if not self.stuck and not request.raw_path.startswith(MENU):
            if request.raw_path in (STANDBY, WAKE):
                self.power = "ON" if request.raw_path == WAKE else "STANDBY"
            elif request.raw_path == MODE:
                self.mode = "Auto"
            elif request.raw_path in (DYNAMIC_OFF, DYNAMIC_LIGHT):
                self.dynamic_volume = "0" if request.raw_path == DYNAMIC_OFF else "1"
            elif request.raw_path == CABLE:
                self.source = "SAT/CBL"
            elif request.raw_path.startswith(VOLUME):
                self.db = float(request.raw_path.removeprefix(VOLUME))
            elif request.raw_path == DISC:
                self.source, self.codec = "BD", "DTS-HD MA"
            else:
                self.compression = {LOW: "1", MEDIUM: "2", OFF: "0", AUTO: "4", HIGH: "3"}[request.raw_path]
        if self.lost_reply:
            # The receiver acted but did not return a successful acknowledgement.
            raise web.HTTPServiceUnavailable
        return web.Response(text="<ok/>")


MENU = "/goform/formiPhoneAppDirect.xml?MN"
VOLUME = "/goform/formiPhoneAppVolume.xml?1+"
CABLE = "/goform/formiPhoneAppDirect.xml?SISAT/CBL"
LOW = "/goform/formiPhoneAppDirect.xml?PSDRC%20LOW"
DYNAMIC_LIGHT = "/goform/formiPhoneAppDirect.xml?PSDYNVOL%20LIT"
MODE = "/goform/formiPhoneAppDirect.xml?MSAUTO"
DYNAMIC_OFF = "/goform/formiPhoneAppDirect.xml?PSDYNVOL%20OFF"
DISC = "/goform/formiPhoneAppDirect.xml?SIBD"
STANDBY = "/goform/formiPhoneAppPower.xml?1+PowerStandby"
WAKE = "/goform/formiPhoneAppPower.xml?1+PowerOn"
HIGH = "/goform/formiPhoneAppDirect.xml?PSDRC%20HI"
MEDIUM = "/goform/formiPhoneAppDirect.xml?PSDRC%20MID"
OFF = "/goform/formiPhoneAppDirect.xml?PSDRC%20OFF"
AUTO = "/goform/formiPhoneAppDirect.xml?PSDRC%20AUTO"
