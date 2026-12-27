"""Check the actual disc demo and timed report stream against the compiled viewer."""

import subprocess
import sys
from dataclasses import dataclass
from io import BytesIO
from pathlib import Path
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "desktop" / "players"))
import disc_view
from player_pipe import watch


@dataclass
class Report:
    state: str
    position_ms: int | None = None
    duration_ms: int | None = None


window = Mock(stdin=BytesIO())
window.poll.return_value = None
window.wait.side_effect = subprocess.TimeoutExpired("puck", 1)
watch(window, disc_view.demo_samples(), 4)

reports = [Report("PLAYING", 0, 120000), Report("PAUSED", 2000, 120000), Report("UNAVAILABLE")]
with patch.object(disc_view, "monotonic", side_effect=[0, 1, 2, 2.1, 4, 4, 6]):
    watch(window, disc_view.samples(iter(reports)))
subprocess.run([sys.argv[1], "--disc-samples"], input=window.stdin.getvalue(), check=True, timeout=20)
