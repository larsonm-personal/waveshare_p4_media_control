"""Check password setup without opening a listener or reading real settings."""

import contextlib
import io
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from desktop.firmware import webmin


class WebminSettings(unittest.TestCase):
    def test_private_setup(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "webmin.local.json"
            password = "A test passphrase with \xd6"
            output = io.StringIO()
            with (
                patch.object(webmin, "FILE", path),
                patch("builtins.input", return_value="Lab Wi-Fi"),
                patch("getpass.getpass", return_value=password),
                patch("sys.argv", ["webmin.py"]) as argv,
                contextlib.redirect_stdout(output),
            ):
                webmin.main()
                config = json.loads(path.read_text(encoding="utf-8"))
                first = webmin.validate(config)
                self.assertEqual(config["wifi_ssid"], "Lab Wi-Fi")
                self.assertTrue(first.startswith("pbkdf2_sha256$600000$"))
                self.assertNotIn(password, path.read_text(encoding="utf-8"))
                with self.assertRaises(ValueError):
                    webmin.main()
                argv.append("--check")
                webmin.main()
                with patch("getpass.getpass", return_value="different"), self.assertRaises(ValueError):
                    webmin.main()
                argv[1] = "--replace"
                webmin.main()
                self.assertNotEqual(first, webmin.validate(json.loads(path.read_text(encoding="utf-8"))))
                self.assertNotIn(password, output.getvalue())
                self.assertNotIn(first, output.getvalue())

    def test_disabled_and_trial_settings(self):
        root = Path(__file__).resolve().parents[3]
        for name in ("webmin.example.json", "tests/board/peripherals/webmin.test.json"):
            with self.assertRaises(ValueError):
                webmin.validate(json.loads((root / name).read_text(encoding="utf-8")))
        with self.assertRaises(ValueError):
            webmin.validate({"wifi_ssid": "Lab", "password": "clear text"})
        with self.assertRaises(ValueError):
            webmin.unique([("wifi_ssid", "A"), ("wifi_ssid", "B")])


if __name__ == "__main__":
    unittest.main()
