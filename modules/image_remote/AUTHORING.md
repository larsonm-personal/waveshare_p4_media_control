# Remote authoring quick reference

Create `profile.jsonc` and `face.svg` in `modules/image_remote/profiles/<id>/` (puck `remotes/<id>/`). Copy the nearest stock pair.

## Profile

```json
{
  "version": 1, "id": "sample-tv", "name": "Sample TV", "revision": 1, "device": "tv",
  "image": {"file":"face.svg", "width":100, "height":150,
            "source":"Original drawing", "sha256":"REPLACE_WITH_LOWERCASE_SHA256"},
  "ip": {"protocol":"lg_webos"},
  "buttons": [
    {"id":"up", "label":"Up", "polygon":[[20,10],[80,10],[80,60],[20,60]],
     "ip":{"command":"UP"}},
    {"id":"prime", "label":"Prime Video", "tags":["app_shortcut"],
     "polygon":[[10,80],[90,80],[90,130],[10,130]], "ip":{"command":"AMAZON"}}
  ]
}
```

- Folder = profile ID. IDs match `[a-z0-9_-]{1,64}`. Text is printable, nonblank, <=160 bytes. Increment `revision` (1-65535) for layout or meaning changes.
- `device` / optional `ip.protocol` pairs are `tv/lg_webos`, `receiver/denon_avr`, `shield/android_tv`, `disc` (no IP).
- Optional `image.reference` links to the design. Optional `ir` needs `database` = `OpenInfrared`, pinned 40-hex `revision` and exact `profile` path.

## Button

- 1-128 buttons. Require unique `id`, `label`, simple `polygon` (3-64 integer pixel pairs, top-left origin, no overlapping interiors).
- Exactly one of `ip.command`, `action` (e.g. `{"action":"remote.key","key":"select"}`) or `unavailable` (reason). Use the [IP command table](../../rust/app/policy/src/documents/profile/author.rs) and [action vocabulary](../../rust/app/product/src/config/handsets.rs) for supported values.
- Optional `ir.button` is case-sensitive. Override `ir.profile` per key. Explain tentative matches in `ir.uncertainty`. Never copy waveforms.
- Optional physical `tags` are distinct strings from `app_shortcut`, `numeric_keypad`, `color_key`, `secondary_device`, `voice`, `handset_only`, `multi_zone`, `preset`, `broadcast_tv`, `sound_mode`, `disc_specific`.
- Room `remotes.<device>.hide_tags` hides any match. Default `["app_shortcut"]`. Use `[]` for all visible. Keep one visible.

## Checks

Self-contained SVG <=128 KiB. Use integer dimensions 1-8192 and matching `viewBox="0 0 W H"`. Group each key and captions together, e.g. `<g id="key-prime">`. Never nest keys. Entire hidden rows collapse automatically. Wrap the background in `<g id="case">`. For automatic bottom spacing, use a top-level `<g id="footer">` with one plain `<text>` per line, increasing integer `y` and explicit integer `font-size`. Hash final SVG bytes. JSONC <=64 KiB.

Build `puck_remote_check`. Run `python -B -m desktop.remotes check` (add `--archive PATH` for IR), then `python -B -m desktop.remotes preview` to inspect outlines and filters.
