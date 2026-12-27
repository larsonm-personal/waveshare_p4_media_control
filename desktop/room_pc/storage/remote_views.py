"""Last view of each handset. Keep navigation state separate from room settings."""

import json

from .profile import save


def valid_view(view):
    return (
        isinstance(view, dict)
        and set(view) == {"scale", "x", "y"}
        and all(type(value) in (int, float) for value in view.values())
        and 1 <= view["scale"] <= 2
        and 0 <= view["x"] <= 1
        and 0 <= view["y"] <= 1
    )


def identity(role, choice):
    return f"{role}/{choice['profile']}@{choice['revision']}"


class RemoteViews:
    def __init__(self, directory):
        self.file = directory / "remote-views.local.json"
        try:
            records = json.loads(self.file.read_bytes())
        except (OSError, ValueError):
            records = {}
        self.saved = (
            {key: view for key, view in records.items() if valid_view(view)}
            if isinstance(records, dict)
            else {}
        )

    def selected(self, choices):
        return {
            role: view for role, choice in choices.items() if (view := self.saved.get(identity(role, choice)))
        }

    def remember(self, role, choice, view):
        key = identity(role, choice)
        if self.saved.get(key) == view:
            return
        self.saved[key] = view
        save(self.file, (json.dumps(self.saved, indent=2) + "\n").encode())
