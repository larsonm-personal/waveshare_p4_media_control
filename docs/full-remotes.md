# Full equipment remotes

The [offline library](../modules/image_remote/README.md) has six illustrated layouts for four kinds of equipment. Build `remote_gallery` and open `build/remotes.html` to inspect the keys. The [profile reader](../modules/image_remote/image_remote.h) and gallery work independently of the puck. The live emulator has a [Webmin layout editor](#choose-a-handset) and loads selected artwork into the emulated P4. Use **Full remotes** in the live room to operate the selected handsets. The [round display viewer](backlog.md#full-equipment-remotes) is still planned.

## Choose a handset

Open **Remote layouts** in the live room. On the LAN, unlock setup with the Webmin password. Choose the equipment. If it has no saved handset and only one layout matches, the picker selects it with **IP only**. With multiple matches, choose the handset yourself. Choose **None** to leave the device without a remote. Scroll the picture and tap a key to edit it. The highlighted outline and the Button list select the same region. Choose an assignment from the named actions on that handset, disable the key, or choose Original to remove the override. No preview tap operates equipment.

**Save layouts** writes the selections to `pc_usb/room.jsonc`. A changed pack restarts the emulated dial while Webmin stays open. **Cancel** discards the draft. **Use defaults**, then **Save layouts**, selects the three factory handsets and clears overrides. Existing room files without `remotes` start with no selections. The defaults leave Disc unset until you choose a player. Choose the UB420 or UB450 by its model number. The confirmed TV is the 83-inch LG C6H. Check its regional buttons against the US MR26GA illustration.

For direct edits, open **USB settings > Open folder**. In `remotes/<id>/`, edit `profile.jsonc` or add a [vector drawing from a trace](../modules/image_remote/README.md#trace-a-real-handset). The image and profile must agree on dimensions and SHA-256. To reset an edited stock layout, copy **both** `profile.template.jsonc` and `face.template.svg` to the corresponding live filenames, then choose **Reload settings**. The emulator refreshes read-only templates on load and leaves custom folders intact. A conflicting edit to `room.jsonc` blocks a Webmin save until reload.

## Using the remote

In the live room, choose **Full remotes** and select the equipment. The dialog uses the installed SVG. Scroll vertically to find a button. A tap lights the outline, and a brief overlay reports **API sent**, **IR sent**, an uncertain reply or the reason the key is unavailable. Sent means the client submitted one press or Home Assistant accepted the request. It does not confirm that the equipment reacted. The same outcome goes to the firmware output log.

The [Webmin viewer](../desktop/room_pc/web/remote_view.js) sends image coordinates and a revision. The [firmware](../modules/live_room/handset.cpp) hit-tests the installed polygon and selects one route. If the remote, routing or pairings change, reopen the viewer. The editor and offline gallery remain previews. The settings below apply to the full remotes. The existing scene worker, dial and keyboard shortcuts keep their own controls.

### Control method

Choose the handset first in **Remote layouts**, then set **Control** for that piece of equipment.

| Choice | JSON mode | What a tap does |
| --- | --- | --- |
| IP only | `ip_only` | Use an equivalent direct API key on the connected device. This is the default. |
| IP first, IR backup | `ip_first` | Use IP for a supported connected key. If no API is available before sending, try its named IR assignment. |
| IR only | `ir_only` | Use only the named IR assignment on the selected emitter. |

For either IR mode, choose **Find IR pucks** and select a Home Assistant entity. Enter the device name that owns the learned commands. Tap a button and enter its exact **IR command**. Clear the field to leave that button without IR. For a custom key with no API equivalent, select **Learned IR key** under Assignment. Changing an assignment clears its old IR backup. Save the layouts. You can select different transmitters for different equipment.

- For a [learned remote](https://www.home-assistant.io/integrations/broadlink/#sending-commands), pick a `remote.*` entity that supports named IR commands. The picker lists candidates. Other entities in that domain can control players without any IR transmitter.
- For an [ESPHome infrared emitter](https://www.home-assistant.io/integrations/infrared/), select the `infrared.*` emitter and install the optional [puck_ir adapter](../modules/closet_ir/home_assistant/README.md) in Home Assistant. A receiver-only sensor is excluded. The closet Athom uses this path.

Example `remotes` entries in `room.jsonc` for two different emitters follow. Replace the example entity IDs and command names with your own. The SSID, server and token stay in the existing enrollment settings.

```json
{
  "remotes": {
    "tv": {
      "profile": "lg-ai-mr26ga-us",
      "revision": 1,
      "mode": "ip_first",
      "ir": {
        "destination": "remote.living_room",
        "device": "LG",
        "commands": { "home": "Home", "guide": "Guide" }
      }
    },
    "disc": {
      "profile": "panasonic-n2qayb001206",
      "revision": 1,
      "mode": "ir_only",
      "ir": {
        "destination": "infrared.closet",
        "device": "disc",
        "commands": { "play": "play", "pause": "pause" }
      }
    }
  }
}
```

Device and command names are case-sensitive. Use up to 64 letters, digits, spaces, dots, underscores or hyphens. The key on the left in `commands` is the button ID from the profile. Key labels may differ. `ip_only` ignores saved IR settings. The gallery does not guess IR codes. Power, Quick Select, level, mute and receiver input controls have no IR bypass. Receiver input, mute and volume use the existing Denon checks. Panasonic uses IR until a suitable player key API is available.

### Planned dial viewer

Open **Equipment**, choose a device and tap the handset icon labeled **View full remote**. The picture opens at the width of the dial. Drag vertically or turn the knob to scroll. A narrow bar on the right shows the visible fraction and position. Tap a button and its actual outline lights up. Tap the same handset icon in the same spot to close. Closing restores the prior page, selection and scroll position.

- Use one equipment detail page with a device parameter. The [live Webmin cards](../desktop/room_pc/web/room.html) already have direct LG and Shield controls. Keep those quick controls and add the launcher to each card. Add a disc entry when that role is configured. The [dial menu](../src/defaults/pages/settings.json) needs an Equipment entry. The existing [remote page](../src/defaults/pages/remote.json) is for Bluetooth.
- On the dial, pin the handset icon above the image in both views. Give it a pressed state and **Close full remote** as its accessible label while open. In Webmin, keep the launcher fixed in the equipment header while its image scrolls. Both entry points open the same device and viewer on the running puck. The hardware and browser must agree about which remote a tap will address.
- **A full remote addresses the named device.** Opening LG never changes input, switches scene, pairs or wakes anything. LG Back addresses the TV. The fixed handset icon remains local. If the receiver changes inputs, the Shield remote stays a Shield remote. [Follow player](player-navigation.md#decide-once-per-press) remains a separate behavior on Home and the keypad.
- The knob scrolls while the full remote is open. It cannot also change volume. Keep one scroll position and zoom per handset during a session. Start at the top on first open or a changed profile. An unavailable device still allows browsing and closing. Where no matching layout is installed, keep the quick controls and offer **Choose remote**.

## The remote database

Use a folder of versioned JSONC profiles and local images, one profile per physical handset variant. An installer can build the device list from the profiles. The library needs no server or database process. Keep three concerns separate.

| Data | Owner | Example |
| --- | --- | --- |
| Face artwork, intrinsic dimensions, printed labels, polygon vertices and default actions | Reusable handset profile | Two separately tappable ends of a volume rocker |
| Device role, profile, control mode, IR destination and overrides | Editable room settings | LG Home uses webOS first and an assigned IR command if disconnected |
| Paired clients, addresses, observed capabilities, IR approvals and private signals | Existing equipment and IR stores | Which actual TV accepts a command |

Each profile uses the **original image coordinates**. See [the profile format](../modules/image_remote/README.md#format) and the [Denon RC-1262](../modules/image_remote/profiles/denon-rc1262/profile.jsonc) for a complete example. `remote.key` names a short press. `receiver.input` names a main-zone input. Each key has an action or an explicit reason it is unavailable.

Use a stable button ID even if its caption is translated. Keep `remote.key` scoped to the bound device. Reuse the [existing typed equipment actions](../modules/page_config/README.md#equipment-buttons) for future settings. Count separately the controls drawn, mapped, supported by an adapter and verified on the actual device.

For example, this part of [room.json](../src/defaults/room.json) would bind the LG heart to the Settings intent. It is an example override, separate from the shipped layout and the TV's own programming.

```json
{
  "remotes": {
    "tv": {
      "profile": "lg-ai-mr26ga-us",
      "revision": 1,
      "overrides": {
        "heart": { "action": { "action": "remote.key", "key": "settings" } }
      }
    }
  }
}
```

Each override replaces the button's `action` or `unavailable` field. For example, `{"unavailable":"Disabled in this room."}` disables the button. It cannot edit geometry or embed a command. The shared [binding reader](../modules/image_remote/bindings.cpp) checks the device and allowed values. The installer checks the button ID against the chosen revision. An explicit `{"action":{"action":"remote.ir"}}` override can give a custom key an IR-only assignment. Cross-device routing remains future work.

Use `{"action":"remote.open","device":"disc"}` for a proposed page link. A device can have one selected layout and many candidate layouts. Changing a selection invalidates pending presses. Store learned frames using the current private [carrier and timings format](../modules/page_config/ir_binding.h) and the existing export redaction. Keep hostnames, tokens, raw command strings and executable expressions out of the shared layout.

### Making a profile

1. Read the handset part number, front and side buttons, region and remote mode. Match by handset, even when two devices share a model name. Record the picture source and reuse terms. Prefer a straight-on photo of the actual handset or a distributable illustration. Keep original private photos outside Git. Use vendor diagrams to cross-check labels.
2. Rotate, crop and remove photo metadata once before tracing. Trace outlines with [Labelme](https://github.com/wkentaro/labelme) or a similar offline polygon tool. Use the [trace importer](../modules/image_remote/README.md#trace-a-real-handset) to import saved JSON by button ID. The importer emits a labeled SVG from the outlines. Only the drawing and the JSONC profile belong in the handset folder. If a tool becomes a build dependency, pin it through [third_party](../third_party/README.md).
3. Validate unique IDs, image dimensions, in-bounds simple polygons with at least three non-collinear vertices, action names and overrides. Reject overlapping interiors. Leave shared boundaries and gaps inert. Tag the image and map as one revision so a changed crop cannot inherit stale hit regions.
4. Preview all outlines and labels over the picture, with sending disabled. Use the existing **Edit buttons** action picker to fill gaps by ID. [Beamhound](../modules/ir_picker/README.md) and [OpenInfrared](ir-catalog.md) help identify signals. A signal match alone cannot identify a photograph or prove its button layout.

## Scrolling, zoom and feedback

Keep the viewport and hit test in one portable C++ component. Inputs are a profile, screen dimensions and gestures. Outputs are the visible image rectangle, transform, selected outline, scrollbar and at most one button ID per completed tap. No device libraries, file paths or LVGL in the geometry code.

- Start at `scale = dial_width / image_width`. Preserve aspect ratio. Draw at `screen = origin + scale * image`. Test the inverse at full precision after checking the circular display and fixed controls. Render the same polygon used for the hit. Do not use its bounding rectangle for a curved D-pad.
- Allow enough end padding to bring the first and last button rows to the center line. A 466-pixel circle is only about 296 pixels wide 180 pixels above center. Without padding, corner buttons can disappear behind the bezel. Keep the thin right-hand thumb inside the circle. Reserve its strip from taps and allow enough horizontal travel to move edge keys clear of it even at Fit. Check reachability at each zoom level.
- On contact, outline the candidate in the theme accent. Send **once on release** inside the original polygon. Keep the outline briefly visible after lift. A disabled key shows its reason. The outline acknowledges a finger, and the equipment log separately reports submission, failure or confirmed state.
- Once movement exceeds tap tolerance, pan in pixels even when the drag starts on a button. A return to the starting point, a second finger, cancellation, changed profile, lost capture or closing the view cannot send. Ignore taps on the fixed controls beneath a drag. Start with short presses. Assess hold behavior per key later.
- Webmin keeps the [existing rim behavior](../modules/local_admin/web/dial_knob.js). A captured ring drag owns the gesture. A wheel over the picture scrolls the picture once. A wheel over the rim turns the knob, which scrolls this view once. Neither input also changes volume.

### Can we pinch?

**Webmin can.** Use [two Pointer Events](https://developer.mozilla.org/en-US/docs/Web/API/Pointer_events/Pinch_zoom_gestures) on touchscreens. Keep the image point beneath the fingers' midpoint fixed as their distance changes. Limit gesture capture to the picture. A pinch cancels a pending key until all pointers lift. Allow one-finger horizontal and vertical pan while enlarged. Keep a fixed zoom button for mouse and one-handed use. Start with Fit, 1.5x and 2x, then measure the smallest useful buttons.

**Plan for one finger on the puck.** [Waveshare](https://docs.waveshare.com/ESP32-P4-Knob-Touch-AMOLED-1.75X) specifies the CST9217. The live build resolved [driver v2.0.0](https://components.espressif.com/components/waveshare/esp_lcd_touch_cst9217/versions/2.0.0/readme). Its [driver](https://github.com/waveshareteam/Waveshare-ESP32-components/blob/9daffb7168b3c093a330da700988a22092294eef/display/touch/esp_lcd_touch_cst9217/esp_lcd_touch_cst9217.c#L32) limits reports to one contact. The [virtual controller](../desktop/firmware/emulator/board.mjs) also reports one. A larger generic touch buffer alone cannot fix that.

Zoom is worth testing even without pinch. On a 1.75-inch, 466-pixel face, a key 36 pixels wide spans about 3.4 mm at Fit and 6.9 mm at 2x. Flag small targets in the outline preview and check them with a fingertip.

Use the zoom button on the puck. In BOARD-02, check whether this panel and its controller firmware actually report two simultaneous moving contacts. Only if demonstrated, verify the board driver and LVGL input path, reproduce the reports in ESP-EMU and repeat the cancellation tests. Keep browser pinch independent of that outcome.

## One action per tap

Resolve the named device and button when the profile is loaded. Recheck availability and the displayed device, profile and viewport revision before sending. Keep routing and permissions outside the artwork.

1. Prefer the existing direct LAN client for a supported action. Use an explicitly assigned, tested [Athom IR button](../modules/closet_ir/README.md#build-a-private-manual-button-pack) for a gap. Preserve the existing role, command provenance and private pack checks when extending IR bindings beyond the four Home positions.
2. Choose **one** transport before dispatch. A timeout can mean the device already acted. Never resend a short key, toggle, skip or volume step over IR after a lost LAN reply. An uncertain result stays visible in the log. Existing absolute goals retain their own feedback and retry policy.
3. Keep the listening ceiling, mute rules, outlet guards and scene interlocks in force. Power, Quick Select and input keys can affect other equipment or volume. Use the safe existing path or explain why the key is unavailable. A raw IR command must never bypass a guard.
4. Keep device-local actions distinct from a room override. For example, a Shield handset volume key can explicitly target the receiver's bounded volume action. Do not infer an IR receiver on the Shield from a handset's ability to operate a TV.

## Equipment and handset variants

| Device | Identify and map | First control check |
| --- | --- | --- |
| Denon AVR-X3900H | Denon [lists RC-1262](https://www.denon.com/en-us/product/x-series-av-receivers/avr-x3900h/301129-01-00-101.html). Compare the [button diagram](https://manuals.denon.com/AVRX3900H/NA/en/GFNFSYaubbfivv.php) with the actual handset. Include the side light and zone selectors in the inventory. | Start with input IDs, mute and volume through [Denon](../modules/denon/README.md). Treat the backlight as handset-local. Keep Zone 2 separate and prevent Quick Select from bypassing the listening limit. |
| LG TV | Use the [US MR26GA](../modules/image_remote/profiles/lg-ai-mr26ga-us/profile.jsonc) as the reference for the 83-inch C6H. Check the regional shortcut keys and the programmable heart button. | The [paired webOS client](../modules/lg_webos/lg_tv.py) maps navigation, guide, settings, more, Home Hub, channel, numeric and color keys plus Netflix and Prime Video. Check Home Hub, Guide, 123 and Quick Settings individually. Input and mute are holds on this handset. A wheel click differs from scrolling. Do not assume voice, motion pointing or optical reach from the closet. |
| Panasonic Blu-ray | The player has yet to be purchased. The [UB420](../modules/image_remote/profiles/panasonic-n2qayb001206/profile.jsonc) has separate menu keys. The [UB450](../modules/image_remote/profiles/panasonic-n2qaya000217/profile.jsonc) uses one. Check the supplied part number and IR mode. Keep Home, Top Menu, Pop-up Menu and Return distinct. | The [current module](../modules/panasonic_bluray/README.md) is read-only. Installed panacotta 0.2 has a key API for BD and declines key sends for UB. [Model notes](https://www.home-assistant.io/integrations/panasonic_bluray/) list limited status for UB420, UB820 and UB9000. Verify the exact player and prioritize closet IR for missing keys. |
| NVIDIA Shield | The [observed player](design.md) suggests the [2019 remote](../modules/image_remote/profiles/shield-2019/profile.jsonc). Confirm the actual handset and programmable key. | Reuse [Android TV Remote](../modules/android_tv/remote_keys.py) for navigation and media. Preserve app and connection checks. Verify menu, wake and app shortcuts separately. Treat voice and handset-only features as unavailable until supported. |

## Storage and rendering

Each handset uses the same SVG in the offline gallery, Webmin and firmware. The [packer](../desktop/remotes/pack.py) checks the digest, dimensions, viewBox and [supported SVG elements](../desktop/remotes/artwork.py). It keeps the original SVG bytes and compresses them with the resolved JSON map. Repeated coordinates compress together. No desktop rasterizer, font file or per-zoom image is needed.

The [flash layout](../hardware/partitions.csv) reserves 256 KiB for remotes after the 8 MiB update volume, down from 4 MiB. Both 4 MiB app slots and all existing offsets stay fixed. The emulator loads only selected pairs and keeps the artwork out of settings and routine UART messages. A bad pair leaves the running pack intact on reload. On a cold start with damaged artwork, ordinary controls still work. The physical USB volume still needs a pair installer and power-loss recovery.

The `RMT2` header has four little-endian 32-bit record lengths in receiver, TV, disc and Shield order. Zero means absent. Each record starts with the inflated byte count followed by one zlib stream containing the 32-bit JSON length, compact JSON and UTF-8 SVG. The stream checksum covers that split and both documents. Limits are 64 KiB of JSON and 128 KiB of SVG per role. Rebuild earlier packs from the source layouts.

The [P4 reader](../hardware/main/remote_store/remote_store.cpp) uses `esp_partition_read` above the 24-bit cache window, checks both stream lengths, parses the map and gives the selected SVG to LVGL. The active handset owns a vector tree and the hit map. It never allocates a full-height RGB565 image.

### ESP-EMU measurements

These vector storage measurements predate live routing and the added LG app assignments. They used one load per role on a single boot of the live P4, with the UB420 as the fourth test layout. Each compressed record includes the map, SVG and its length fields. Times are emulated milliseconds. Peak extra heap includes the record, decompression, polygon checks and LVGL document parsing. These measurements exclude painting the screen.

| Handset | Buttons | SVG bytes | Packed record bytes | Peak extra heap bytes | SVG parse ms | Total load ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Denon RC-1262 | 45 | 17,149 | 9,535 | 180,684 | 8.7 | 122 |
| LG MR26GA | 24 | 13,183 | 5,809 | 95,880 | 6.3 | 70 |
| Panasonic UB420 | 46 | 17,059 | 8,667 | 155,452 | 9.0 | 118 |
| Shield 2019 | 16 | 7,277 | 4,092 | 65,784 | 3.3 | 53 |

The alternate LG MR23GN and Panasonic UB450 layouts also loaded in ESP-EMU. Across both runs, the SVG checksums, all 203 button polygons and the text counts matched the six source drawings.

| Cost in bytes | Previous RGB565 | SVG |
| --- | ---: | ---: |
| Three factory handsets including pack header | 200,361 | 19,456 |
| Four test handsets including pack header | 278,241 | 28,123 |
| Largest extra heap during a load | 2,327,228 | 180,684 |
| Live firmware app | 2,739,856 | 2,906,144 |
| Live app plus four handsets | 3,018,097 | 2,934,267 |

The four-handset pack shrank by 90%. Enabling [LVGL's SVG parser and bundled ThorVG backend](../hardware/sdkconfig.live) cost 166,288 bytes in the live app. The net savings are 83,830 bytes with four handsets or 14,617 with the three defaults. The separate OTA test app does not link the viewer. The [device test](../tests/desktop/room_pc/test_remotes.py) checks the SVG checksum and counts the polygon and text nodes LVGL retained. It also damages one record to verify isolation.

In a separate [OTA regression run](../desktop/firmware/tests/updates/check_ota.mjs), the complete four-handset pack survived LAN upload, USB tool and USB drive installation, rollback and serial recovery. To repeat, give that script a partition file as its optional third argument after the emulator directory and merged OTA test image. The test compares the original pack with the contents of flash after recovery. No room credentials are needed.

### Remaining viewer work

- Render only the visible viewport from the vector tree. Check text placement and styling on the panel. LVGL retains text nodes, but its built-in SVG text painter requires FreeType, which the live firmware does not enable. Compare using the dial fonts for labels with converting the glyphs to paths. Check both size and legibility at Fit and 2x.
- Extend [FaceView](../src/face.cpp), the [tap map](../src/ui/touch.h) and [drawing commands](../adapters/display/dial_vectors.cpp) for a clipped image and polygon outline. LVGL draws the physical panel. [Webmin SVG](../modules/local_admin/web/dial_svg.js) uses an authenticated same-origin image reference keyed by asset revision. Send transforms and overlay changes. The browser can preview a pan or pinch locally, then commit the viewport to firmware. Only the puck resolves taps against the acknowledged view.
- Verify with one small offline fixture first. Compare an actual ESP-EMU framebuffer and phone-sized Webmin at the same scroll and zoom. Test concave edges, gaps, the upper and lower corners, icon position, return to the equipment page, stale frames and missing files. Compare outbound requests with the log using local peers. Real gear trials remain separate.
