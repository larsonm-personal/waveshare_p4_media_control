"""Check that every SDK scope is generated, complete and fails closed."""

import re
import subprocess
import sys
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "rust/bridge"))
import generate

BRIDGE = generate.HERE
ROOT = BRIDGE.parents[1]


class SdkHeaders(unittest.TestCase):
    def setUp(self):
        self.out = Path(self.enterContext(TemporaryDirectory()))

    def prototypes(self, *declarations):
        files = []
        for index, text in enumerate(declarations):
            source = self.out / f"test{index}.rs"
            source.write_text(text, encoding="ascii")
            files.append(source)
        return generate.declarations(files)

    def test_pointer_results_and_shared_functions(self):
        read = "fn media_word(buf: *const u8) -> *mut u32;"
        header = self.prototypes(read, read.replace("buf", "data"))
        self.assertEqual(header.count("media_word"), 1)
        self.assertIn("uint32_t* media_word(const uint8_t* buf);", header)
        for replacement in ["fn media_word(buf: *mut u8) -> *mut u32;", "fn media_word(buf: *const u8);"]:
            with self.assertRaisesRegex(ValueError, "Conflicting SDK signatures"):
                self.prototypes(read, replacement)

    def test_unsupported_signatures_fail_the_build(self):
        for signature in ["() -> Option<u32>", "(x: &str)", "(f: fn(u32))", "(x: [u32; 2])"]:
            with self.assertRaises(ValueError):
                self.prototypes(f"fn media_changed{signature};")

    def test_widget_events_share_one_numeric_assignment(self):
        down = "const MEDIA_LV_EVENT_DOWN: u32 = 1;"
        header = self.prototypes(down)
        self.assertIn("#define MEDIA_LV_EVENT_DOWN 1u", header)
        self.prototypes(down, down.replace("EVENT_DOWN", "SVG_ROOT"))
        for invalid in [down, down.replace("DOWN", "UP"), down.replace("1", "OTHER")]:
            with self.assertRaisesRegex(ValueError, "LVGL tag"):
                self.prototypes(down, invalid)

    def test_usb_events_have_a_separate_numeric_assignment(self):
        host = "const MEDIA_USB_EVENT_HOST: u32 = 1;"
        header = self.prototypes(host, host.replace("USB", "LV"))
        self.assertIn("#define MEDIA_USB_EVENT_HOST 1u", header)
        for invalid in [host, host.replace("HOST", "RETURNED"), host.replace("1", "0x1")]:
            with self.assertRaisesRegex(ValueError, "USB tag"):
                self.prototypes(host, invalid)

    def test_supported_fonts_are_data(self):
        def table(sizes):
            return f"pub const FONT_SIZES: &[u8] = &[{sizes}];\nfn unrelated() -> u32 {{ 999 }}"

        self.assertEqual(generate.font_sizes(table("14,\n16, 32,")), [14, 16, 32])
        for invalid in ["", "0", "256", "14, 14", "32, 16", "14 + 2", "14, OTHER"]:
            with self.subTest(invalid=invalid), self.assertRaises(ValueError):
                generate.font_sizes(table(invalid))

    def test_scopes(self):
        for scope, representative in [
            ("product", "media_test_frame"),
            ("panel", "media_lv_widget"),
            ("http", "media_http_method"),
            ("players", "media_tls_connect"),
            ("hid", "media_hid_parse"),
        ]:
            folder = self.out / scope
            command = [sys.executable, "-B", BRIDGE / "generate.py", folder, "--scope", scope]
            subprocess.run(command, check=True)
            path = folder / "media_sdk.h"
            header = path.read_text(encoding="ascii")
            names = re.findall(r"\b(media_\w+)\(", header)
            self.assertIn(representative, names)
            self.assertEqual("media_gfx_frame" in names, scope == "product")
            self.assertEqual(len(names), len(set(names)))
            self.assertEqual("media_hid_parse" in names, scope == "hid")
            self.assertEqual("media_http_method" in names, scope in {"http", "product"})
            for stream in ("media_hash", "media_nodelay", "media_tls_connect", "media_verify"):
                self.assertEqual(stream in names, scope in {"players", "product"})
            self.assertEqual((folder / "media_fonts.inc").exists(), scope in {"panel", "product"})
            tags = set(re.findall(r"#define (MEDIA_LV_[A-Z]+_\w+)", header))
            used = set(
                re.findall(r"\bMEDIA_LV_[A-Z]+_\w+", (BRIDGE / "graphics.c").read_text(encoding="ascii"))
            )
            if scope == "panel":
                used = {tag for tag in used if tag.startswith("MEDIA_LV_EVENT_")}
            self.assertEqual(tags, used if scope in {"panel", "product"} else set())
            usb = set(re.findall(r"#define (MEDIA_USB_EVENT_\w+)", header))
            events = set(re.findall(r"\bMEDIA_USB_EVENT_\w+", (BRIDGE / "usb.c").read_text(encoding="ascii")))
            self.assertTrue(events)
            self.assertEqual(usb, events if scope == "product" else set())
            before = path.stat().st_mtime_ns
            subprocess.run(command, check=True)
            self.assertEqual(before, path.stat().st_mtime_ns)

    def test_every_adapter_includes_the_generated_header(self):
        scopes = {
            "product": [
                BRIDGE,
                ROOT / "hardware/main/physical",
                ROOT / "tests/board",
                ROOT / "tests/standalone/trial",
            ],
            "hid": [ROOT / "modules/hid_remote/tests/esp_idf/main"],
        }
        for scope, paths in scopes.items():
            folder = self.out / scope
            subprocess.run(
                [sys.executable, "-B", BRIDGE / "generate.py", folder, "--scope", scope], check=True
            )
            header = (folder / "media_sdk.h").read_text(encoding="ascii")
            declarations = set(re.findall(r"\b(media_\w+)\(", header))
            used = set()
            for path in paths:
                for source in path.glob("*.c"):
                    text = source.read_text(encoding="ascii")
                    functions = set(re.findall(r"\b(media_\w+)\s*\(", text))
                    if not functions:
                        continue
                    self.assertIn('#include "media_sdk.h"', text, source.name)
                    self.assertFalse(
                        functions - declarations,
                        f"Missing declarations in {source.name}: {functions - declarations}",
                    )
                    used.update(functions)
            self.assertFalse(declarations - used, f"Unused {scope} declarations: {declarations - used}")


if __name__ == "__main__":
    unittest.main()
