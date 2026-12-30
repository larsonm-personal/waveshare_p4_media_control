"""Synthetic archives and waveforms only. No appliance, network, or upstream fixture."""

import asyncio
import hashlib
import io
import json
import unittest
from contextlib import closing
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch
from zipfile import ZipFile

from modules.closet_ir import catalog_cli, cli, ir_button, ir_library, ir_pack, ir_trial, pronto
from modules.closet_ir import ir_catalog as catalog
from modules.closet_ir.tests import pack_sample
from third_party.python import openinfrared

PRESS = "0000 006D 0002 0000 0010 0020 0010 0B19"
PROFILE = "DVD/Example/Remote 1"


class CatalogTests(unittest.TestCase):
    def setUp(self):
        folder = TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.cache = Path(folder.name) / "profiles.zip"
        self.library = self.cache.with_name("commands.local.json")
        with ZipFile(self.cache, "w") as db:
            db.writestr(
                f"database-{openinfrared.REVISION}/{PROFILE}.json",
                json.dumps({"Menu": PRESS, "Title": PRESS.lower(), "Bad": "0000 006D 0001 0000 1234"}),
            )
        self.get_catalog = self.enterContext(ir_button.layout_catalog(self.cache))
        self.digest = hashlib.sha256(self.cache.read_bytes()).hexdigest()
        self.enterContext(patch("third_party.python.openinfrared.SHA256", self.digest))
        self.download = self.enterContext(
            patch("third_party.python.openinfrared.urlopen", side_effect=AssertionError)
        )

    def run_cli(self, *args):
        return catalog_cli.main(["--archive", str(self.cache), *args])

    def test_one_press_and_malformed_frames(self):
        self.assertEqual(pronto.decode(PRESS), {"carrier_hz": 38029, "timings_us": [421, -841, 421]})
        for bad in (
            "",
            PRESS + " 0011",
            "0100" + PRESS[4:],
            PRESS.replace("006D", "0000"),
            PRESS.replace("0020", "0000"),
            PRESS.replace("0002 0000", "0001 0001"),
        ):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                pronto.decode(bad)
        self.assertIn("error", catalog.inspect({"K": PRESS.replace("006D", "0001")})["K"])

    def test_offline_preview_and_alias(self):
        self.assertEqual(self.run_cli("find", "dvd", "remote"), [PROFILE])
        self.assertEqual(self.run_cli("keys", PROFILE, "men"), {"Menu": "Check aliases"})
        result = self.run_cli("preview", PROFILE, "Menu")
        self.assertEqual(result["aliases"], ["Title"])
        self.assertEqual(result["timing_count"], 3)
        self.assertFalse(self.library.exists())
        with self.assertRaises(ValueError):
            self.run_cli("preview", PROFILE, "menu")
        self.download.assert_not_called()

    def test_import_preserves_source_and_learned_entries(self):
        ir_library.save_signal("demo.learned", pronto.decode(PRESS), self.library)

        def save(key):
            self.run_cli("save", PROFILE, key, "demo.menu", "--library", str(self.library))

        with self.assertRaises(ValueError):
            save("Bad")
        save("Menu")
        saved = ir_library.load(self.library)
        self.assertEqual(saved["demo.menu"]["origin"]["revision"], openinfrared.REVISION)
        self.assertEqual(ir_library.lookup("demo.menu", self.library), saved["demo.learned"])
        with patch.object(cli, "Node", side_effect=AssertionError("unexpected device connection")):
            preview = asyncio.run(cli.run(["--library", str(self.library), "send", "demo.menu"]))
        self.assertEqual(preview["status"], "preview only")
        self.assertEqual(preview["origin"]["aliases"], ["Title"])
        with self.assertRaises(ValueError):
            save("Title")
        self.assertEqual(ir_library.load(self.library), saved)

    def test_layout_keeps_the_exact_alias_and_embeds_only_custom_signals(self):
        self.run_cli("save", PROFILE, "Title", "disc.menu", "--library", str(self.library))
        ir_library.save_signal("disc.extra", pronto.decode(PRESS), self.library)

        def button(*args):
            return ir_button.main(["--archive", str(self.cache), *args])

        imported = button("saved", "disc.menu", "Menu", "--library", str(self.library))
        self.assertEqual(imported, button("catalog", PROFILE, "Title", "Menu"))
        self.assertEqual(
            imported["ir"],
            {
                "database": "OpenInfrared",
                "revision": openinfrared.REVISION,
                "profile": PROFILE,
                "button": "Title",
            },
        )
        custom = button("saved", "disc.extra", "Extra", "--library", str(self.library))
        self.assertEqual(custom["ir"], pronto.decode(PRESS))
        layout = self.cache.with_name("test.json")
        home = {"left": imported, "top": custom, "bottom": "scenes"}
        layout.write_text(json.dumps({"pages": {"home": home}}), encoding="utf-8")
        previews = button("check", str(layout))
        self.assertEqual(previews["left"]["aliases"], ["Menu"])
        self.assertEqual(previews["top"]["timing_count"], 3)
        self.assertNotIn("timings_us", json.dumps(previews))
        self.assertEqual(
            ir_button.resolve(custom["ir"], None)[0],
            ir_button.resolve(imported["ir"], self.get_catalog)[0],
        )
        self.download.assert_not_called()

    def test_layout_opens_one_verified_snapshot_only_for_references(self):
        embedded = {"label": "Info", "ir": pronto.decode(PRESS)}
        home = {"left": embedded}
        doc = {"pages": {"home": home}}
        with patch.object(openinfrared, "read_archive", wraps=openinfrared.read_archive) as read:
            with ir_button.layout_catalog(self.cache) as get_catalog:
                ir_button.inspect_home(doc, get_catalog)
                read.assert_not_called()
                for slot, key in [("top", "Menu"), ("right", "Title")]:
                    source = {
                        "database": "OpenInfrared",
                        "revision": openinfrared.REVISION,
                        "profile": PROFILE,
                        "button": key,
                    }
                    home[slot] = {"label": key, "ir": source}
                result = ir_button.inspect_home(doc, get_catalog)
            read.assert_called_once_with(self.cache)
        self.assertEqual(result["top"]["button"], "Menu")
        self.assertEqual(result["right"]["button"], "Title")

    def test_layout_does_not_guess_after_a_source_change(self):
        self.run_cli("save", PROFILE, "Menu", "disc.menu", "--library", str(self.library))
        ref = ir_button.from_library("disc.menu", self.library, self.get_catalog)
        for change in (
            {"button": "menu"},
            {"revision": "a" * 40},
            {"profile": "DVD/Missing"},
            {"database": "other"},
            pronto.decode(PRESS),
        ):
            with self.subTest(change=change), self.assertRaises(ValueError):
                ir_button.resolve({**ref, **change}, self.get_catalog)
        data = json.loads(self.library.read_bytes())
        data["commands"]["disc.menu"]["carrier_hz"] += 1
        self.library.write_text(json.dumps(data), encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "differs"):
            ir_button.from_library("disc.menu", self.library, self.get_catalog)
        self.download.assert_not_called()

    def test_pack_preserves_exact_catalog_identity_even_when_the_frame_is_shared(self):
        self.run_cli("save", PROFILE, "Title", "disc.title", "--library", str(self.library))
        self.run_cli("save", PROFILE, "Menu", "disc.menu", "--library", str(self.library))
        folder = self.library.parent
        journal, layout = folder / "trials.local.sqlite3", folder / "config.local.json"
        output = folder / "buttons.local.rs"
        args = [
            "--library",
            str(self.library),
            "--journal",
            str(journal),
            "--archive",
            str(self.cache),
            "--layout",
            str(layout),
            "--write",
            str(output),
        ]

        def pack(source, *numbers):
            action = {"label": "Menu", "ir": source}
            layout.write_text(json.dumps({"pages": {"home": {"left": action}}}), encoding="utf-8")
            return ir_pack.main([*map(str, numbers), *args])

        ref = ir_button.from_library("disc.title", self.library, self.get_catalog)
        signal = pronto.decode(PRESS)
        ir_library.save_signal("disc.learned", signal, self.library)
        origin = ir_library.entry("disc.title", self.library)["origin"]
        with closing(ir_trial.journal(journal)) as db:
            title = pack_sample.record(db, self.library, "disc.title")
            menu = pack_sample.record(db, self.library, "disc.menu")
            learned = pack_sample.record(db, self.library, "disc.learned")
            result = pack(ref, menu, title, learned)
            self.assertEqual(result["home"]["left"]["name"], "disc.title")
            self.assertEqual(pack(signal, menu, title, learned)["home"]["left"]["trial"], learned)
            before = output.read_bytes()
            for source, number in ((ref, menu), (ref, learned), (signal, title)):
                with self.assertRaisesRegex(ValueError, "pages.home.left: no selected trial"):
                    pack(source, number)
            for field in ("database", "revision", "profile", "frame"):
                name = "test." + field
                saved = {**signal, "carrier_hz": 40000} if field == "frame" else signal
                metadata = origin if field == "frame" else {**origin, field: "changed"}
                ir_library.save_signal(name, saved, self.library, origin=metadata)
                with self.assertRaisesRegex(ValueError, "no selected trial"):
                    pack(ref, pack_sample.record(db, self.library, name))
        for bad in ({k: v for k, v in ref.items() if k != "revision"}, {**ref, "revision": "0" * 40}):
            with self.assertRaisesRegex(ValueError, "pages.home.left"):
                pack(bad, title)
        self.cache.unlink()
        with self.assertRaisesRegex(ValueError, "Missing OpenInfrared archive"):
            pack(ref, title)
        self.assertEqual(output.read_bytes(), before)
        self.download.assert_not_called()

    def test_archive_pin_and_offline_reuse(self):
        download = self.cache.with_name("cached.zip")
        payload = self.cache.read_bytes()
        self.download.side_effect = [io.BytesIO(b"wrong"), io.BytesIO(payload)]
        with self.assertRaisesRegex(ValueError, "SHA-256"):
            openinfrared.fetch(download)
        self.assertFalse(download.exists())
        openinfrared.fetch(download)
        openinfrared.fetch(download)
        self.assertEqual(self.download.call_count, 2)
        download.write_bytes(payload + b"changed")
        with self.assertRaisesRegex(ValueError, "SHA-256"):
            catalog_cli.main(["--archive", str(download), "find"])
