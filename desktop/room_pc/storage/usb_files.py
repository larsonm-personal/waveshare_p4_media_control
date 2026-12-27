"""Windows directory with the firmware's USB file contract."""

import json
import stat
import subprocess
from functools import cache

from ..addresses import check_origin
from ..errors import Problem, SettingsError
from ..paths import ROOT
from .credentials import seal, token_entry
from .profile import save

USB_TOOL = ROOT / "build/Release/puck_usb.exe"
WHEEL = ("display", "pages", "scenes", "room")
ACCOUNT = "home_assistant.jsonc"
FORMS = {
    "wifi_password_entry.json": ROOT / "modules/wifi_settings/wifi_password_entry.template.json",
    "home_assistant_token_entry.json": ROOT
    / "modules/ha_enrollment/home_assistant_token_entry.template.json",
}


def convert(files, account, seed=None):
    # Never send secrets to the native helper or put them in drive documents.
    request = {
        "live": files,
        "account": {"origin": account.get("origin", ""), "switches": account.get("switches", {})},
    }
    if account.get("lighting_scenes"):
        request["account"]["lighting_scenes"] = account["lighting_scenes"]
    if seed is not None:
        request["seed"] = seed
    proc = subprocess.run(
        [USB_TOOL],
        check=False,
        input=json.dumps(request).encode(),
        capture_output=True,
        creationflags=subprocess.CREATE_NO_WINDOW,
        timeout=5,
    )
    if proc.returncode:
        raise SettingsError(
            "Check the wheel files together, including page links, scene IDs and switch roles."
        )
    result = json.loads(proc.stdout)
    if "invalid" in result:
        raise SettingsError("Check " + result["invalid"] + " and reload settings.")
    return result


@cache
def live_names():
    """Only read the firmware's public filenames, never arbitrary directory contents."""
    files = convert({}, {})["files"]
    return tuple(name for name in files if ".template." not in name)


def publish(path, content, locked=False):
    """Repair templates and undo the read-only bit when a template was copied to live."""
    if path.is_file():
        readonly = not (path.stat().st_mode & stat.S_IWRITE)
        if path.read_bytes() == content:
            if readonly != locked:
                path.chmod(stat.S_IREAD if locked else stat.S_IREAD | stat.S_IWRITE)
            return
        if readonly:
            path.chmod(stat.S_IREAD | stat.S_IWRITE)
    save(path, content)
    if locked:
        path.chmod(stat.S_IREAD)


def take_entries(directory):
    # As on eject, reset both entry files before validating any of the edits.
    entries = {}
    for name, template in FORMS.items():
        path = directory / name
        blank = template.read_bytes()
        entries[name] = path.read_bytes() if path.is_file() else blank
        publish(path, blank)
    for name, text in entries.items():
        try:
            doc = json.loads(text)
            limit = 1024 if name == "wifi_password_entry.json" else 2048
            if (
                len(text) > limit
                or doc.keys() != json.loads(FORMS[name].read_bytes()).keys()
                or type(doc["version"]) is not int
                or doc["version"] != 1
            ):
                raise ValueError
            entries[name] = doc
        except (ValueError, AttributeError):
            raise SettingsError("Invalid " + name + ". The entry forms have been cleared.") from None
    return entries["wifi_password_entry.json"]["wifi"], entries["home_assistant_token_entry.json"]["token"]


def private_updates(saved, account, wifi, token):
    """Bind passwords and tokens to their destinations in the user's private store."""
    updates = {}
    if (
        not isinstance(wifi, dict)
        or set(wifi) != {"ssid", "password"}
        or not all(isinstance(v, str) for v in wifi.values())
    ):
        raise SettingsError("Invalid Wi-Fi entry.")
    name, password = wifi["ssid"], wifi["password"]
    if name or password:
        if saved.get("wifi") and saved["wifi"] != name:
            raise SettingsError("The Wi-Fi entry must match the configured home network.")
        if password.startswith("sealed:"):
            raise SettingsError("Use a plain password for the first import.")
        password = password.removeprefix("plain:")
        if not (
            1 <= len(name.encode()) <= 32
            and 8 <= len(password.encode()) <= 63
            and name.isprintable()
            and password.isprintable()
        ):
            raise SettingsError("Check the Wi-Fi name and password.")
        updates.update(wifi=name, wifi_password=seal(password, "wifi/" + name))

    previous = saved.get("home_assistant", {})
    origin = account["origin"]
    token = token_entry(token)
    if not origin:
        if token:
            raise SettingsError("Set the server in home_assistant.jsonc before entering a token.")
        if previous:
            updates["home_assistant"] = {}
    else:
        if token:
            # New file-based enrollments use HTTPS. HTTP still requires explicit PC consent.
            try:
                server = check_origin(origin, None)
            except Problem as error:
                raise SettingsError(str(error)) from None
            if server != origin:
                raise SettingsError("Remove the trailing slash in home_assistant.jsonc.")
            protected = seal(token, "ha/" + origin)
        elif origin == previous.get("origin"):
            protected = previous["token"]
        else:
            raise SettingsError("Enter a new token for this server in home_assistant_token_entry.json.")
        current = {**account, "token": protected}
        if current != previous:
            updates["home_assistant"] = current
    return updates


class UsbFiles:
    def __init__(self, profile):
        self.directory = profile.usb
        self.directory.mkdir(parents=True, exist_ok=True)
        wifi, token = take_entries(self.directory)
        self.original = {}
        (self.directory / "pages/setup").mkdir(parents=True, exist_ok=True)
        for name in live_names():
            path = self.directory / name
            if path.exists():
                self.original[name] = path.read_bytes()
        source = {k: v.decode("utf-8-sig") for k, v in self.original.items()}

        # Seed a new drive once from the previous PC layout, never overlay an edit.
        seed = None
        if not source and not profile.data.get("usb_initialized"):
            previous = {k: profile.directory / (k + ".json") for k in WHEEL}
            if all(p.is_file() for p in previous.values()):
                old = {k: json.loads(p.read_bytes()) for k, p in previous.items()}
                seed = {**old.pop("room"), **old}

        result = convert(source, profile.data.get("home_assistant", {}), seed)
        self.settings = result["wheel"]
        self.routes = result["routes"]
        self.accessories = result["accessories"]
        self.lighting = result["lighting"]
        self.account = result["account"]
        changes = private_updates(profile.data, self.account, wifi, token)
        self.rendered = result["files"]
        for name, text in self.rendered.items():
            path = self.directory / name
            if ".template." in name:
                publish(path, text.encode(), locked=True)
            elif name not in self.original:
                self.original[name] = text.encode()
                publish(path, self.original[name])
            elif not path.stat().st_mode & stat.S_IWRITE:
                path.chmod(stat.S_IREAD | stat.S_IWRITE)
        if result["refresh_roles"]:
            self.write("home_assistant", self.account)
        if not profile.data.get("usb_initialized"):
            changes["usb_initialized"] = True
        if changes:
            profile.update_private(changes)
        profile.use_roles(self.settings)
        profile.drive = self

    def write(self, section, value):
        """Update only the edited section. Preserve manual edits until a reload."""
        if section == "home_assistant":
            result = convert({}, value, self.settings)
            names = [ACCOUNT]
        else:
            result = convert({}, self.account, {**self.settings, section: value})
            if section == "pages":
                # Compare canonical output so unchanged pages keep handwritten comments.
                names = [
                    name
                    for name in live_names()
                    if name.startswith("pages/")
                    and not name.startswith("pages/setup/")
                    and result["files"][name] != self.rendered[name]
                ]
            else:
                names = [
                    "room.jsonc"
                    if section in ("volume_ceiling_db", "remotes", "roku_ir")
                    else section + ".jsonc"
                ]

        self._save(result, names)

    def write_remotes(self, selected):
        """Validate the complete edit and keep comments on untouched files."""
        display = {**self.settings["display"], "remote_min_button_px": selected["remote_min_button_px"]}
        wheel = {**self.settings, "remotes": selected["remotes"], "display": display}
        if selected["roku_ir"] is None:
            wheel.pop("roku_ir", None)
        else:
            wheel["roku_ir"] = selected["roku_ir"]
        result = convert({}, self.account, wheel)
        names = [
            name for name in ("room.jsonc", "display.jsonc") if result["files"][name] != self.rendered[name]
        ]
        self._save(result, names)

    def _save(self, result, names):
        # Check the entire edit before replacing the first file.
        for name in names:
            path = self.directory / name
            if not path.is_file() or path.read_bytes() != self.original[name]:
                raise SettingsError(f"{name} changed on disk. Reload settings before saving.")
        saved = {}
        try:
            for name in names:
                body = result["files"][name].encode()
                publish(self.directory / name, body)
                saved[name] = body
        except OSError:
            for name in saved:
                publish(self.directory / name, self.original[name])
            raise
        self.original.update(saved)
        # The dial writer does not own setup pages. Keep their last loaded values.
        self.rendered.update((name, result["files"][name]) for name in saved)
        self.settings, self.account = result["wheel"], result["account"]
        self.routes = result["routes"]
