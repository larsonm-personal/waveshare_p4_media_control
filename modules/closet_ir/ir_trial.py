"""Prepare, try once and review a named IR button. Only test --transmit uses the network."""

import argparse
import asyncio
import hashlib
import json
import sqlite3
from contextlib import closing
from pathlib import Path

from . import ir_library, waveform

DEFAULT_JOURNAL = Path(__file__).with_name("trials.local.sqlite3")
OUTCOMES = ("worked", "wrong-effect", "no-response", "unsure")


def earlier_attempt(other, trial):
    # Old journals have only second-resolution timestamps. An unresolved
    # tie cannot tell us that the successful attempt superseded the failure.
    if other.get("attempt_order") and trial.get("attempt_order"):
        return other["attempt_order"] < trial["attempt_order"]
    return other["attempted_utc"] < trial["attempted_utc"]


def same_setup(first, other):
    return all(first[key] == other[key] for key in ("target", "mode", "node"))


def related_attempts(history, chosen):
    """Later or tied attempts on the same setup, including exact signal aliases."""
    first = chosen[0]
    command = first["command"]
    selected = {row["id"] for row in chosen}
    for row in history:
        if not row["attempted_utc"] or row["id"] in selected or not same_setup(first, row):
            continue
        other = row["command"]
        if other["name"] != command["name"] and other["sha256"] != command["sha256"]:
            continue
        if not all(earlier_attempt(row, prior) for prior in chosen):
            yield row


def candidate(name, library):
    """Compare the exact frame the proxy receives, including its carrier."""
    entry = ir_library.entry(name, library)
    signal = waveform.checked_signal(entry)
    payload = json.dumps(signal, sort_keys=True, separators=(",", ":")).encode()
    details = waveform.preview(signal, name=name, sha256=hashlib.sha256(payload).hexdigest())
    if "origin" in entry:
        origin = entry["origin"]
        details["origin"] = {
            k: origin[k]
            for k in ("database", "revision", "license", "profile", "button", "status", "aliases")
            if k in origin
        }
    return details, signal


def journal(path):
    db = sqlite3.connect(path)
    db.row_factory = sqlite3.Row
    db.execute("""CREATE TABLE IF NOT EXISTS trials (
        id INTEGER PRIMARY KEY, plan TEXT NOT NULL,
        state TEXT NOT NULL DEFAULT 'prepared', observation TEXT,
        created_utc TEXT DEFAULT CURRENT_TIMESTAMP, attempted_utc TEXT, attempt_order INTEGER,
        updated_utc TEXT DEFAULT CURRENT_TIMESTAMP)""")
    return db


def unpack(row):
    fields = dict(row)
    plan = json.loads(fields.pop("plan"))
    return {**fields, **plan}


def history(path=DEFAULT_JOURNAL):
    if not path.exists():
        return []
    with closing(sqlite3.connect(path.resolve().as_uri() + "?mode=ro", uri=True)) as db:
        db.row_factory = sqlite3.Row
        return [unpack(row) for row in db.execute("SELECT * FROM trials ORDER BY id DESC")]


def lookup(db, number):
    row = db.execute("SELECT * FROM trials WHERE id = ?", (number,)).fetchone()
    if not row:
        raise ValueError(f"Unknown trial {number}")
    return unpack(row)


def prepare(db, name, library, *, target, mode, expect, check, node):
    fields = {"target": target, "mode": mode, "expect": expect, "check": check, "node": node}
    if any(not text.strip() for text in fields.values()):
        raise ValueError("Specify the target, remote mode, expected effect, check and node")
    details, _ = candidate(name, library)
    plan = json.dumps({**fields, "command": details})
    with db:
        number = db.execute("INSERT INTO trials(plan) VALUES (?)", (plan,)).lastrowid
    return lookup(db, number)


def transition(db, number, before, after, observation=None, *, evidence=None):
    # Only one competing test or cancellation can consume a prepared trial.
    with db:
        changed = db.execute(
            """UPDATE trials SET state = ?, observation = ?,
            attempted_utc = CASE WHEN ? = 'attempted' THEN CURRENT_TIMESTAMP ELSE attempted_utc END,
            updated_utc = CURRENT_TIMESTAMP WHERE id = ? AND state = ?""",
            (after, observation, after, number, before),
        )
        if changed.rowcount != 1:
            raise ValueError(f"Trial {number} is not {before}. Check the journal.")
        if evidence is not None:
            if (before, after) != ("attempted", "worked"):
                raise ValueError("Only a successful observation can supply a before and after comparison")
            # Keep the exact plan and the optional structured observation in
            # the same journal row. Roll back the outcome if either write fails.
            plan = json.loads(db.execute("SELECT plan FROM trials WHERE id=?", (number,)).fetchone()[0])
            plan["evidence"] = evidence
            db.execute("UPDATE trials SET plan=? WHERE id=?", (json.dumps(plan), number))
        if after == "attempted":
            # The claim above holds the write lock. Number attempts in that same
            # transaction, even when plans are tried out of order in one second.
            if not any(col["name"] == "attempt_order" for col in db.execute("PRAGMA table_info(trials)")):
                db.execute("ALTER TABLE trials ADD COLUMN attempt_order INTEGER")
            db.execute(
                """UPDATE trials SET attempt_order =
                (SELECT COALESCE(MAX(attempt_order), 0) + 1 FROM trials) WHERE id = ?""",
                (number,),
            )
    return lookup(db, number)


async def test_once(db, number, library, *, send=None, host=None):
    trial = lookup(db, number)
    if trial["state"] != "prepared":
        raise ValueError(f"Trial {number} is {trial['state']}. No further sends.")
    details, signal = candidate(trial["command"]["name"], library)
    if details != trial["command"]:
        raise ValueError("The saved command or its source changed. Prepare a new trial.")
    if send is None:
        return {**trial, "status": "preview only"}

    print(json.dumps(trial, indent=2), flush=True)
    # Claim the attempt before connecting. A timeout or restart cannot replay it.
    attempted = transition(db, number, "prepared", "attempted")
    await send(signal, host, trial["node"])
    return {**attempted, "status": "Submitted. Check the appliance and record the result."}


def parse_args(argv, default_node):
    cli = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    cli.add_argument("--journal", type=Path, default=DEFAULT_JOURNAL)
    cli.add_argument("--library", type=Path, default=ir_library.DEFAULT_PATH)
    actions = cli.add_subparsers(dest="action", required=True)
    plan = actions.add_parser("prepare", help="Save one proposed test offline")
    plan.add_argument("name", help="Local button, for example panasonic.info")
    plan.add_argument("--target", required=True, help="Physical appliance")
    plan.add_argument("--mode", required=True, help="Remote mode or ID")
    plan.add_argument("--expect", required=True, help="Expected change")
    plan.add_argument("--check", required=True, help="How to observe the effect independently")
    plan.add_argument("--expected-name", default=default_node)
    test = actions.add_parser("test", allow_abbrev=False, help="Preview one prepared trial")
    test.add_argument("--host", help="Override the ESPHome host address")
    test.add_argument("--transmit", action="store_true", help="Consume this trial and send one frame")
    cancel = actions.add_parser("cancel", help="Withdraw a prepared test")
    record = actions.add_parser(
        "record", allow_abbrev=False, help="Record the observed outcome without sending"
    )
    for cmd in (test, cancel, record):
        cmd.add_argument("number", type=int)
    record.add_argument("outcome", choices=OUTCOMES)
    record.add_argument("observation", help="What you saw on the appliance")
    record.add_argument(
        "--avr", choices=("on", "standby", "input"), help="Optional discrete main-zone action"
    )
    record.add_argument("--input", help="Exact target input for a discrete source selection")
    record.add_argument("--before", help="Observed initial main-zone power or input")
    record.add_argument("--after", help="Observed final main-zone power or input")
    record.add_argument(
        "--doors-closed", action="store_true", help="The closed-door test reached the appliance"
    )
    record.add_argument(
        "--outlets-off",
        action="store_true",
        help="Both protected outlets were confirmed off after the required delay",
    )
    assess = actions.add_parser(
        "assess", allow_abbrev=False, help="Review one observation or compare two, without sending"
    )
    assess.add_argument("numbers", nargs="+", type=int)
    actions.add_parser("list", help="Review trials offline, newest first")
    return cli.parse_args(argv)


def main(argv=None):
    from .cli import DEFAULT_NODE, send_once

    args = parse_args(argv, DEFAULT_NODE)
    if args.action == "list":
        return history(args.journal)
    if args.action == "assess":
        from .ir_evidence import assess

        return assess(args.numbers, args.library, history(args.journal))
    with closing(journal(args.journal)) as db:
        if args.action == "prepare":
            return prepare(
                db,
                args.name,
                args.library,
                target=args.target,
                mode=args.mode,
                expect=args.expect,
                check=args.check,
                node=args.expected_name,
            )
        if args.action == "cancel":
            return transition(db, args.number, "prepared", "cancelled")
        if args.action == "record":
            if not args.observation.strip():
                raise ValueError("Describe what you observed")
            from .ir_evidence import evidence

            details = evidence(
                args.avr, args.input, args.before, args.after, args.doors_closed, args.outlets_off
            )
            return transition(db, args.number, "attempted", args.outcome, args.observation, evidence=details)
        return asyncio.run(
            test_once(
                db, args.number, args.library, send=send_once if args.transmit else None, host=args.host
            )
        )


if __name__ == "__main__":
    try:
        print(json.dumps(main(), indent=2))
    except TimeoutError:
        raise SystemExit("ESPHome timeout. Check the appliance and journal before another trial.") from None
    except (OSError, ValueError, RuntimeError, sqlite3.Error) as error:
        raise SystemExit(str(error)) from None
