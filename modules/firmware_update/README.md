# Signed app installation

[Run the firmware simulator](../../desktop/firmware/README.md#signed-firmware-updates) for a working example. This module is compiled once into the ESP32-P4 app. It depends on ESP-IDF 6.1 and [espp/ota 1.6.0](https://github.com/esp-cpp/espp/tree/v1.6.0/components/ota) through the IDF Component Manager. The same [manifest](../../hardware/main/usb/puck_usb/idf_component.yml) pins [espressif/cjson 1.7.19~2](https://components.espressif.com/components/espressif/cjson/versions/1.7.19~2/readme) for JSON output. The simulator bundles the [espp notice](espp-LICENSE.txt) and the cJSON MIT license. No display or transport headers are needed to use [stream.rs](../../rust/app/product/src/device/update/stream.rs).

## Integration contract

The application supplies `firmware::release` in `.rodata_custom_desc`, sets `PROJECT_VER` and enables signed app verification on update and bootloader rollback. The release record starts at byte 288 on the tested SDK. It includes the board ID, profile, channel, flash layout, accepted settings versions, UTC build time and a short summary. Set the upper settings version to the current schema. Use three numeric version components. The [board application](../../rust/app/product/src/device/update/mod.rs) and simulator share the record and local boot checks. The [release build](../../hardware/release/README.md) requires an external signing key. The simulator signs with an ephemeral key. Both profiles leave eFuses alone.

- Serialize access in the caller. One owner per device holds the session through completion or abort. Keep competing clients out at the transport boundary. A local approval is the only path to `install`.
- For a stream, call `begin(length)`, `write(bytes)` for each chunk, then `complete(offer)`. The writer buffers the full identity before calling `espp::Ota::begin`. This lets it refuse an incompatible header before erasing the inactive slot. The offer is provisional until the signature check. An interrupted stream can cost the older fallback slot.
- For a local file, make the first pass with `begin(length,true)`. That pass computes the offer without writing. Keep exclusive ownership. On approval, repeat the pass with normal writes and keep the **original** offer for `install`. This binds approval to the measured size and digest.
- `install(offer)` checks the digest and calls `espp::Ota::finish`. ESP-IDF validates the signed image and selects the next boot partition. Stop accepting clients before reboot. Use `abort()` on timeout, cancellation or transport failure.
- On a pending boot, check local settings, a display flush and input availability before calling `confirm()`. A reset while pending lets the bootloader roll back. Network and room availability play no part.

## Pending comparison

After `complete` succeeds, use [Review](../../rust/app/product/src/device/update/mod.rs) to pair the source and running identity with the measured offer. The [dial](../../rust/app/product/src/device/maintenance/view.rs) reads this value directly. [Review::json()](../../rust/app/product/src/device/update/mod.rs) exposes `current` and `proposed` build details, target, source, change type, byte count, SHA-256 and `verification: "pending"`. A caller can still show the local comparison if the reply is lost. Keep the original offer on the device for `install`.

The [HTTPS client](../../rust/app/product/src/trial/portal/browser.rs) reads the JSON from the 202 response. If the reply is lost, the client can request the same comparison once via an authenticated GET. The [access policy](../local_admin/README.md) allows status reads after the one-use upload grant has been consumed. The [USB trial](../../rust/app/product/src/trial/usb.rs) sends it in a puck-specific reply frame (module 1, type 1) while FINISH is pending. Only send the final OK after local approval and successful verification. After drive eject the comparison is local. The emulator shows it through the serial monitor.

## USB receiver

The [USB adapter](../../rust/app/product/src/device/update/wire.rs) accepts byte spans on a single worker. Set `Review::source` to `Source::usb` and fill `current` from `running()`. Construct one `usb::Upload` per armed session. Pass each OUT packet to `receive` and transmit each nonempty reply before taking another request. A packet can contain part of a frame. Only one request may be outstanding.

- A non-null `problem()` ends the session. Abort the writer on rejection, disconnect or timeout. Create a fresh adapter on reconnect.
- Once `pending()` is true, stop receiving. Show the local comparison. Abort on cancellation or expiry. Call `install(review.file)` only on approval. Send `usb::finishReply(installed)` and allow the endpoint to drain before restart. Losing this final reply can leave the client unsure which build is running.
- The [browser fixture](../../rust/app/product/src/trial/usb.rs) and [external PC trial](../../desktop/firmware/usb/README.md) share the [receiver](../../rust/app/product/src/device/update/wire.rs). The [board driver](../../rust/app/product/src/device/usb/link.rs) queues incoming bytes for that same receiver. The [session](../../rust/app/product/src/device/update/stream.rs) keeps one source selected through approval or cancellation.

## Test boundaries

[The test application](../../rust/app/product/src/trial/mod.rs) connects [mock clients](../../tests/board/clients/) to the shared [panel](../../rust/app/product/src/device/maintenance/view.rs), [Webmin](../../rust/app/product/src/admin/web.rs) and [drive reader](../../rust/app/product/src/device/usb/mod.rs). The simulator supplies SD sectors for uploads, loopback addresses and test certificates, a virtual cable and a PC copying files to real FatFs. A [changed-file fault](../../rust/app/product/tests/wheel/main.rs) alters a sector on virtual flash between the two reads. No device reader knows which fault the client selected.

The test profile and certificates are for ESP-EMU only. The [remaining work](../../docs/backlog.md#firmware-updates) includes the physical LAN listener with per-device credentials, physical USB tests and exercising the serial recovery package on the board.
