# P4 firmware update experiment

This is a disposable **ESP-EMU only** application. It writes copies of itself to virtual flash, uses the public test certificates that ship with ESP-IDF, and deliberately resets before confirming some boots. Keep it off physical boards and out of release packages. It has its own project name and dependency manifest. It shares the [puck partition table](../../hardware/partitions.csv) and [emulator boot function](../../desktop/firmware/shared/boot.mjs).

## Run

Use an activated ESP-IDF 6.1 environment, Node and the ESP-EMU 1.5.0 WASM directory from [the board simulator instructions](../../desktop/firmware/README.md#build-and-check). The first build uses the component registry. Run from the repo root in PowerShell.

```powershell
Push-Location tests/ota_probe
try {
    idf.py build
    if ($LASTEXITCODE) { throw 'Probe build failed' }
    Push-Location build
    try {
        python -m esptool --chip esp32p4 merge-bin -o merged.bin '@flash_args'
        if ($LASTEXITCODE) { throw 'Image merge failed' }
    } finally { Pop-Location }
    node check.mjs $env:ESP_EMU_DIR build/merged.bin
    if ($LASTEXITCODE) { throw 'Emulator check failed' }
} finally { Pop-Location }
```

The [runner](check.mjs) boots from ROM and resets the same virtual flash between steps. Each invocation starts with a fresh image. There are no PC sockets, USB calls to a physical device or changes to the standard board build.

## What to look for

- [probe.cpp](main/probe.cpp) checks the engine with an oversize request, competing writers, a split descriptor, receive overflow, a truncated image and a reset after 4 KiB. It then checks that an unconfirmed upgrade rolls back and a confirmed one survives reset.
- The framed test runs real `OtaService` requests and replies in memory. The USB vendor class is a build compatibility check. The test never attaches a peripheral or tests Windows drivers.
- The `l` case records a specific behavior of 1.6.0. A complete valid image with a declared size 16 bytes too high passes `finish()`. If a future version rejects that mismatch, review the observation and update this check.
- [loopback.cpp](main/loopback.cpp) binds an HTTPS server to `lo0` inside the chip. It checks a test marker and a known image length, then streams the active image through the ESP-IDF HTTP client. This tests transport and slot selection. Web login, firmware signing and physical consent belong to the [proposed product workflow](../../docs/firmware-updates.md).
