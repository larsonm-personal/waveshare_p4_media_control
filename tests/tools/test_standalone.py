"""Check case selection and setup without an SDK, emulator or TLS package."""

import io
import subprocess
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import call, patch

from desktop.firmware.tests import standalone as runner


def options(*args):
    return runner.parse_args(["emu", "image.bin", *args])


class StandaloneTests(unittest.TestCase):
    def test_filtered_commands_match_suite_including_fixtures(self):
        run_id = runner.uuid4()

        def commands(*flags):
            with (
                patch.object(runner, "preflight"),
                patch.object(
                    runner, "fixture", side_effect=lambda _folder, name: (name + ".crt", name + ".key")
                ),
                patch.object(runner, "uuid4", return_value=run_id),
                patch.object(subprocess, "run") as run,
                redirect_stdout(io.StringIO()),
            ):
                runner.check(options(*flags))
                return run.call_args_list

        for flags in (
            (),
            ("--timing",),
            ("--outages",),
            ("--recovery", "fixtures"),
            ("--combined", "--dial", "--timing"),
            ("--combined", "--viewer-sockets", "6", "--dial", "--timing"),
            ("--combined", "--viewer-sockets", "1"),
            ("--updates",),
            ("--endurance", "smoke"),
            ("--endurance", "cut"),
        ):
            full = commands(*flags)
            names = runner.suite(options(*flags))
            self.assertEqual(len(names), len(full))
            for name, expected in zip(names, full, strict=True):
                with self.subTest(flags=flags, name=name):
                    self.assertTrue(runner.script(name).is_file())
                    self.assertEqual(commands(*flags, "--case", name), [expected])

    def test_viewer_cycles_require_the_four_peer_fixture(self):
        with redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
            options("--viewer-sockets", "6")
        trial = options("--combined", "--viewer-sockets", "6", "--dial")
        self.assertEqual(runner.select(trial), ("shield",))
        args = runner.arguments(trial, "shield", lambda name: (name + ".crt", name + ".key"))
        self.assertEqual(args[args.index("--viewer-sockets") + 1], "6")
        self.assertIn("tv.crt", args)
        self.assertIn("android-tv.crt", args)

    def test_endurance_supervisor_records_external_stop(self):
        for error, reason in [
            (KeyboardInterrupt(), "cancelled"),
            (subprocess.TimeoutExpired("node", 1), "runner timeout"),
            (subprocess.CalledProcessError(-9, "node"), "external stop"),
        ]:
            with (
                TemporaryDirectory() as tmp,
                patch.object(runner, "ROOT", Path(tmp)),
                patch.object(runner, "preflight"),
                patch.object(runner, "fixture", return_value=("cert", "key")),
                patch.object(subprocess, "run") as run,
                redirect_stdout(io.StringIO()),
            ):

                def interrupt(command, failure=error, root=Path(tmp), **_kwargs):
                    (root / "build" / "endurance" / command[-1]).mkdir(parents=True)
                    raise failure

                run.side_effect = interrupt
                with self.assertRaises(type(error)):
                    runner.check(options("--endurance", "cut"))
                (marker,) = (Path(tmp) / "build" / "endurance").glob("*/exit.txt")
                self.assertEqual(marker.read_text(), reason)

    def test_empty_unknown_and_wrong_suite_never_run(self):
        for bad in ("", "anything", "https", "firmware", "trial/endurance"):
            with self.assertRaises(ValueError):
                runner.select(options("--case", "receiver", "--case", bad))
        self.assertEqual(
            runner.select(options("--case", "shield", "--case", "receiver")), ("receiver", "shield")
        )

    def test_only_required_peers_and_cleanup_on_failure(self):
        result = io.StringIO()
        with (
            patch.object(runner, "preflight"),
            patch.object(runner, "fixture", return_value=("cert", "key")) as fixture,
            patch.object(subprocess, "run", side_effect=subprocess.CalledProcessError(1, "node")) as run,
            redirect_stdout(result),
            self.assertRaises(subprocess.CalledProcessError),
        ):
            runner.check(options("--case", "guide", "--case", "shield"))
        folder, _ = fixture.call_args.args
        self.assertEqual(fixture.call_args_list, [call(folder, "tv")])
        self.assertFalse(folder.exists())
        run.assert_called_once()
        self.assertIn("FAILED guide", result.getvalue())

    def test_wrong_profile_and_missing_https_inputs_fail_before_boot(self):
        with (
            TemporaryDirectory() as tmp,
            patch.object(subprocess, "run") as run,
            redirect_stdout(io.StringIO()),
        ):
            root = Path(tmp)
            for name in ("pkg/esp_emu.js", "pkg/esp_emu_bg.wasm", "vendor/esp_cosim_pb.js", "cosim.js"):
                file = root / "www" / name
                file.parent.mkdir(parents=True, exist_ok=True)
                file.write_bytes(b"fixture")
            o = options("--recovery", str(root), "--case", "https")
            o.emulator = root
            o.firmware = root / "board-merged.bin"
            with self.assertRaisesRegex(ValueError, "valid.pem"):
                runner.check(o)
            o.case = ["provision"]
            o.firmware.write_bytes(b"unmerged")
            with self.assertRaisesRegex(ValueError, "merged image"):
                runner.check(o)
            o.firmware.write_bytes(merged_image())
            with self.assertRaisesRegex(ValueError, "Expected recovery"):
                runner.check(o)
            o.case = ["https"]
            for label in ("valid", "expired", "wrong", "renewed"):
                for suffix in ("pem", "key"):
                    (root / f"{label}.{suffix}").write_bytes(b"example")
            (root / "trial_ca.pem").write_bytes(b"different CA")
            o.firmware.write_bytes(merged_image(b"Trial lease "))
            with self.assertRaisesRegex(ValueError, "trust root"):
                runner.check(o)
            run.assert_not_called()

    def test_host_cases_need_no_image_or_tls_setup(self):
        with patch.object(subprocess, "run") as run, redirect_stdout(io.StringIO()):
            runner.check(runner.parse_args(["--case", "usb"]))
            runner.check(runner.parse_args(["--outages", "--case", "transport"]))
        self.assertEqual(
            [args[0] for args in run.call_args_list],
            [(["node", runner.script(name)],) for name in ("usb", "transport")],
        )


def merged_image(marker=b""):
    flash = bytearray(0x10000)
    flash[0x8000:0x8004] = b"\xaa\x50\x00\x10"
    flash[0x8004:0x8008] = len(flash).to_bytes(4, "little")
    flash[0x8008:0x800C] = (4096).to_bytes(4, "little")
    app = bytearray(352)
    app[0] = 0xE9
    app[32:36] = b"\x32\x54\xcd\xab"
    app[80:90] = b"media_puck"
    return flash + app + b"Webmin ready\0Cannot initialize virtual link\0" + marker
