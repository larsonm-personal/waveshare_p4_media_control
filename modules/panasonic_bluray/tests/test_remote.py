"""Check the pinned client's key path separately from playback status, with no socket."""

import unittest
from io import BytesIO
from unittest.mock import patch

from disc_status import Reading, snapshot
from panacotta import KEYS, PanasonicBD, PlayerVariant


class PlayerKeyTests(unittest.TestCase):
    def setUp(self):
        self.open = self.enterContext(patch("urllib.request.urlopen"))

    def test_explicit_ub_can_read_elapsed_but_cannot_send_keys(self):
        player = PanasonicBD("disc.invalid", PlayerVariant.UB)
        self.open.return_value = BytesIO(b'00,"",1\r\n1,50,0,0\r\n')
        self.assertEqual(snapshot(player), Reading("PLAYING", 50000))
        self.assertEqual(self.open.call_count, 1)
        self.open.reset_mock()
        navigation = ("UP", "DOWN", "LEFT", "RIGHT", "SELECT", "RETURN", "MLTNAVI")
        playback = ("TITLE", "MENU", "PUPMENU", "SKIPFWD", "SKIPREV", "PLAYBACK", "PAUSE", "POWER")
        for key in navigation + playback:
            self.assertIn(key, KEYS)
            self.assertEqual(player.send_key(key)[0], "error")
        self.open.assert_not_called()

    def test_limited_status_does_not_establish_control_or_subtitle_support(self):
        player = PanasonicBD("disc.invalid")
        self.open.side_effect = [BytesIO(b'00,"",1\r\n2,13,0,0\r\n'), BytesIO(b"FE\r\n")]
        self.assertEqual(snapshot(player), Reading("PAUSED", 13000))
        self.assertEqual(player.send_key("SKIPREV")[0], "error")
        self.assertEqual(self.open.call_count, 2)
        self.assertTrue({"CC", "SUBTITLE", "SUBTITLE_ON", "SUBTITLE_OFF"}.isdisjoint(KEYS))

    def test_ambiguous_skip_reply_is_one_request_and_no_standby_evidence(self):
        player = PanasonicBD("disc.invalid", PlayerVariant.BD)
        self.open.side_effect = TimeoutError()
        self.assertEqual(player.send_key("SKIPFWD")[0], "off")
        self.open.assert_called_once()
        self.assertIn(b"cCMD_RC_SKIPFWD.", self.open.call_args.args[0].data)
        self.assertEqual(snapshot(player), Reading("UNAVAILABLE"))
        self.assertEqual(self.open.call_count, 2)
        self.assertIn(b"cCMD_PST.", self.open.call_args.args[0].data)
