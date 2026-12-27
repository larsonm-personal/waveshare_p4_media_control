"""Errors that can be shown to a person using the dial or Webmin."""


class Problem(Exception):
    """Messages suitable for display. Never pass raw exception text to clients."""


class RemoteChanged(Problem):
    """The equipment changed between the displayed key and dispatch."""


class Unauthorized(Problem):
    pass


class SettingsError(ValueError):
    pass
