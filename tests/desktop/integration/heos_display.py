"""Feed the actual offline HEOS examples to the compiled playback page."""

import subprocess
import sys
from io import BytesIO
from pathlib import Path
from unittest.mock import Mock

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "desktop" / "players"))
from heos_view import demo_samples
from player_pipe import watch

window = Mock(stdin=BytesIO())
window.wait.side_effect = subprocess.TimeoutExpired("puck", 1)
watch(window, demo_samples(), 4)
subprocess.run([sys.argv[1], "--heos-samples"], input=window.stdin.getvalue(), check=True, timeout=20)
