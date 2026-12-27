"""Run real aiowebostv requests and response parsing with a synthetic TV socket."""

import asyncio
import json
from types import SimpleNamespace
from unittest import IsolatedAsyncioTestCase
from unittest.mock import patch

from aiowebostv import WebOsClient
from lg_webos import picture


class PictureTest(IsolatedAsyncioTestCase):
    async def asyncSetUp(self):
        self.tv = WebOsClient("tv.invalid", "private-key")
        self.tv.connection = SimpleNamespace(send_json=self.respond)
        self.replies = {}
        self.requests = []

    async def respond(self, message):
        self.assertEqual(message["type"], "request")
        self.assertEqual(message["uri"], "ssap://settings/getSystemSettings")
        payload = message["payload"]
        self.assertEqual(set(payload), {"category", "keys"})
        (key,) = payload["keys"]
        self.requests.append((payload["category"], key))
        response = {"id": message["id"], **self.replies[key]}
        await asyncio.sleep(0)
        self.tv._process_text_message(json.dumps(response))

    async def test_isolated_reads_and_sanitized_errors(self):
        self.replies = {
            "pictureMode": {
                "type": "response",
                "payload": {"returnValue": True, "settings": {"pictureMode": "cinema", "extra": "private"}},
            },
            "truMotionMode": {
                "type": "response",
                "payload": {"returnValue": True, "settings": {"truMotionMode": "off"}},
            },
            "truMotionJudder": {
                "type": "error",
                "error": "403 permission denied for private-key",
                "payload": {},
            },
            "truMotionBlur": {
                "type": "response",
                "payload": {"returnValue": True, "settings": {"another": 5}},
            },
        }
        data = await picture.read(self.tv, "motion")
        self.assertEqual(
            data,
            {
                "pictureMode": {"value": "cinema"},
                "truMotionMode": {"value": "off"},
                "truMotionJudder": {"issue": "Denied"},
                "truMotionBlur": {"issue": "Not reported"},
            },
        )
        self.assertCountEqual(self.requests, [("picture", key) for key in self.replies])

    async def test_separate_ai_category_and_timeout(self):
        self.replies = {
            "pictureMode": {"type": "error", "error": "404 no such service or method", "payload": {}},
            "superResolution": {
                "type": "response",
                "payload": {"returnValue": True, "settings": {"superResolution": 0}},
            },
            "ai_Picture": {
                "type": "response",
                "payload": {"returnValue": True, "settings": {"ai_Picture": False}},
            },
        }
        data = await picture.read(self.tv, "upscaling")
        self.assertEqual(data["pictureMode"], {"issue": "No service"})
        self.assertEqual(data["superResolution"], {"value": 0})
        self.assertIs(data["ai_Picture"]["value"], False)
        self.assertIn(("aiPicture", "ai_Picture"), self.requests)
        with patch.object(self.tv, "request", side_effect=TimeoutError):
            timed_out = await picture.read(self.tv, "brightness")
        self.assertEqual(timed_out["backlight"], {"issue": "Timed out"})
        self.assertEqual(self.tv.futures, {})
