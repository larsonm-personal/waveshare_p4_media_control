# Project guidance

## Pre-release changes

This project is pre-release. Prefer a clear design over backward compatibility. Change import paths, file names, interfaces and formats when it improves the code. Update all in-repo callers, tests, build scripts and documentation together. Skip compatibility aliases, forwarding modules and migration code unless the user asks for them. Preserve local settings, credentials and user data.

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
