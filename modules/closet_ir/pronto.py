"""Convert one modulated, non-repeating Pronto Hex sequence to a short IR press."""

import re

# The second Pronto word counts units of this period per carrier cycle.
TICK_US = 0.241246


def decode(text: str) -> dict:
    """Return Hz and signed microseconds. The last space is an idle gap."""
    if not isinstance(text, str):
        raise ValueError("Expected Pronto Hex text")
    words = text.split()
    if len(words) < 4 or any(not re.fullmatch("[0-9A-Fa-f]{4}", word) for word in words):
        raise ValueError("Invalid Pronto Hex words")
    mode, divisor, pairs, repeats, *cycles = (int(word, 16) for word in words)
    if mode or not divisor or not pairs or repeats:
        raise ValueError("Expected one modulated Pronto sequence without a repeat section")
    if len(cycles) != pairs * 2 or not all(cycles):
        raise ValueError("Invalid Pronto pair count or duration")
    period = divisor * TICK_US
    durations = [round(n * period) * (-1 if i % 2 else 1) for i, n in enumerate(cycles[:-1])]
    return {"carrier_hz": round(1_000_000 / period), "timings_us": durations}
