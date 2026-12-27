"""Exercise the installed panacotta client with in-memory HTTP responses."""

import unittest
from io import BytesIO
from unittest.mock import patch

from disc_status import Reading, readings, snapshot
from panacotta import PanasonicBD


def reply(fields):
    return BytesIO(b'00,"",1\r\n' + fields.encode() + b"\r\n")


class PlayerTest(unittest.TestCase):
    def setUp(self):
        self.player = PanasonicBD("disc.invalid")
        self.open = self.enterContext(patch("urllib.request.urlopen"))

    def tearDown(self):
        for call in self.open.call_args_list:
            request = call.args[0]
            self.assertEqual(request.host, "disc.invalid")
            self.assertIn(request.data.split(b".")[0], (b"cCMD_PST", b"cCMD_GET_STATUS"))
            self.assertNotIn(b"cCMD_RC_", request.data)
            self.assertGreater(call.kwargs["timeout"], 0)

    def test_play_pause_and_menu(self):
        self.open.side_effect = [
            reply("1,94,0,0"),
            reply("0,0,0,94,3600"),
            reply("2,96,0,0"),
            reply("0,0,0,96,3600"),
            reply("0,-2,0,0"),
            reply("2,0,0,0,3600"),
            reply("0,0,0,0"),
            reply("0,0,0,0,0"),
        ]
        self.assertEqual(snapshot(self.player), Reading("PLAYING", 94000, 3600000))
        self.assertEqual(snapshot(self.player), Reading("PAUSED", 96000, 3600000))
        self.assertEqual(snapshot(self.player), Reading("STOPPED"))
        self.assertEqual(snapshot(self.player), Reading("STANDBY"))

    def test_limited_player_keeps_elapsed_only(self):
        self.open.side_effect = [reply("1,82,0,0"), BytesIO(b"FE\r\n"), reply("2,85,0,0"), reply("0,-2,0,0")]
        self.assertEqual(snapshot(self.player), Reading("PLAYING", 82000))
        self.assertEqual(snapshot(self.player), Reading("PAUSED", 85000))
        self.assertEqual(snapshot(self.player), Reading("STOPPED"))
        self.assertEqual(self.open.call_count, 4)

    def test_missing_and_inconsistent_times(self):
        self.open.side_effect = [
            reply("2,-2,0,0"),
            reply("0,0,0,0,0"),
            reply("1,120,0,0"),
            reply("0,0,0,120,10"),
            reply("9,45,0,0"),
            reply("0,0,0,45,60"),
        ]
        self.assertEqual(snapshot(self.player), Reading("PAUSED"))
        self.assertEqual(snapshot(self.player), Reading("PLAYING", 120000))
        self.assertEqual(snapshot(self.player), Reading("UNKNOWN"))

    def test_loss_does_not_mean_standby_and_recovery_resets_budget(self):
        self.open.side_effect = [
            TimeoutError(),
            BytesIO(b"FE\r\n"),
            reply("1,0,0,0"),
            reply("0,0,0,0,300"),
            reply("1,1,0,0"),
            OSError(),
            BytesIO(b"00"),
            reply("2,bad,0,0"),
            reply("0,0,0,0,0"),
        ]
        missing = Reading("UNAVAILABLE")
        self.assertEqual(
            list(readings("disc.invalid")),
            [missing, missing, Reading("PLAYING", 0, 300000), missing, missing, missing],
        )
