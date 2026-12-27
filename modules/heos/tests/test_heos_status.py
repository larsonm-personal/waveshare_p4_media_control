"""Replay HEOS responses through the installed client's in-memory streams."""

import asyncio
import json
import unittest
from contextlib import aclosing
from dataclasses import asdict
from datetime import timedelta
from unittest.mock import AsyncMock, Mock, patch

from heos_status import HeosError, PlayerSelectionError, connected, observe, select, snapshot


class PlayerTest(unittest.IsolatedAsyncioTestCase):
    async def asyncSetUp(self):
        self.reader = asyncio.StreamReader()
        self.writer = Mock(write=self.request, drain=AsyncMock(), wait_closed=AsyncMock())
        self.open = self.enterContext(
            patch("asyncio.open_connection", return_value=(self.reader, self.writer))
        )
        self.players = [{"pid": -5, "name": "Private room", "model": "Example AVR", "serial": "private"}]
        self.media = {"type": "song", "song": "Private song", "artist": "Private artist", "sid": 1024}
        self.requests = []

    def message(self, command, message="", payload=None):
        data = {"heos": {"command": command, "result": "success", "message": message}, "payload": payload}
        self.reader.feed_data(json.dumps(data).encode() + b"\r\n")

    def request(self, data):
        # A write to playback, volume, power or account settings fails the test.
        command, _, params = data.decode().strip().removeprefix("heos://").partition("?")
        self.requests.append(command)
        replies = {
            "system/check_account": ("signed_in&un=private", None),
            "system/register_for_change_events": ("enable=on", None),
            "player/get_players": ("", self.players),
            "player/get_play_state": (params + "&state=play", None),
            "player/get_now_playing_media": (params, self.media),
            "player/get_volume": (params + "&level=22", None),
            "player/get_mute": (params + "&state=off", None),
            "player/get_play_mode": (params + "&repeat=off&shuffle=off", None),
        }
        self.assertIn(command, replies)
        asyncio.get_running_loop().call_soon(self.message, command, *replies[command])

    async def test_selection_and_private_fields(self):
        self.players.append({"pid": 4, "name": "Other", "model": "Speaker"})
        async with connected("heos.invalid") as client:
            with self.assertRaises(PlayerSelectionError):
                select(client)
            with self.assertRaises(PlayerSelectionError):
                select(client, 99)
            player = select(client, -5)
            report = snapshot(player)
            self.assertEqual((report.model, report.state, report.source_id), ("Example AVR", "PLAYING", 1024))
            self.assertNotIn("private", json.dumps(asdict(report)).lower())
            self.assertIsNone(report.position_ms)
            self.assertEqual(snapshot(player, include_title=True).artist, "Private artist")
        self.open.assert_awaited_once()
        self.writer.close.assert_called_once()
        self.assertEqual(self.requests.count("player/get_players"), 1)

    async def test_progress_pause_new_media_and_stop(self):
        async with connected("heos.invalid") as client:
            player = select(client)
            async with aclosing(observe(client, player, include_title=True)) as stream:
                self.assertEqual((await anext(stream)).title, "Private song")

                async def event(name, details=""):
                    self.message("event/player_" + name, "pid=-5" + details)
                    return await asyncio.wait_for(anext(stream), 1)

                play = await event("now_playing_progress", "&cur_pos=36000&duration=90000")
                self.assertEqual((play.position_ms, play.duration_ms), (36000, 90000))
                paused = await event("state_changed", "&state=pause")
                self.assertEqual((paused.state, paused.position_ms), ("PAUSED", 36000))
                self.media = {"type": "station", "station": "Second", "sid": 3}
                station = await event("now_playing_changed")
                self.assertEqual((station.title, station.media_type), ("Second", "station"))
                self.assertIsNone(station.position_ms)
                self.assertIsNone(station.artist)
                stopped = await event("state_changed", "&state=stop")
                self.assertEqual(stopped.state, "STOPPED")
                self.assertIsNone(stopped.title)
                self.assertIsNone(stopped.source_id)

    async def test_expired_clock_and_lost_connection(self):
        async with connected("heos.invalid") as client:
            player = select(client)
            async with aclosing(observe(client, player)) as stream:
                await anext(stream)
                self.message("event/player_now_playing_progress", "pid=-5&cur_pos=34000&duration=0")
                report = await asyncio.wait_for(anext(stream), 1)
                self.assertEqual(report.position_ms, 34000)
                self.assertIsNone(report.duration_ms)
                player.now_playing_media.current_position_updated -= timedelta(seconds=7)
                self.assertIsNone(snapshot(player).position_ms)
                self.reader.feed_eof()
                with self.assertRaises(HeosError):
                    await asyncio.wait_for(anext(stream), 1)
        self.open.assert_awaited_once()
