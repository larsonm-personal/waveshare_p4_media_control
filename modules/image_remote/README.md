# Image remote profiles

[Authoring quick reference](AUTHORING.md) lists the accepted fields, visibility tags and checks for new layouts.

Open the desktop gallery to compare handsets, check outlines and see which buttons still need an assignment. It works offline. It has no equipment connections, transmitter or access to room settings.

## Try the gallery

From an existing build in the repo root, run

```powershell
cmake --build build --config Release --target remote_gallery
Start-Process .\build\remotes.html
```

The [native build](../../README.md) or `PUCK_PLAN_ONLY` uses [Rust](../../rust/README.md) and Python 3.11+. With `puck_remote_check` already built, run `python -B -m desktop.remotes check` for a text inventory or `python -B -m desktop.remotes preview` to refresh the HTML. Use `--checker PATH` before the command for a different build. The generated file contains every picture and can be opened without a server.

Choose a handset and scroll. Tap a key to highlight its outline and read its action. Choose an entry in **Button map** to jump to the key. **Fit width** cycles through 1x, 1.5x and 2x. **Show outlines** marks assignments in green and gaps in amber. On a narrow screen the menu is above the picture and the button map is below it.

## Select and compile

In the [standalone emulator](../../docs/full-remotes.md#standalone-emulator), open **USB settings** on the local panel. Use `room.jsonc` to choose a layout or override a button. The stock sources live in `modules/image_remote/profiles/<id>/`. The puck has its own editable `remotes/<id>/` inside its USB volume. Both use the same two filenames.

The gallery opens with every key visible. Use **Hide buttons** to preview combinations of the [visibility tags](AUTHORING.md#button) in each profile. In `room.jsonc`, set `hide_tags` on a handset choice. The default is `["app_shortcut"]`. Use `[]` to show everything. Keys matching any selected tag lose their artwork and hit region together. Overrides and learned names stay saved. Keep at least one key visible.

A completely hidden row closes up automatically. Overlapping vertical button spans share a row, so a surviving side key preserves its height. The larger adjacent gap stays between surviving rows. The first row keeps its top margin. The packer shortens the viewBox and shifts artwork and hit polygons together, without changing the editable files.

Mark the background with ID `case` to fit the shorter shell. A plain text group with ID `footer` closes up below the last row even with all buttons visible. At width 480, leave 36 units above the first line, 12 between line boxes and 48 below the last. Each line reserves one font size above its baseline and a fifth below. Gaps scale with width. Graphic footers keep their internal spacing. Keep artwork together in drawing order. For complex keys, wrap all artwork in a single SVG group with ID `key-<button-id>`. A simple polygon with that ID may have a single adjacent text caption. The packer checks the source digest before filtering and records the digest of the installed drawing.

To build an offline partition file, build `puck_remote_check`. Packing uses the Python standard library and the same profile reader as the P4. Run `python -B -m desktop.remotes pack` to write the three defaults to `build/remotes.bin`. To try room choices downloaded from **USB settings**, add `--room PATH_TO_ROOM_JSONC`. The tool uses the stock profiles by default. For private or modified layouts, add `--profiles PATH_TO_REMOTES` pointing to the exported directory of handset folders. Set `--out PATH` to choose the destination. The binary includes artwork and resolved buttons. Keep private packs local.

## Reference layouts

The original SVG illustrations use these manufacturer diagrams as references. Check the part number, region and key arrangement before choosing a layout. A mapping identifies a logical command. It says nothing about network support, IR approval or verification on a particular device.

| Profile | Layout reference | All keys | Mapped | Unassigned | Hidden by default |
| --- | --- | ---: | ---: | ---: | ---: |
| [Denon RC-1262](profiles/denon-rc1262/profile.jsonc) | [AVR-X3900H](https://manuals.denon.com/AVRX3900H/NA/en/GFNFSYaubbfivv.php) | 45 | 36 | 9 | 0 |
| [LG C6H 83-inch, MR26GA US](profiles/lg-ai-mr26ga-us/profile.jsonc) | [2026 AI Magic Remote](https://www.lg.com/us/tv-home-theater-accessories/lg-mr26ga-magic-remote) | 24 | 17 | 7 | 6 |
| [LG MR23GN US](profiles/lg-mr23gn-us/profile.jsonc) | [2023 Magic Remote](https://www.lg.com/us/support/pdf/remotes/2023-Magic-Remote-MR23.pdf) | 38 | 32 | 6 | 6 |
| [Panasonic N2QAYB001206](profiles/panasonic-n2qayb001206/profile.jsonc) | [DP-UB420 US, pp. 4-5](https://help.na.panasonic.com/wp-content/uploads/2023/02/DPUB420_TQBS0231_ENG_ESP.pdf#page=5) | 46 | 39 | 7 | 1 |
| [Panasonic N2QAYA000217](profiles/panasonic-n2qaya000217/profile.jsonc) | [DP-UB450, pp. 5, 8](https://help.na.panasonic.com/wp-content/uploads/2024/05/DPUB150_UB154_UB450_TQBS0382_ENG_ESP.pdf#page=8) | 34 | 32 | 2 | 0 |
| [NVIDIA Shield 2019](profiles/shield-2019/profile.jsonc) | [SHIELD TV guide, section 3.2](https://www.nvidia.com/en-us/shield/support/shield-tv/) | 16 | 10 | 6 | 1 |

For the 83-inch C6H, start with **LG C6H 83-inch / MR26GA US**. [LG's US TV specifications](https://www.lg.com/us/tvs/lg-oled83c6hup-oled-4k-tv) list an MR26. A [parts listing for OLED83C6HUP](https://www.electronica-usa.com/product_AKB30086802.html) identifies MR26GA, part AKB30086802. Confirm the region and shortcut strip on the actual handset. Keep MR23GN as a separate older variant.

The [LG button guide](https://gscs-b2c.lge.com/open/downloadFile?fileId=mUAP3xGEsd3RafOFI7iQ#page=15) distinguishes taps from holds. The MR26GA profile maps short presses only. Home Hub opens the hub. Holding that key selects inputs on the handset. The left rocker adjusts volume and holding it down mutes. The right rocker changes channels. Check the heart button's custom assignment before binding it. Netflix and Prime Video have named actions. Power, the heart, AI and the other four app shortcuts are unassigned.

The UB420 has separate Top Menu and Pop-up Menu keys. The UB450 has a single combined key. Both US layouts have a CC key. Do not assume that CC selects disc subtitles. The [Canadian UB420 manual](https://help.na.panasonic.com/wp-content/uploads/2023/02/DPUB420_TQBS0233_2_ENG.pdf#page=8) shows a different N2QAYB001186 with Video Setting. The Shield layout matches the likely player generation, but its programmable key, volume destination and actual handset are unconfirmed.

## Format

Each folder under [profiles](profiles/) has one `profile.jsonc` and `face.svg`. Use one folder per variant. The folder name is the stable profile ID. The `name` is for display. `version` identifies the format, `revision` the particular image and map. Bump the revision for changes to the artwork, hit map or meaning of a button. Adding source details for an unchanged action keeps the revision. Record the source of each illustration or photo and its reuse terms. Keep private photos outside the source tree.

- `device` identifies the role (`receiver`, `tv`, `disc` or `shield`). The library never chooses a scene, host or transport.
- `image` records the local filename, width, height, source, optional reference and lowercase SHA-256 of the exact bytes. The [desktop loader](../../desktop/remotes/catalog.py) checks the digest and dimensions. Use a self-contained SVG with a viewBox of `0 0 width height`, matching integer width and height, and at most 128 KiB. The [artwork checker](../../desktop/remotes/artwork.py) accepts paths, basic shapes, local gradients and text. Keep bitmaps, scripts, external stylesheets and links out of the drawing. After intentional artwork changes check the crop, update the digest with `(Get-FileHash .\face.svg).Hash.ToLowerInvariant()` and check every outline.
- Keep a stable button `id` even when changing the `label`. IDs use 1 to 64 lowercase ASCII letters, digits, underscores or hyphens. Each `polygon` is one simple outline in image pixels, starting at the upper left with y increasing downwards. The last edge closes automatically. Keep the interior clear of other buttons. Shared boundaries and gaps are inert in the hit test.
- The reader accepts 1 to 128 keys, 3 to 64 vertices each and integer coordinates from zero through the matching dimension, up to 8192. Concave shapes are allowed. Give each physical press a distinct region, including the halves of a rocker and each direction on a navigation ring.
- Give each key one `ip` command, one typed `action`, or an `unavailable` explanation. Any key can also carry an `ir` reference, including a disabled or IP-only key. Keep equipment addresses, credentials, routing, verification results and emitter names in the room or private journal.

## Protocols and buttons

The [LG MR23GN layout](profiles/lg-mr23gn-us/profile.jsonc) contains these fields. This excerpt omits the image, coordinates and remaining keys.

```json
{
  "device": "tv",
  "ip": { "protocol": "lg_webos" },
  "ir": {
    "database": "OpenInfrared",
    "revision": "31929ce275a9addc79d13ef3ca559974ff89e4ec",
    "profile": "TV/LG/NEC-04"
  },
  "buttons": [
    { "id": "select", "ip": { "command": "ENTER" }, "ir": { "button": "OK" } },
    { "id": "back", "ip": { "command": "BACK" },
      "ir": { "profile": "TV/LG/LG_32LF650V", "button": "Back" } }
  ]
}
```

Only the declared device protocol can supply an IP command. The [reader](../../rust/app/policy/src/bindings.rs) translates each command into a checked action before installation. Changing the command changes the operation. Runtime clients still enforce availability, device state and limits. The dial never interprets a URL or script from a profile.

| Layout | IP protocol and example | Default OpenInfrared profile |
| --- | --- | --- |
| LG MR23GN and MR26GA | `lg_webos` / `ENTER` | `TV/LG/NEC-04` |
| Denon RC-1262 | `denon_avr` / `MNENT` or `SIBD` | `AV Receiver/Denon/DNK-04-01` |
| Panasonic UB420 and UB450 | No supported UB key API | `DVD/Panasonic/PAN-B0-00` |
| Shield 2019 | `android_tv` / `DPAD_CENTER` | None |

Each `ir.button` names one exact, case-sensitive label in a pinned OpenInfrared profile. A key inherits the handset profile unless it specifies `ir.profile`. Use `ir.uncertainty` to explain a tentative match, such as a label shared by several inputs or a key borrowed from an older remote. Even an exact label needs a trial on the intended equipment. These Denon examples omit the polygons and labels.

```json
[
  { "id": "bluetooth", "ip": {"command": "SIBT"},
    "ir": {"button": "INPUT BLUETOOTH"} },
  { "id": "heos", "ip": {"command": "SINET"},
    "ir": {"profile": "AV Receiver/Denon/DNK-04-05", "button": "INPUT NET",
           "uncertainty": "The catalog lists NET. Check whether it opens HEOS on this receiver."} }
]
```

The gallery shows **IR reference only** for both of these buttons. Their receiver inputs require IP feedback. The [routing guard](../../rust/app/policy/src/bindings.rs) also protects level, mute, power and Quick Select. The reader computes `ir_allowed` for previews and rejects that field in a source file. A room override removes the original candidate. The installed pack contains the resolved actions without the source command or catalog fields. The dial uses only the approved room assignments for IR.

### Check IR candidates and prepare assignments

The six layouts declare 73 IP commands and 161 IR references across 203 buttons. The gallery counts references independently of enabled actions. To inspect the keys, run `python -B -m desktop.remotes preview`. To verify exact paths and labels and see aliases and frame cautions, use `python -B -m desktop.remotes check --archive PATH_TO_PINNED_ZIP` with the [local archive](../../docs/ir-catalog.md). This is an offline authoring check. The firmware never needs the ZIP.

Use the [trial journal](../closet_ir/README.md) to qualify each frame against the actual device and mode. For example, download `room.jsonc` from **USB settings**. With a stock TV profile and worked trial IDs `2` and `5` for the same TV and emitter, preview the `remotes` entry for the TV. Substitute the path to your download.

```powershell
python -B -m desktop.remotes bind-ir --room PATH_TO_ROOM_JSONC --role tv --mode ip_first --emitter infrared.closet 2 5
```

For an edited handset use `--profiles PATH_TO_REMOTES` with your exported pair. The command reads the pinned local cache by default. Pass `--archive PATH` for a different cache location. It checks the selected layout after overrides and hidden keys, trial provenance, exact waveform, target, emitter node and remote mode. It refuses reference-only keys, ambiguous matches and conflicts with saved learned commands. It prints a proposal without writing any file or sending IR. Check the entity and device yourself, keep the other roles, and [export and verify the named emitter commands](../closet_ir/README.md) separately. Include the trials for existing commands when rebuilding an emitter file. Learned keys can also be assigned directly in the room without a catalog.

### Typed actions

Use a typed `action` for a guarded operation, a logical key without a supported wire command or a deliberate cross-device assignment.

| Action | Parameter | Applies to |
| --- | --- | --- |
| `remote.key` | `key` from the [role-specific list](../../rust/app/policy/src/bindings.rs) | The handset's own equipment |
| [`tv.input`](../../docs/full-remotes.md#select-an-lg-tv-input) | Case-sensitive external port ID in `value` | LG TV from any handset, over IP |
| [`receiver.input`](../../docs/full-remotes.md#select-a-denon-input) | Main-zone source code such as `BD` in `value` | Denon from any handset, over IP |
| [`receiver.volume`](../../docs/full-remotes.md#use-the-denon-for-volume) | `volume_up`, `volume_down` or `mute` in `key` | Denon from any handset, over IP |
| [`receiver.compression`](../../docs/full-remotes.md#set-denon-compression) | `off`, `low`, `medium`, `high` or `auto` in `value` | Denon from any handset, with audio feedback over IP |
| `remote.ir` | No parameters | Learned key with no API equivalent |

The device name, IR destination and per-button command names live in [room settings](../../docs/full-remotes.md#control-method). The [routing design](../../docs/full-remotes.md#one-action-per-tap) keeps room overrides, equipment capabilities, volume limits and approved IR signals separate.

For example, the following entries would be siblings in `buttons` on a receiver profile with `"ip": {"protocol": "denon_avr"}`.

```json
[
  { "id": "mute", "label": "Mute", "polygon": [[5,5],[45,5],[45,45],[5,45]],
    "action": { "action": "remote.key", "key": "mute" } },
  { "id": "bluray", "label": "Blu-ray", "polygon": [[50,5],[130,5],[130,45],[50,45]],
    "ip": { "command": "SIBD" } },
  { "id": "light", "label": "Side light", "polygon": [[150,5],[164,5],[164,45],[150,45]],
    "unavailable": "Backlight on the physical handset only." }
]
```

## Trace a real handset

1. Orient and crop a private photo once, remove its metadata and save it as a PNG. Put the PNG and the saved [Labelme](https://github.com/wkentaro/labelme) JSON in the same folder. Draw a polygon for each key and label it with a stable ID such as `select`. The importer reads the saved file directly. It checks the filename, dimensions and embedded image bytes when present, then rounds the vertices to whole pixels.
2. Choose a new folder under an ignored location. For example, from the repo root with a photo and trace already in `build`, run

```powershell
python -B -m desktop.remotes trace build/lg.json build/lg.png build/private-remotes/my-tv --name "My TV" --device tv --like modules/image_remote/profiles/lg-ai-mr26ga-us/profile.jsonc
python -B -m desktop.remotes preview --profiles build/private-remotes --out build/private.html
```

3. With `--like`, matching button IDs inherit the selected profile's labels and assignments for the same device role. The importer draws a new `face.svg` with the traced polygons and their labels. The PNG stays in the tracing folder. Check the labels on narrow and concave keys. You can refine the vector drawing and update the digest without retracing the buttons. Omit `--like` to start with all keys unassigned. The importer refuses to overwrite an existing profile. Inspect the result and edit the new JSONC file. Treat the resulting HTML as private too.

## Use the profile reader

The [Rust reader](../../rust/app/policy/src/documents/profile/packed.rs) accepts two kinds of input. Use an editable source to validate the complete set of buttons, resolve IP commands and retain catalog provenance during a preview. An installed map has no protocol declarations, visibility tags or private assignments. A malformed installed map cannot fall back to the editable reader.

The [product reader](../../rust/app/config/src/handsets.rs)
accepts a JSON value through `handsets::parse` or the bytes of an installed
map through `handsets::installed`. Check the actual image against the
reported metadata before use.

For hit testing alone, copy [touch-regions](../../rust/libs/touch-regions/).
It needs integer vertices, region IDs and end offsets. The default
borrowed layout works without heap storage. Select the `alloc` feature
for an owned `IndexedLayout` with a bounding box per polygon. The product's
`Profile::hit` returns an optional zero-based index. A gap or an exact
edge returns `None`. Check that the current action is available before
sending a command.

Use `handsets::bind` for a role's equipment, revision and button
overrides. Keep its visibility decisions aligned with the original
button order. After checking the input digest, pass the original
document, SVG and selection to [handset_artwork::map::selected_art](../../rust/libs/handset-artwork/src/map.rs).
It validates the SVG structure and dimensions with roxmltree and filters
the drawing and keys together. Update the image digest if the bytes
changed. A gallery can use `handset_artwork::map::prepare` with its hidden tags.

Run `ctest --test-dir build -C Release -R "^(remote_|regions_compare)" --output-on-failure`
after building the tests and checker. The full build compares projected
outlines and hits to independent calculations for the supplied layouts.
