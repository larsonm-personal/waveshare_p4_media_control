"""Exercise the installed client's response handler with synthetic replies."""

from dataclasses import asdict
from functools import partial
from unittest import TestCase
from unittest.mock import Mock, patch
from uuid import UUID

from cast_status import read, snapshot
from pychromecast.controllers.media import MediaController
from pychromecast.dial import DeviceStatus
from pychromecast.error import RequestFailed, UnsupportedNamespace
from pychromecast.socket_client import SocketClient


class CastTest(TestCase):
    def setUp(self):
        self.cast = Mock()
        self.cast.cast_info.manufacturer = "Example"
        self.cast.cast_info.model_name = "Player"
        self.request = self.cast.socket_client.receiver_controller.update_status

    def reply(self, **status):
        self.request.side_effect = lambda callback_function: callback_function(
            True, {"type": "RECEIVER_STATUS", "status": status}
        )
        return snapshot(self.cast)

    def test_hdmi_changes_independently_of_a_cast_session(self):
        asleep = self.reply(
            isStandBy=True,
            isActiveInput=False,
            volume={"level": 7 / 15, "stepInterval": 1 / 15, "muted": False},
        )
        self.assertTrue(asleep.hdmi_standby)
        self.assertFalse(asleep.active_input)
        self.assertEqual(round(asleep.volume_level / asleep.volume_step), 7)
        awake = self.reply(isStandBy=False, isActiveInput=True, applications=[])
        self.assertFalse(awake.hdmi_standby)
        self.assertTrue(awake.active_input)
        self.assertIsNone(awake.cast_app_id)
        self.assertIsNone(awake.volume_level)

    def test_absent_fields_stay_unknown(self):
        state = self.reply(applications=[{"appId": "example", "sessionId": "private"}])
        self.assertEqual(state.cast_app_id, "example")
        self.assertIsNone(state.hdmi_standby)
        self.assertIsNone(state.active_input)
        self.assertIsNone(state.muted)
        self.assertNotIn("private", str(asdict(state)))

    def session(self, *, stream="BUFFERED"):
        app = {"appId": "Example", "sessionId": "private", "transportId": "channel"}
        self.request.side_effect = lambda callback_function: callback_function(
            True, {"status": {"applications": [app], "isActiveInput": False}}
        )
        client = self.cast.socket_client
        client.media_controller = MediaController()
        client.session_id = "private"
        client.destination_id = "channel"
        client.app_namespaces = [client.media_controller.namespace]
        # Use the installed channel routing and response handler. Stop at the wire.
        client.send_app_message.side_effect = partial(SocketClient.send_app_message, client)
        item = {
            "playerState": "PLAYING",
            "currentTime": 37.25,
            "playbackRate": 1.5,
            "media": {
                "streamType": stream,
                "duration": 150,
                "contentType": 'video/mp4; codecs="avc1, mp4a"',
                "contentId": "private-url",
                "metadata": {"title": "A title"},
            },
        }
        client.send_message.side_effect = lambda *_args, callback_function, **_kwargs: callback_function(
            True, {"type": "MEDIA_STATUS", "status": [item]}
        )
        return client, item

    def test_reads_only_the_current_channel_and_omits_identifiers(self):
        client, _ = self.session()
        self.assertIsNone(snapshot(self.cast).playback)
        client.send_message.assert_not_called()
        sample = snapshot(self.cast, media=True)
        self.assertEqual(
            client.send_message.call_args.args,
            ("channel", client.media_controller.namespace, {"type": "GET_STATUS"}),
        )
        self.assertEqual(sample.playback.position_ms, 37250)
        self.assertEqual(sample.playback.duration_ms, 150000)
        self.assertEqual(sample.playback.rate, 1.5)
        self.assertEqual(sample.playback.content_type, "video/mp4")
        self.assertEqual(sample.playback.codecs, "avc1, mp4a")
        self.assertFalse(sample.active_input)
        self.assertNotIn("private", str(asdict(sample)))
        self.assertNotIn("A title", str(asdict(sample)))
        self.assertEqual(snapshot(self.cast, media=True, include_title=True).playback.title, "A title")
        client.receiver_controller.launch_app.assert_not_called()

    def test_live_missing_fields_and_idle_do_not_reuse_previous_data(self):
        _, item = self.session(stream="LIVE")
        self.assertIsNone(snapshot(self.cast, media=True).playback.duration_ms)
        item.update(playerState="PAUSED", currentTime=None, media={"contentType": "video/mp4"})
        paused = snapshot(self.cast, media=True).playback
        self.assertEqual(paused.state, "PAUSED")
        self.assertIsNone(paused.position_ms)
        self.assertIsNone(paused.codecs)
        item.update(playerState="IDLE", currentTime=150)
        self.assertIsNone(snapshot(self.cast, media=True).playback.position_ms)

    def test_missing_namespace_or_changed_session_cannot_launch_or_reuse_media(self):
        client, _ = self.session()
        client.app_namespaces.clear()
        self.assertIsNone(snapshot(self.cast, media=True).playback)
        client.send_message.assert_not_called()
        client.app_namespaces.append(client.media_controller.namespace)
        client.send_message.side_effect = UnsupportedNamespace("closed")
        self.assertIsNone(snapshot(self.cast, media=True).playback)

        def switch(*_args, callback_function, **_kwargs):
            client.session_id = "changed"
            callback_function(True, {"type": "MEDIA_STATUS", "status": [{"playerState": "PLAYING"}]})

        client.send_message.side_effect = switch
        self.assertIsNone(snapshot(self.cast, media=True).playback)
        client.receiver_controller.launch_app.assert_not_called()

    def test_disconnect_on_failure(self):
        device = DeviceStatus("name", "Player", "Example", UUID(int=1), "cast", False)
        self.request.side_effect = lambda callback_function: callback_function(False, None)
        with (
            patch("cast_status.get_device_info", return_value=device),
            patch("cast_status.Chromecast", return_value=self.cast),
            self.assertRaises(RequestFailed),
        ):
            read("player.invalid")
        self.cast.disconnect.assert_called_once()
