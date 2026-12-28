# Project guidance

## Assume there is no PC

The puck must work in a household with no PC. First setup, pairing, saved settings, equipment control, scenes, Webmin and routine updates must work without a desktop program or a companion service. A phone can open Webmin on the puck. Keep Home Assistant for the configured HA devices. Independent controls must still work when HA is unavailable.

Develop the product in the P4 firmware. Use the same device clients in ESP-EMU and on the board. A development host can build, run tests, model peripherals, relay network bytes and simulate equipment. The firmware owns the protocols, credentials and decisions. Prove each path with the desktop equipment service disabled. Mark existing PC-assisted trials as prototypes until they pass that check. See [standalone room control](docs/design.md#standalone-room-control).

## Pre-release changes

Design for a clean install. There is no pre-release backward compatibility requirement, including for saved files, password formats, device credentials, APIs and import paths. Do not write importers, legacy readers, dual login paths, aliases, shims or migrations unless explicitly requested. Remove obsolete paths and update all callers, tests, examples, build scripts and docs together.

Leave the user's original files alone when switching to a new format. Use a fresh location if needed and explain any reset or re-pairing. Compatibility is never a reason to carry extra product code.

## ASCII only

Use only ASCII characters in Markdown and source files, including comments, UI strings, tests and scripts. No emoji, non-ASCII Unicode characters, em or en dashes, smart quotes or byte order marks. Use straight quotes, hyphens and three periods. Avoid escaped decorative symbols. Use ASCII numeric escapes when a test needs multibyte input.

## Backlog

Keep open items in `docs/backlog.md` and completed items in `docs/done.md`. Use one unique ID per top-level task. Keep nested steps and verification notes with their parent. After verifying a task, record the result and check its top-level box. Run `python tools/backlog.py` after adding or retiring items to move completed entries and refresh the open, done and total counts in both files. Verify with `python tools/backlog.py --check`.

## Git branches, commits and pushes

Leave branch creation, commits and pushes to the user by default.

- Work on the current branch. Never create a branch unless the user explicitly asks for that branch.
- Create or amend a commit only when the user explicitly requests that specific commit or amendment.
- Never push anything to GitHub or any other remote unless the user explicitly requests that push.

Each action requires its own explicit request. A request to implement changes or complete backlog items authorizes none of these Git actions.
