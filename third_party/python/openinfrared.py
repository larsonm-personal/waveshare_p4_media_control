"""Download the selected IR database only on request. Always verify offline copies."""

import hashlib
import json
from pathlib import Path
from tempfile import gettempdir
from urllib.request import urlopen

CATALOG = Path(__file__).resolve().parents[1] / "versions.json"
PIN = json.loads(CATALOG.read_text(encoding="ascii"))["github"]["openinfrared"]
REVISION = PIN["ref"]
SHA256 = PIN["sha256"]
URL = f"https://codeload.github.com/{PIN['repo']}/{PIN['archive']}/{REVISION}"
CACHE = Path(gettempdir()) / "media-puck-ir" / f"{REVISION}.zip"


def verified(data):
    if hashlib.sha256(data).hexdigest() != SHA256:
        raise ValueError("OpenInfrared archive does not match the pinned SHA-256")
    return data


def read_archive(path=CACHE):
    """Bind the revision to the exact bytes that passed verification."""
    if not path.is_file():
        raise ValueError("Missing OpenInfrared archive. Run the catalog fetch command first.")
    return verified(path.read_bytes()), REVISION


def fetch(path=CACHE):
    """Cache the pinned ZIP outside the source tree. Never unpack upstream paths."""
    if path.exists():
        verified(path.read_bytes())
        return
    with urlopen(URL, timeout=60) as response:
        data = verified(response.read())
    path.parent.mkdir(parents=True, exist_ok=True)
    temp = path.with_suffix(".zip.tmp")
    temp.write_bytes(data)
    temp.replace(path)
