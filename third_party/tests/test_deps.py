"""Offline checks for catalog propagation and upstream comparisons."""

import io
import sys
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from shutil import copyfile
from tempfile import TemporaryDirectory
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import deps
import updates


class PinTests(unittest.TestCase):
    def setUp(self):
        self.pins = deps.load_pins()

    def test_sync_and_lock_drift(self):
        root = Path(self.enterContext(TemporaryDirectory()))
        for path in ("third_party/web/package-lock.json", "hardware/dependencies.lock"):
            (root / path).parent.mkdir(parents=True, exist_ok=True)
            copyfile(deps.ROOT / path, root / path)
        with redirect_stdout(io.StringIO()):
            self.assertFalse(deps.check_files(self.pins, root=root, write=True))
        self.pins["python"]["aiowebostv"] = "999.0.0"
        self.pins["github"]["lvgl"]["ref"] = "v999.0.0"
        self.pins["npm"]["eslint"] = "999.0.0"
        client = root / "modules/lg_webos/requirements.txt"
        self.assertTrue(deps.check_files(self.pins, root=root))
        self.assertNotIn("999.0.0", client.read_text())
        with redirect_stdout(io.StringIO()):
            issues = deps.check_files(self.pins, root=root, write=True)
        self.assertIn("aiowebostv==999.0.0", client.read_text())
        for project in ("hardware", "src/tests/esp_idf", "tests/denon_display"):
            self.assertIn("==999.0.0", (root / project / "main/idf_component.yml").read_text())
        self.assertTrue(any("lvgl/lvgl" in issue for issue in issues))
        self.assertTrue(any("package-lock" in issue for issue in issues))

    def test_registry_revisions(self):
        entries = [{"version": v} for v in ("3.2.1~2", "3.2.1~10", "3.3.0-beta1")]
        entries.append({"version": "4.0.0", "yanked": True})
        with patch.object(updates, "metadata", return_value={"versions": entries}):
            self.assertEqual(updates.candidate("idf", "demo/component", "3.2.0", self.pins), "3.2.1~10")
        self.assertEqual(updates.version_key("v6.1"), updates.version_key("6.1.0"))

    def test_incomplete_report_still_includes_other_results(self):
        def response(url):
            if url.endswith("/commits/HEAD"):
                return {"sha": "a" * 40}
            raise TimeoutError("offline")

        items = [("npm", "eslint", "1.0.0"), ("github", "beamhound", "b" * 40)]
        output = io.StringIO()
        with (
            patch.object(updates, "metadata", side_effect=response),
            patch.object(updates, "dependencies", return_value=items),
            redirect_stdout(output),
        ):
            self.assertEqual(updates.check_updates(self.pins), 1)
        self.assertIn("different HEAD", output.getvalue())
        self.assertIn("1 unknown", output.getvalue())
