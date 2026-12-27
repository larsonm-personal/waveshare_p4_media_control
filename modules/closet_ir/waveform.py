"""A single IR frame. No device, file or catalog access."""


def checked_signal(signal):
    """Check the one-frame format used by ESPHome IR proxy and ir_replay."""
    if not isinstance(signal, dict):
        raise ValueError("Invalid command entry")
    carrier = signal.get("carrier_hz")
    if type(carrier) is not int or not 20000 <= carrier <= 60000:
        raise ValueError("Expected a carrier from 20000 to 60000 Hz")
    timings = signal.get("timings_us")
    if not isinstance(timings, list) or not 3 <= len(timings) <= 7168:
        raise ValueError("Invalid timing count")
    for i, t in enumerate(timings):
        if type(t) is not int or not 0 < abs(t) <= 100000 or (t > 0) != (i % 2 == 0):
            raise ValueError("Expected alternating positive marks and negative spaces")
    # Receiver captures may include the terminal idle interval.
    if timings[-1] < 0:
        timings = timings[:-1]
    if sum(map(abs, timings)) > 1000000:
        raise ValueError("Capture longer than one second. Learn a short button press.")
    return {"carrier_hz": carrier, "timings_us": timings}


def checked_capture(frame, boot_id, capture_id, carrier_hz):
    """A capture ID is meaningful only within the boot that produced it."""
    if "error" in frame:
        raise ValueError(frame["error"])
    if frame["boot"] != boot_id or frame["id"] != capture_id:
        raise ValueError("Boot or capture ID changed. Check history again.")
    if frame["length"] != len(frame["timings_us"]):
        raise ValueError("Incomplete capture")
    return checked_signal({"carrier_hz": carrier_hz, "timings_us": frame["timings_us"]})


def preview(signal, **source):
    """Describe the exact frame the transmitter would receive."""
    frame = checked_signal(signal)
    return {**source, "carrier_hz": frame["carrier_hz"], "timing_count": len(frame["timings_us"])}
