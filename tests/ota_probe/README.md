# Firmware update checks

The puck's production writer and signed boot path now cover the former
standalone C++ probe. Run these from the repository root.

- `cargo test --manifest-path rust/Cargo.toml --locked -p puck-update --test update`
  checks exact lengths, prefix validation, interruption after 4096 bytes,
  concurrent writers, retry, framing, local approval and slot selection.
- `desktop/firmware/build.ps1 -Ota -Check` builds the signed test image
  for ESP-EMU. [Flash and TLS cases](../../desktop/firmware/tests/updates/check_ota.mjs)
  exercise the real partitions, interrupted uploads, reboot, rollback and
  confirmation. [USB host checks](../../desktop/firmware/tests/check_usb.py)
  use the pinned external host protocol against the same Rust firmware.

Keep test keys and these images off physical boards. Emulator checks do not
test a cable, host drivers, VBUS detection or a physical flash part.
