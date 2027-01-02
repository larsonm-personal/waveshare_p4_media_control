# USB uploader

[upload.py](upload.py) sends a signed application, displays the comparison from the puck and waits for approval on the dial. The Python client and frame parser come from the existing [espp/ota 1.6.0](https://github.com/esp-cpp/espp/tree/v1.6.0/components/ota/python) dependency. The [client loader](../../../third_party/python/espp_ota.py) verifies the SHA-256 of the upstream component ZIP in the ignored build cache. The tool reuses the [release checker](../../../hardware/release/verify.py) to inspect the file before opening a physical interface.

Run once in the repository root. Board setup and the OTA emulator check also prepare this cache. Changing firmware profiles leaves it intact.

```powershell
python -m third_party.python.espp_ota
```

## Offline check

From the repository root in the [IDF build environment](../../../hardware/README.md#build-without-connecting-a-device), build and run all update tests with `.\desktop\firmware\build.ps1 -Ota -Check`. To reuse the existing signed simulator build, run just the PC uploader check.

```powershell
python -B -m desktop.firmware.tests.check_usb $env:ESP_EMU_DIR .\hardware\build-ota\board-merged.bin
```

[../tests/check_usb.py](../tests/check_usb.py) drives the actual `OtaClient` through a virtual bulk link. [Node](../tests/usb_board.mjs) passes the raw requests to ESP-EMU. The [test firmware](../../../rust/app/product/src/trial/usb.rs) uses the UART FIFO for binary input and hex-encodes replies on the serial log. This replaces the USB cable and driver for the test. The P4 parses the frames, stages bytes and decides whether to boot. The test operates the touch model independently of the uploader.

Before starting ESP-EMU, the check compares the initial app in the merged image with `trial-1.0.0.bin`. If they differ, rebuild the OTA test set together. Each build generates a new signing key. Fast tests then feed the client missing and stale counts, damaged packets, duplicate acknowledgements and an early comparison. They also check valid replies split across reads and a comparison arriving together with the final acknowledgement.

The emulator test substitutes incorrect comparison fields and a duplicate comparison before checking the printed versions, build IDs and SHA-256. The test refuses a host boot confirmation, interrupts the second DATA frame one byte before completion after a confirmed flash write, retries from the beginning, approves one upload, cancels another, lets a prompt expire and loses a final reply. It reads back the running build after reboot. No USB driver, physical device or network connection is used during the test.

## Physical interface

**Pending board bring-up.** The [physical driver](../../../rust/app/product/src/device/usb/link.rs) uses the board's [USB configuration](../../../hardware/release/README.md#physical-usb-configuration). USB is disabled until IDs are assigned. The CLI uses the upstream `UsbVendorTransport`. The Windows test needs PyUSB, a working libusb backend, a bound driver and the observed VID, PID and serial number. No device is selected by default. Check those values during [FW-03](../../../docs/backlog.md#usb-recovery).

For the first bench check, record the current and proposed build IDs.
Check cancellation and prompt expiry before trying an approved upload.
Verify that the tool receives each rejection and the original app still
runs. Unplug once while progress is increasing and again on a separate
run as the comparison appears. In each case, leave the puck powered,
check that no install can be approved and record the running build.
Reconnect, reopen **USB tool** and verify the transfer starts from zero.
The puck allows two minutes to start and five seconds of inactivity
between incoming fragments. A host timeout can occur independently.
For the approved run, compare the tool's result with the dial after
reboot and reconnect using the same serial number. If the board logs
`USB final reply unconfirmed`, record whether the host stopped reading
or the cable was removed. The [completion wait](../../../modules/firmware_update/README.md#usb-receiver)
ends after five seconds at most. It does not reverse a selected boot slot.

After the endpoint is available, open **USB tool** on the puck. Supply a single signed board application. This example uses the observed USB IDs and the trusted public key in PowerShell variables.

```powershell
python -B -m desktop.firmware.usb.upload .\update.bin --vid $vid --pid $pid --serial $serial --public-key $public
```

- The optional public key adds a local signature check. The device always verifies the image before selecting a new slot. The physical command rejects simulator files.
- Before showing the prompt, the PC checks the product, board, profile, channel, source and pending verification state. It compares the byte count, SHA-256 and proposed build fields with the selected file. It validates the installed metadata and recomputes Update, Rebuild or Downgrade from the numeric versions. If a comparison is absent, duplicated or inconsistent, check the puck and cancel any pending review. A completed transfer leaves verification pending. The final USB reply can take up to 150 seconds, allowing for the two-minute local review and signature check.
- Progress counts bytes received. Even 100% still requires approval on the dial. The tool stops on an incorrect count or extra data after an acknowledgement. If it stops during FINISH, check the running build before retrying.
- **Install accepted** means the next boot slot was selected. Check the running build on the dial after restart. The host never marks a boot valid.
- If neither app starts, use the [separate serial package](../../../hardware/release/README.md#inspect-the-serial-package). The USB uploader needs a running application.
