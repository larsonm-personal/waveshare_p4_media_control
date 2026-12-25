"""Exercise the installed client's response handler with synthetic replies."""

from dataclasses import asdict
from unittest import TestCase
from unittest.mock import Mock, patch
from uuid import UUID

from pychromecast.dial import DeviceStatus
from pychromecast.error import RequestFailed

from cast_status import read, snapshot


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
        asleep = self.reply(isStandBy=True, isActiveInput=False,
                            volume={"level": 7/15, "stepInterval": 1/15, "muted": False})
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

    def test_disconnect_on_failure(self):
        device = DeviceStatus("name", "Player", "Example", UUID(int=1), "cast", False)
        self.request.side_effect = lambda callback_function: callback_function(False, None)
        with patch("cast_status.get_device_info", return_value=device), \
                patch("cast_status.Chromecast", return_value=self.cast):
            with self.assertRaises(RequestFailed):
                read("player.invalid")
        self.cast.disconnect.assert_called_once()
