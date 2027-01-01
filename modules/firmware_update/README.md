# Signed app installation

The [puck-update package](../../rust/app/update/) owns release metadata,
upload framing, staged writes and the decision to confirm a pending boot.
It builds independently with `crc32fast` and `serde_json`. The board
provides the [ESP-IDF target](../../rust/app/product/src/device/update/esp.rs).
The optional [PC uploader](../../desktop/firmware/usb/README.md) uses
the espp Python client. The puck implements the compatible protocol in Rust.

For [live Webmin](../../docs/firmware-updates.md#live-webmin) the
[room controller](../../rust/app/product/src/board/firmware.rs) grants a
single transfer and uses this same writer. A browser can supply blocks
and check status. The puck owns permission, review and installation.
The [signed live test](../../tests/standalone/check_firmware.mjs) uses
the real firmware and disposable emulator keys.

## Integration contract

The [release adapter](../../rust/bridge/ota.c) embeds a 160-byte `PCK1`
record in `.rodata_custom_desc`, starting at byte 288 on the pinned SDK.
It carries the board, profile, channel, flash layout, accepted settings
versions, build time and summary. Use three numeric version components.
The board and simulator share the [identity checks](../../rust/app/update/src/identity.rs).
See the [release instructions](../../hardware/release/README.md) for
signing. The simulator uses a separate ephemeral key.

1. Give one owner exclusive access to [Writer](../../rust/app/update/src/stream.rs)
   throughout transfer and local review. Its target supplies the chip,
   current build, capacity, SHA-256 operation and slot operations.
2. Start a stream with `begin(length, source)` and supply each chunk to
   `write`. The writer checks the first 448 bytes before starting a flash
   write. An interrupted transfer can still overwrite the older fallback
   image. `complete()` checks the length and produces a provisional review.
3. For a [mounted drive](../../rust/app/update/src/drive.rs), call
   `inspect_drive` first. It reads exactly one visible .bin without
   opening a flash writer. On local approval, call `stage_drive` with
   the original review and re-read the image. A changed file, second
   image or cancelled read stops installation.
4. Call `install(&review)` only on local approval. The staged bytes must
   match the source, length and digest that were reviewed. The ESP target
   calls `esp_ota_end` to verify the image before `esp_ota_set_boot_partition`.
   On interruption or timeout call `abort()`. The target accepts repeated
   cleanup, including after an SDK operation consumed the handle.
5. Flush the final reply before reboot. [Local startup checks](../../rust/app/product/src/lvgl/admin.rs)
   require working input, display and settings. They do not require a
   network or a live receiver. A reset while pending allows rollback.

## Pending comparison

The [maintenance worker](../../rust/app/product/src/device/maintenance/worker.rs)
retains the original `Review` for the [panel](../../rust/app/product/src/device/maintenance/view/review.rs).
`Review::describe()` returns current and proposed build details, source,
change type, length, digest and a pending verification status. A lost
response cannot approve an installation. The [loopback HTTPS trial](../../rust/app/product/src/trial/portal/server.rs)
and [USB trial](../../rust/app/product/src/trial/usb.rs) exercise the
same writer as the removable drive.

## USB receiver

The [Rust receiver](../../rust/app/update/src/wire.rs) accepts a single
outstanding request and up to 4,096 payload bytes per frame. Use one
`wire::Upload` per armed connection. Pass fragments to `receive` and
transmit nonempty responses in order. `pending()` returns the declared
length while receiving and zero while waiting for the first header.
When it returns `None`, stop reading and consume the session with
`into_review()`. A rejected session returns its error.

The board and the ESP-EMU cable use the [same receive loop](../../rust/app/update/src/wire/bulk.rs).
The board allows two minutes for the first byte. The trial cable allows
five seconds because its host is already attached. Both allow five seconds
between fragments. Waiting for the next fragment starts after processing
the previous one, including flash work and queuing the reply. The separate
panel deadline still applies. Only complete frames advance reported progress.

The loop checks the link before and after each read. Bytes returned at or
after the deadline cannot reopen the transfer. If the cable disconnects
during a flash write, the write may finish in the inactive slot. The loop
checks again before replying and before returning a comparison to the dial.
On failure it aborts the writer. A retry starts a new transfer from byte zero.
The [clock and flash tests](../../rust/app/update/tests/update/bulk.rs)
exercise these boundaries without waiting for real timeouts.

The puck sends its pending comparison as module 1, type 1. FINISH stays
open during approval. Send `wire::finish_reply` after the local decision
and verification. The [USB driver](../../rust/app/product/src/device/usb/link.rs)
owns the connection and the [TinyUSB adapter](../../rust/bridge/usb.c)
implements enumeration and callbacks.

The [board sender](../../rust/app/product/src/device/usb/link/tx.rs)
counts bytes accepted by the vendor FIFO and bytes TinyUSB reports
transferred on interface zero. Progress and comparison replies queue
without a per-packet wait. Before closing a rejected session or returning
the final decision, the sender waits for all queued bytes, including any
outstanding comparison. Short writes, a full FIFO and completion share
one five-second deadline per reply. Detach ends the wait immediately.
Each new connection starts from the current completion count.

A transfer completion cannot establish whether the host application
parsed the reply. A lost acknowledgement after slot selection leaves
the boot choice intact. Check the running build before retrying.

## Test boundaries

Run `cargo test --locked -p puck-update` from [rust/](../../rust/).
[The tests](../../rust/app/update/tests/update.rs) build the peer's
frames independently, simulate interrupted writes, check verifier
failures, and re-open actual files between inspection and approval.
The host target uses `sha2`. The P4 target uses ESP-IDF's PSA operations.

[Run the signed simulator](../../desktop/firmware/README.md#signed-firmware-updates)
to exercise the ROM, flash, bootloader, USB peers, HTTPS and approved
reboot. Its credentials and certificates belong only in ESP-EMU.
[Physical verification](../../docs/backlog.md#firmware-updates) remains
separate.
