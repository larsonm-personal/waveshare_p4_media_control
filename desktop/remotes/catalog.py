"""Read checked handset profiles for offline tools. No device clients."""

import base64
import json
import subprocess
import sys
from pathlib import Path

from .artwork import prepare_artwork

ROOT = Path(__file__).resolve().parents[2]
PROFILES = ROOT / "modules" / "image_remote" / "profiles"


def validate(checker: Path, data: bytes, *options: str) -> dict:
    """Let the native profile reader handle JSONC, actions and polygon validation."""
    result = subprocess.run(
        [checker, *options],
        input=data,
        capture_output=True,
        check=False,
        creationflags=subprocess.CREATE_NO_WINDOW if sys.platform == "win32" else 0,
    )
    if result.returncode:
        raise ValueError(result.stderr.decode(errors="replace").strip() or "Remote reader failed")
    return json.loads(result.stdout)


def picture(data: bytes) -> str:
    return "data:image/svg+xml;base64," + base64.b64encode(data).decode("ascii")


def illustrated(checker: Path, file: Path, *, variants=False) -> dict:
    profile = validate(checker, file.read_bytes())
    if profile["id"] != file.parent.name:
        raise ValueError("The ID must match the folder name")
    meta = profile["image"]
    data = file.with_name(meta["file"]).read_bytes()
    filtered, svg = prepare_artwork(profile, data, hide_app_buttons=variants)
    if filtered is not profile:
        profile["without_apps"] = {**filtered, "picture": picture(svg)}
    profile["picture"] = picture(data)
    return profile


def load(checker: Path, folder: Path) -> list[dict]:
    profiles = []
    for file in sorted(folder.glob("*/profile.jsonc")):
        try:
            profiles.append(illustrated(checker, file))
        except (ValueError, KeyError) as error:
            raise ValueError(f"{file.parent.name}: {error}") from error
    if not profiles:
        raise ValueError(f"No profiles under {folder}")
    return profiles


def preview(profiles: list[dict], out: Path) -> None:
    here = Path(__file__).parent
    page = (here / "preview.html").read_text(encoding="ascii")
    script = "\n".join((here / name).read_text(encoding="ascii") for name in ("face.js", "preview.js"))
    # No user markup or code in the page. Even </script> remains a literal caption.
    payload = json.dumps(profiles, ensure_ascii=True, separators=(",", ":")).replace("<", "\\u003c")
    page = page.replace(
        '<script src="preview.js"></script>',
        f'<script type="application/json" id="profiles">{payload}</script>\n<script>{script}</script>',
    )
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(page, encoding="ascii")
