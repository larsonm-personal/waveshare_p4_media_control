"""Inspect handset sources or propose named emitter assignments, entirely offline."""

from pathlib import Path

from modules.closet_ir import ir_button, ir_pack

from . import catalog, pack
from .artwork import DEFAULT_HIDE_TAGS, prepare_artwork


def candidates(profile, get_catalog):
    """Resolve exact labels, including any per-button profile override."""
    for key in profile["buttons"]:
        if "ir" not in key:
            continue
        source = {**profile["ir"], **key["ir"]}
        uncertainty = source.pop("uncertainty", None)
        try:
            signal, detail = ir_button.resolve(source, get_catalog)
        except (KeyError, ValueError) as error:
            raise ValueError(f"{profile['id']}.{key['id']}: {error}") from error
        yield key["id"], source, signal, {**detail, "uncertainty": uncertainty, "allowed": key["ir_allowed"]}


def check(profiles: list[dict], archive: Path) -> None:
    with ir_button.layout_catalog(archive) as get_catalog:
        for profile in profiles:
            for key, source, _, detail in candidates(profile, get_catalog):
                origin = source["profile"] + " / " + source["button"]
                aliases = ", ".join(detail["aliases"])
                note = detail["status"] + (f" ({aliases})" if aliases else "")
                if not detail["allowed"]:
                    note += " / reference only"
                if detail["uncertainty"]:
                    note += " / tentative match - " + detail["uncertainty"]
                print(f"{profile['id']}.{key} -> {origin} [{note}]")


def match(profile, selected, get_catalog):
    """Require one unambiguous, current, observed trial per requested command."""
    if len({(t["node"], t["target"], t["mode"]) for t, _ in selected.values()}) != 1:
        raise ValueError("Choose trials for one emitter, target and remote mode")
    devices = {name.split(".", 1)[0] for name in selected}
    if len(devices) != 1:
        raise ValueError("Choose commands for one emitter device")
    available = list(candidates(profile, get_catalog))
    commands = {}
    for name, (trial, frame) in selected.items():
        matches = [
            (key, detail["allowed"])
            for key, source, signal, detail in available
            if signal == frame and ir_pack.same_source(source, trial["command"])
        ]
        if len(matches) != 1 or matches[0][0] in commands:
            raise ValueError(f"{name}: expected one unused button with this exact catalog source and frame")
        key, allowed = matches[0]
        if not allowed:
            raise ValueError(f"{key}: catalog reference only. This action does not allow IR.")
        commands[key] = name.split(".", 1)[1]
    return devices.pop(), commands


def propose(checker, profiles, room, role, destination, mode, selected, archive):
    """Preview one room entry without changing saved settings or learned assignments."""
    choices = catalog.validate(checker, room.read_bytes(), "--room")
    if role not in choices:
        raise ValueError(f"Select a {role} handset in the room first")
    choice = choices[role]
    if not destination.startswith("infrared."):
        raise ValueError("Use the infrared.* entity assigned to the exported emitter file")
    profile, svg = pack.read_selection(checker, profiles, role, choice, preview=True)
    profile, _ = prepare_artwork(profile, svg, hide_tags=choice.get("hide_tags", DEFAULT_HIDE_TAGS))
    with ir_button.layout_catalog(archive) as get_catalog:
        device, commands = match(profile, selected, get_catalog)
    current = choice.get("ir")
    if current:
        if (current["destination"], current["device"]) != (destination, device):
            raise ValueError("The selected emitter differs from the room assignment")
        for key, name in current["commands"].items():
            if key in commands and commands[key] != name:
                raise ValueError(f"{key} already has a different learned command")
            commands[key] = name
    proposal = {
        **choice,
        "mode": mode,
        "ir": {"destination": destination, "device": device, "commands": commands},
    }
    pack.selected(checker, profiles, role, proposal)
    return {role: proposal}
