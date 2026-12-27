"""Check the private pipe with the real webOS state handlers and a fake connection."""

import asyncio
import json
import sys
from io import BytesIO
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "desktop" / "players"))
import tv_view
from aiowebostv import WebOsClient, WebOsTvPairError


async def exercise(path):
    path.write_text('{"host":"tv.invalid","client_key":"private-key"}', encoding="utf-8")
    window = Mock(stdin=BytesIO())
    window.poll.return_value = None
    tv = WebOsClient("tv.invalid", "private-key")
    tv.tv_info.system = {"modelName": "Demo", "serialNumber": "private-serial"}
    tv.tv_state.channels = []
    await tv.set_power_state({"state": "Active"})
    await tv.set_inputs_state([{"appId": "external.av", "id": "HDMI3", "label": "Receiver"}])
    await tv.set_current_app_state("external.av")

    # Stay on one input, lose the connection, time out, then reconnect once.
    with (
        patch("modules.lg_webos.lg_tv.WebOsClient", return_value=tv) as client,
        patch.object(tv, "connect", side_effect=[True, TimeoutError(), True]),
        patch.object(tv, "is_connected", side_effect=[True, True, False, True, False]),
        patch("asyncio.sleep", return_value=None),
    ):
        await tv_view.forward(window, path)
        assert client.call_count == 3
        assert all(c.args == ("tv.invalid", "private-key") for c in client.call_args_list)
    feed = window.stdin.getvalue()
    assert b"private-" not in feed and b"tv.invalid" not in feed
    first, repeat, dropped, timeout, recovered, last = map(json.loads, feed.splitlines())
    assert first == repeat == recovered and first["input_id"] == "HDMI3"
    assert dropped == timeout == last == {"unavailable": True}

    with patch.object(WebOsClient, "connect", side_effect=WebOsTvPairError()) as connect:
        try:
            await tv_view.forward(window, path)
        except WebOsTvPairError:
            pass
        else:
            raise AssertionError("Expected a rejected key")
        connect.assert_awaited_once()


with TemporaryDirectory() as folder:
    asyncio.run(exercise(Path(folder) / "tv.local.json"))
print("LG feed checks passed")
