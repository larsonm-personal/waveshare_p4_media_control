"""Exercise the emitter independently of the build. No checked-in binary artifacts."""

import json
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

import contract
import generate
import handsets


class ContractTests(unittest.TestCase):
    def test_standalone_catalog(self):
        self.assertEqual(handsets.HEADER.read_text(encoding="ascii"), handsets.cpp())
        self.assertEqual(
            generate.controls.HEADER.read_text(encoding="ascii"), generate.controls.action_names()
        )

    def test_reproducible(self):
        with TemporaryDirectory() as first, TemporaryDirectory() as second:
            a, b = Path(first), Path(second)
            generate.generate(a)
            generate.generate(b)
            self.assertEqual(
                {p.name: p.read_bytes() for p in a.iterdir()}, {p.name: p.read_bytes() for p in b.iterdir()}
            )
            report = json.loads((a / "abi.json").read_text(encoding="ascii"))
            self.assertEqual(report["records"]["PkBatch"]["bytes"], 88)
            self.assertEqual(report["records64"]["PkBatch"]["bytes"], 104)
            self.assertEqual(report["records"]["PkReply"]["bytes"], 40)
            for sizes in ("records", "records64"):
                for name in ("PkOp", "PkInfo"):
                    self.assertEqual(report[sizes][name]["bytes"], 32)
            self.assertEqual(report["records"]["PkDisplay"]["bytes"], 48)
            self.assertEqual(report["records64"]["PkDisplay"]["bytes"], 80)
            with patch.object(contract, "RULES", contract.RULES + 1):
                generate.generate(b)
            self.assertNotEqual((a / "puck_abi.h").read_bytes(), (b / "puck_abi.h").read_bytes())

    def test_prune_only_obsolete_generated_outputs(self):
        with TemporaryDirectory() as folder:
            out = Path(folder)
            generate.generate(out)
            old = json.loads((out / "abi.json").read_bytes())
            for name in ("puck_retired.inc", "unrelated.h"):
                old["lines"][name] = 1
                (out / name).write_text("one", encoding="ascii")
            (out / "abi.json").write_text(json.dumps(old), encoding="ascii")
            generate.generate(out)
            self.assertFalse((out / "puck_retired.inc").exists())
            self.assertTrue((out / "unrelated.h").exists())

    def test_page_fields_are_unique_and_mapped(self):
        fields = generate.controls.SLOTS
        with patch.object(generate.controls, "SLOTS", [*fields, fields[0]]), self.assertRaises(ValueError):
            generate.contract()
        with (
            patch.object(generate.controls, "SLOTS", [("home", "top", "ring[0]", ["absent"], "simple", 0)]),
            self.assertRaises(ValueError),
        ):
            generate.contract()

    def test_reject_ambiguous_or_unsafe(self):
        invalid = [
            (contract.TAGS["event"], "new", 1),
            (contract.PAINT, "fields", {}),
            (contract.PAINT["fields"], "text", "negative-spacing"),
            (contract.PAINT, "fonts", [14, 14]),
            (contract.PAINT["limits"], "ops", 2**32),
            (contract.GEOMETRY, "keys", "not-a-field"),
            (contract.GEOMETRY, "vertices", 65),
            (contract.TAGS["mode"], "live", 2),
            (contract.RECORDS, "Extra", ("rust", "x:unspecified")),
            (contract.RECORDS, "Extra", ("rust", "x:tag y:ms")),
            (contract.RECORDS, "Extra", ("shared", "x:ms")),
            (contract.DENON, "range", []),
            (contract.DENON, "observation", []),
            (contract.DENON, "properties", contract.DENON["properties"][:-1]),
            (contract.DENON, "commands", contract.DENON["commands"] * 2),
            (contract.DENON, "cleanup", "own"),
            (contract.DENON, "thread", "callback"),
        ]
        for mapping, key, value in invalid:
            with self.subTest(key=key), patch.dict(mapping, {key: value}), self.assertRaises(ValueError):
                generate.contract()

    def test_schema_only_field_and_operation_mapping(self):
        with patch.dict(
            contract.DENON,
            {
                "observation": [("db", "optional_db"), ("muted", "optional_bool")],
                "commands": [("set_volume", "Change", "half_db"), ("set_mute", "SetMute", "bit")],
            },
        ):
            generate.contract()
            result = generate.native()
            self.assertIn("denon::Zone::db", result)
            self.assertIn("return denon::Change{value / 2.0}", result)


if __name__ == "__main__":
    unittest.main()
