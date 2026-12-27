"""Pass the actual launcher demo stream to the off-screen Windows or C++ display."""

import subprocess
import sys
from io import BytesIO
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import Mock

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "desktop" / "players"))
import cast_view
from player_pipe import watch

window = Mock(stdin=BytesIO())
window.poll.return_value = None
window.wait.side_effect = subprocess.TimeoutExpired("puck", 1)
watch(window, cast_view.demo_samples(), 4)

reader = SimpleNamespace(connect=Mock(side_effect=OSError("offline")), PyChromecastError=RuntimeError)
watch(window, cast_view.samples("player.invalid", False, reader))
assert reader.connect.call_count == 3
subprocess.run([sys.argv[1], "--cast-samples"], input=window.stdin.getvalue(), check=True, timeout=20)
