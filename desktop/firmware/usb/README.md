# USB uploader

[upload.py](upload.py) sends a signed application, displays the comparison from the puck and waits for approval on the dial. The Python client and frame parser come from the existing [espp/ota 1.6.0](https://github.com/esp-cpp/espp/tree/v1.6.0/components/ota/python) dependency. The IDF Component Manager supplies the MIT-licensed source under `hardware/managed_components`. The tool reuses the [release checker](../../../hardware/release/verify.py) to inspect the file before opening a physical interface.

The [client loader](../../../third_party/python/espp_ota.py) uses the same checkout as the firmware. Switching to a profile without OTA can remove that checkout. If the uploader reports a missing client, restore it in the IDF environment from the repository root. This step keeps the existing test images.

```powershell
Push-Location hardware
try {
    idf.py -B build-ota -D PUCK_OTA_DEMO=ON -D PUCK_OTA_VERSION=1.1.0 reconfigure
} finally {
    Pop-Location
}
```

## Offline check

From the repository root in the [IDF build environment](../../../hardware/README.md#build-without-connecting-a-device), build and run all update tests with `.\desktop\firmware\build.ps1 -Ota -Check`. To reuse the existing signed simulator build, run just the PC uploader check.

```powershell
python -B -m desktop.firmware.tests.check_usb $env:ESP_EMU_DIR .\hardware\build-ota\board-merged.bin
```

[../tests/check_usb.py](../tests/check_usb.py) drives the actual `OtaClient` through a virtual bulk link. [Node](../tests/usb_board.mjs) passes the raw requests to ESP-EMU. The [test firmware](../../../tests/board/peripherals/usb_cable.cpp) uses the UART FIFO for binary input and hex-encodes replies on the serial log. This replaces the USB cable and driver for the test. The P4 parses the frames, stages bytes and decides whether to boot. The test operates the touch model independently of the uploader.

Check the printed versions, build IDs and SHA-256. The test refuses a host boot confirmation, drops the cable after a flash write, approves one upload, cancels another, lets a prompt expire and loses a final reply. It reads back the running build after reboot. No USB driver, physical device or network connection is used during the test.

## Physical interface

**Pending board bring-up.** The [physical driver](../../../hardware/main/usb/device.cpp) uses the board's [USB configuration](../../../hardware/release/README.md#physical-usb-configuration). USB is disabled until IDs are assigned. The CLI uses the upstream `UsbVendorTransport`. The Windows test needs PyUSB, a working libusb backend, a bound driver and the observed VID, PID and serial number. No device is selected by default. Check those values during [FW-03](../../../docs/backlog.md#firmware-updates).

After the endpoint is available, open **USB tool** on the puck. Supply a single signed board application. This example uses the observed USB IDs and the trusted public key in PowerShell variables.

```powershell
python -B -m desktop.firmware.usb.upload .\update.bin --vid $vid --pid $pid --serial $serial --public-key $public
```

- The optional public key adds a local signature check. The device always verifies the image before selecting a new slot. The physical command rejects simulator files.
- The PC compares byte count, file digest, version and build ID with its input. A completed transfer leaves verification pending. The final USB reply can take up to 150 seconds, allowing for the two-minute local review and signature check.
- **Install accepted** means the next boot slot was selected. Check the running build on the dial after restart. If the last reply is lost, check the build before retrying. The host never marks a boot valid.
- If neither app starts, use the [separate serial package](../../../hardware/release/README.md#inspect-the-serial-package). The USB uploader needs a running application.
