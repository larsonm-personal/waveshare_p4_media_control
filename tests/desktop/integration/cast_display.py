"""Pass the actual launcher demo stream to the Rust host's offscreen display."""

import json
import subprocess
import sys
from contextlib import closing
from dataclasses import dataclass
from io import BytesIO
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import MagicMock, Mock

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "desktop" / "players"))
import cast_view
from player_pipe import watch

window = Mock(stdin=BytesIO())
window.poll.return_value = None
window.wait.side_effect = subprocess.TimeoutExpired("puck", 1)
watch(window, cast_view.demo_samples(), 4)

reader = SimpleNamespace(connect=Mock(side_effect=OSError("offline")), PyChromecastError=RuntimeError)
offset = window.stdin.tell()
watch(window, cast_view.samples("player.invalid", False, reader))
assert reader.connect.call_count == 3
assert [json.loads(line) for line in window.stdin.getvalue()[offset:].splitlines()] == [
    {"unavailable": True, "attempt": attempt, "limit": 3} for attempt in (1, 2, 3)
]
subprocess.run([sys.argv[1], "--cast-samples"], input=window.stdin.getvalue(), check=True, timeout=20)


@dataclass
class Idle:
    playback: None = None


# room_watch and the standalone viewer pull directly from samples().
# A valid idle reading ends a failure streak. Closing the iterator must
# also release an open player when the Denon selects another input.
first, second = MagicMock(), MagicMock()
reader.connect = Mock(side_effect=[OSError("offline"), first, second])
reader.snapshot = Mock(side_effect=[Idle(), OSError("connection lost"), Idle()])
with closing(cast_view.samples("player.invalid", False, reader)) as reports:
    assert next(reports)["attempt"] == 1
    idle = next(reports)
    assert idle["playback"] is None and "unavailable" not in idle
    reader.snapshot.assert_called_once_with(first.__enter__.return_value, media=True, include_title=False)
    assert next(reports) == {"unavailable": True, "attempt": 1, "limit": 3}
    first.__exit__.assert_called_once()
    assert next(reports)["playback"] is None
second.__exit__.assert_called_once()
assert reader.connect.call_count == 3
