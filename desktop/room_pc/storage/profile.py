"""Room configuration and simulated nonvolatile storage."""

import json
import tempfile
from pathlib import Path

from ..paths import ROOT
from .credentials import dpapi

NVS_SIZE = 0x14000


def save(path, data):
    with tempfile.TemporaryDirectory(dir=path.parent) as tmp:
        staged = Path(tmp) / path.name
        staged.write_bytes(data)
        staged.replace(path)


class Profile:
    def __init__(self, directory, usb=None):
        self.directory = directory
        self.usb = usb if usb is not None else directory / "pc_usb"
        self.drive = None
        directory.mkdir(parents=True, exist_ok=True)
        self.file = directory / "room.local.json"
        self.nvs = directory / "p4.local.bin"
        self.admin = directory / "webmin.local.json"
        if not self.file.exists():
            save(self.file, b"{}\n")
        self.data = json.loads(self.file.read_bytes())
        defaults = json.loads((ROOT / "src/defaults/room.json").read_bytes())
        self.use_roles(defaults)

    def use_roles(self, settings):
        self.roles = {
            role: info["label"]
            for role, info in settings.get("switches", {}).items()
            if info.get("via") == "home_assistant"
        }

    def set(self, section, value):
        self.update_private({section: value}, from_menu=True)

    def update_private(self, changes, *, from_menu=False):
        if json.loads(self.file.read_bytes()) != self.data:
            raise ValueError("Reload connection settings before saving.")
        if from_menu and self.drive:
            if "home_assistant" in changes:
                self.drive.write("home_assistant", changes["home_assistant"])
            receiver = self.data.get("denon")
            replacing = receiver and "denon" in changes and changes["denon"] != receiver
            if replacing and self.drive.settings["volume_ceiling_db"] is not None:
                # Clear the old receiver's permission before storing a replacement or forgetting it.
                self.drive.write("volume_ceiling_db", None)
        updated = {**self.data, **changes}
        save(self.file, (json.dumps(updated, indent=2) + "\n").encode())
        self.data = updated

    def suggestions(self):
        local = ROOT / "config.local.json"
        if not local.exists():
            return {}
        doc = json.loads(local.read_text("utf-8-sig"))
        item = doc.get("denon", {})
        return {key: item.get(key, "") for key in ("host", "model")}

    def public(self):
        denon = self.data.get("denon", {})
        lg = self.data.get("tv", {})
        ha = self.data.get("home_assistant", {})
        shield = self.data.get("shield", {})
        return {
            "denon": {k: denon.get(k, "") for k in ("host", "model")} if denon else self.suggestions(),
            "verified": bool(denon),
            "folder": str(self.usb),
            "shield": {"host": shield.get("host", ""), "paired": bool(shield)},
            "tv": {"host": lg.get("host", ""), "model": lg.get("model", ""), "paired": bool(lg)},
            "ha": {
                "origin": ha.get("origin", self.data.get("ha_suggestion", "")),
                "switches": ha.get("switches", {}),
                "enrolled": bool(ha),
                "roles": self.roles,
            },
            "password": self.admin.exists(),
        }

    def load_nvs(self):
        if not self.nvs.exists():
            return b""
        data = dpapi(self.nvs.read_bytes(), "p4/nvs", open_record=True)
        if len(data) != NVS_SIZE:
            raise ValueError("Unexpected virtual storage size.")
        return data

    def save_nvs(self, data):
        if len(data) != NVS_SIZE:
            raise ValueError("Unexpected virtual storage size.")
        save(self.nvs, dpapi(data, "p4/nvs"))
