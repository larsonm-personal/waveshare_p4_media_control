"""Resolve the USB client from the firmware's managed component checkout."""

try:
    from hardware.managed_components.espp__ota.python.espp_ota import (
        OtaClient,
        OtaError,
        UsbVendorTransport,
        frame,
        protocol,
    )
except ModuleNotFoundError as exc:
    if not (exc.name or "").startswith("hardware.managed_components"):
        raise
    raise ImportError(
        "Missing espp/ota client. Configure the OTA or release profile in ESP-IDF. "
        "See desktop/firmware/usb/README.md."
    ) from exc

__all__ = ["OtaClient", "OtaError", "UsbVendorTransport", "frame", "protocol"]
