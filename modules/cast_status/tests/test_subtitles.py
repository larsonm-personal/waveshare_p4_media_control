"""Characterize the pinned Cast client's track support without a device or a live sender."""

from unittest import TestCase
from unittest.mock import patch

from pychromecast.controllers.media import CMD_SUPPORT_EDIT_TRACKS, MediaController


class SubtitleTests(TestCase):
    def setUp(self):
        self.controller = MediaController()
        self.send = self.enterContext(patch.object(self.controller, "send_message"))
        self.send.side_effect = lambda _msg, *, callback_function, **_kwargs: callback_function(True, {})
        self.tracks = [
            {"trackId": 1, "type": "AUDIO"},
            {"trackId": 2, "type": "TEXT", "subtype": "SUBTITLES"},
        ]
        self.status = self.controller.status
        self.status.update(
            {
                "status": [
                    {
                        "mediaSessionId": 17,
                        "media": {"tracks": self.tracks},
                        "activeTrackIds": [1, 2],
                        "supportedMediaCommands": CMD_SUPPORT_EDIT_TRACKS,
                    }
                ]
            }
        )

    def test_on_and_off_each_replace_the_whole_active_list(self):
        self.assertEqual(self.status.subtitle_tracks, self.tracks)
        self.assertEqual(self.status.current_subtitle_tracks, [1, 2])
        for _ in range(2):
            self.controller.enable_subtitle(2)
        for _ in range(2):
            self.controller.disable_subtitle()
        self.assertEqual(
            [call.args[0] for call in self.send.call_args_list],
            [
                {"type": "EDIT_TRACKS_INFO", "mediaSessionId": 17, "activeTrackIds": ids}
                for ids in ([2], [2], [], [])
            ],
        )
        # Submission gives no independent evidence that the player changed.
        self.assertEqual(self.status.current_subtitle_tracks, [1, 2])

    def test_a_new_session_can_inherit_the_previous_track_cache(self):
        self.status.update({"status": [{"mediaSessionId": 18, "media": {"contentId": "next"}}]})
        self.assertEqual(self.status.media_session_id, 18)
        self.assertEqual(self.status.subtitle_tracks, self.tracks)
        self.assertEqual(self.status.current_subtitle_tracks, [1, 2])
        self.assertEqual(self.status.supported_media_commands, CMD_SUPPORT_EDIT_TRACKS)
        self.status.update({"status": [{"media": {"tracks": []}, "activeTrackIds": []}]})
        self.assertFalse(self.status.subtitle_tracks)
        self.assertFalse(self.status.current_subtitle_tracks)
        self.send.assert_not_called()
