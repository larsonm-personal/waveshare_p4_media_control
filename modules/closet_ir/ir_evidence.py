"""Review human-observed outcomes only. No sender, credential or binding access."""

from . import ir_trial


def evidence(action, requested, before, after, closed, guarded):
    if (
        action is None
        and requested is None
        and before is None
        and after is None
        and not closed
        and not guarded
    ):
        return None
    if not action or not isinstance(before, str) or not before or not isinstance(after, str) or not after:
        raise ValueError("Specify --avr, --before and --after for a main-zone comparison")
    if not closed:
        raise ValueError(
            "Use --doors-closed only after checking optical reach. Otherwise record an ordinary result"
        )
    if action == "input":
        for value in (requested, before, after):
            if (
                not isinstance(value, str)
                or not value
                or not value.isprintable()
                or len(value) > 64
                or value.strip() != value
                or value.casefold() in {"on", "off", "standby", "unknown", "unavailable", "n/a", "-", "?"}
            ):
                raise ValueError("Use --input and the exact observed source IDs")
        goal = requested
    else:
        if action not in ("on", "standby") or requested is not None or before not in ("on", "standby"):
            raise ValueError("Compare power using on and standby only")
        if not guarded:
            raise ValueError("For power, record --outlets-off only if both outlets passed the timed check")
        goal = action
    if after != goal:
        raise ValueError(
            "The observed state differs from the goal. Record the actual outcome without comparison flags"
        )
    return {
        "action": action,
        "target": goal,
        "before": before,
        "after": after,
        "doors_closed": closed,
        "outlets_off": guarded,
    }


def checked(row):
    observation = row.get("evidence")
    if not isinstance(observation, dict):
        return None
    try:
        action = observation["action"]
        candidate = evidence(
            action,
            observation["target"] if action == "input" else None,
            observation["before"],
            observation["after"],
            observation["doors_closed"] is True,
            observation["outlets_off"] is True,
        )
    except (KeyError, ValueError):
        return None
    return candidate if candidate == observation else None


def assess(numbers, library, history):
    """Compare two explicitly selected attempts. A plan or IR echo proves nothing."""
    if len(numbers) not in (1, 2) or len(set(numbers)) != len(numbers):
        raise ValueError("Choose one or two distinct trial numbers")
    indexed = {r["id"]: r for r in history}
    try:
        chosen = [indexed[n] for n in numbers]
    except KeyError as err:
        raise ValueError(f"Unknown trial {err.args[0]}") from None
    first = chosen[0]
    command = first["command"]

    def report(status, reason):
        return {
            "trials": numbers,
            "name": command["name"],
            "readings": [{"trial": row["id"], **check} for row in chosen if (check := checked(row))],
            "status": status,
            "reason": reason,
            "automatic": False,
        }

    if any(not ir_trial.same_setup(first, r) or r["command"] != command for r in chosen):
        return report("unverified", "Choose the same command, appliance, remote mode and blaster")
    if any(
        not r["attempted_utc"] or r["state"] != "worked" or not (r["observation"] or "").strip()
        for r in chosen
    ):
        return report("unverified", "Each attempt needs an independent successful observation")
    try:
        current, _ = ir_trial.candidate(command["name"], library)
    except (OSError, ValueError, KeyError):
        return report("unverified", "Could not check the current command")
    if current != command:
        return report("unverified", "The saved command or its origin changed")
    reference = checked(first)
    for row in ir_trial.related_attempts(history, chosen):
        # A pending or failed attempt also invalidates an alias of the exact
        # same waveform. Never count another name as positive evidence.
        if row["state"] != "worked" or not (row["observation"] or "").strip():
            return report(
                "unverified", f"Trial {row['id']} has no confirmed success since the selected checks"
            )
        observed = checked(row)
        if (
            observed
            and reference
            and (observed["action"], observed["target"]) != (reference["action"], reference["target"])
        ):
            return report("unverified", f"Trial {row['id']} describes another effect")
    if len(chosen) == 1:
        return report("manual-only", "One observation cannot establish repeat behavior")
    left, right = map(checked, chosen)
    if left is None or right is None:
        return report(
            "manual-only", "Only discrete main-zone actions with both states recorded can be compared"
        )
    if (left["action"], left["target"]) != (right["action"], right["target"]):
        return report("unverified", "The attempts describe different actions or targets")

    def started_at_goal(result):
        return result["before"].casefold() == result["target"].casefold()

    if started_at_goal(left) == started_at_goal(right):
        return report("manual-only", "Check once from the target and once from a different state")
    return report(
        "observed-pair",
        "Both starting states reached the intended result. Review the physical setup before use",
    )
