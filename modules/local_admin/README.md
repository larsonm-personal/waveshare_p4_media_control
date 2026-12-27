# Temporary web administration

The [signed P4 simulator](../../desktop/firmware/README.md#temporary-lan-administration) runs the HTTPS listener, checks passwords and stages display edits, page bindings, scene changes, room settings or firmware. Its Wi-Fi connection and clients are simulated. The factory board image leaves web administration off. It has no provisioned Wi-Fi settings, server key or admin password.

The C++ files here handle access, HTTPS and requests. [web](web/) contains the browser code and icon builder. Both [ESP-IDF](../../hardware/main/CMakeLists.txt) and the [offline simulator](../../desktop/firmware/pack.mjs) read assets from that directory. [tests](tests/) covers access policy, the room editor and dial input.

## Display theme

The [sign-in page](web/webmin.html), upload and firmware comparison use the puck's [display theme](../page_config/README.md#dial-themes). To change the running simulator, [edit the display in webmin](../../desktop/firmware/README.md#edit-the-display-in-webmin) or change `theme` in [`display.jsonc` on the USB drive](../../desktop/firmware/README.md#usb-wheel-settings). To change the factory template, edit [src/defaults/display.json](../../src/defaults/display.json) and [rebuild the image](../../desktop/firmware/README.md#signed-firmware-updates). For example, copy just the `display.theme` object from the [amber example](../../display.example.json). A second theme in `webmin.local.json` is unnecessary.

The [adapter](../../adapters/display/admin_theme.cpp) accepts a validated `puck::Theme`. It resolves the optional fills once for both LVGL and CSS. Only numeric RGB and pixel values enter the stylesheet. The P4 serves the [same CSS](web/webmin.css) the virtual PC uses, plus Montserrat Medium and the dial symbols from LVGL. Both fonts and their licenses are embedded at build time. The firmware stores the full Montserrat file and [public scripts](web/pack_scripts.py) with gzip compression. Webmin sends them directly from flash with `Content-Encoding: gzip` so the browser does the decompression. The browser needs no internet connection.

The [icon builder](web/dial_icons.py) reads the private-use characters from LVGL's symbol header and extracts them from its Font Awesome 5 source font. It names the subset Puck Symbols. The SVG renderer keeps the firmware's text intact, including labels that mix symbols and words. CSS selects the symbol font only for private-use characters. The signed simulator embeds the same generated WOFF file as a data URL. Changing the page or refreshing the live view sends no artwork.

| Puck roles | Webmin usage |
| --- | --- |
| `text`, `secondary`, `accent`, `warning` | Labels, help text, active controls and errors |
| `background`, `button`, `highlight`, `on_accent` | Page, controls, proposed build and primary button text |
| `track`, `border` | Empty meters, input outlines and separators |
| `fonts.label`, `fonts.scene`, `fonts.readout` | Controls, headings and versions, remaining session time |
| `button_radius`, `progress_height` | Control corners and thickness of progress indicators |

An allowed client can request `/`, `/webmin.css`, `/dial.js`, `/knob.js`, `/display.js`, `/ring.js`, `/pages.js`, `/scenes.js`, `/room.js`, `/device_choice.js`, `/ha.js`, `/settings.js`, `/webmin.js`, `/Montserrat-Medium.ttf`, `/dial-icons.woff`, `/OFL.txt` and `/FontAwesome-LICENSE.txt` before signing in. The [page handler](web_page.cpp) supplies only the public interface, time remaining and appearance. All asset requests pass the station, peer, host and origin checks. The [browser client](web/webmin.js) keeps the grant in memory for one change. A lost upload reply triggers one read-only status request. The dial owns the final decision.

In ESP-EMU the listener runs on the emulated chip's loopback interface. The virtual PC shows the same styling and adds test controls. Opening the simulator file on Windows does not expose a web server on the PC or LAN.

## Home Assistant

**Find Home Assistant** requests `GET /api/ha-search` in the authenticated settings window. The [P4 search](../ha_discovery/README.md) returns names and local addresses. The server rechecks the station and session before returning results. The request carries no Home Assistant token and leaves the change grant available.

**Check saved links** requests `GET /api/ha-check` in the same window. The puck reads the approved [switch and light assignments](../ha_enrollment/README.md#webmin-enrollment) once. Each result shows the saved entity and its state. Editing the form does not redirect the check. You can still review and apply a pending edit afterward.

The [private enrollment editor](web/ha_editor.js) uses the same session, single change grant and local approval as wheel edits. The [account module](../ha_enrollment/README.md) owns the server, sealed long-lived token and switch assignments. Webmin and [the USB settings](../ha_enrollment/README.md#shared-account-settings) share a single account record and approval screen. The live `home_assistant.jsonc` shows the server and assigned switches. A separate one-use entry file accepts a token. Neither editor reads the saved token back.

## Private settings

From the repository root, run the [setup tool](../../desktop/firmware/webmin.py) in an interactive terminal.

```powershell
python .\desktop\firmware\webmin.py
python .\desktop\firmware\webmin.py --check
```

Enter the exact Wi-Fi name, then a separate webmin password twice. The tool writes `webmin.local.json` in the current directory. It prompts without echo, accepts up to 128 UTF-8 bytes and never takes the password as a command argument. Use `--check` to verify a password locally and `--replace` to replace the file. These commands do not provision a board. Keep this ignored file private, including its hash. It stays outside the wheel, exports, factory defaults and signed update files.

The [Wi-Fi connection file](../wifi_settings/README.md) is separate. Its network name must match the admin allowlist for webmin to open. Changing Wi-Fi never rewrites this allowlist. The [empty example](../../webmin.example.json) disables access. Only two settings are accepted.

| Setting | Meaning |
| --- | --- |
| `wifi_ssid` | The station must be associated with this exact Wi-Fi name. Its current IP and netmask determine which computers may connect. The Wi-Fi password belongs to station setup. |
| `password_hash` | A single `pbkdf2_sha256$600000$<salt>$<digest>` record. The salt is 16 random bytes encoded as 32 lowercase hex characters. Those ASCII characters are the PBKDF2 salt. The 32-byte result is encoded in standard Base64. |

The [verifier](credentials.cpp) uses the SDK's PSA Crypto implementation and Mbed TLS constant-time comparison. The work factor follows [OWASP's PBKDF2-HMAC-SHA256 guidance](https://cheatsheetseries.owasp.org/cheatsheets/Password_Storage_Cheat_Sheet.html#pbkdf2). The [public test fixture](../../tests/board/peripherals/webmin.test.json) uses 256 iterations to keep emulation interactive. Only `PUCK_OTA_DEMO` accepts that lower cost. The deployment build still needs timing and watchdog measurements on a real board.

## Network boundary

[Portal](portal.cpp) opens only HTTPS on port 8443. Supply a device-specific certificate and matching private key. A self-signed certificate is fine once the owner can verify its fingerprint on the dial and establish trust on the PC. The SDK example keys are public and are confined to the loopback trial.

- [Read the station](station.cpp) from `WIFI_STA_DEF`. Capture its interface, associated SSID, IPv4 address and netmask at opening. Missing association, wrong SSID, missing address, empty mask or a non-contiguous mask prevents opening.
- Bind [the server interface](https://docs.espressif.com/projects/esp-idf/en/stable/esp32p4/api-reference/protocols/esp_http_server.html) and check `getpeername` against the derived subnet on every request. Ignore forwarding headers. Apply the IPv4 rule to mapped IPv6 addresses and deny native IPv6. Restrict Host to the bound IP and port. Require the exact HTTPS Origin on all writes. A status GET can omit Origin but still requires the session.
- Check the current station against the opening snapshot. Stop the listener on disconnect, an address or network change, manual closure, expiry or reboot. Reopening requires a local action. Clients on the same subnet, including wired clients, still need the password. Keep WAN forwarding and guest routing disabled. An SSID by itself does not authenticate a computer.

## Certificate comparison

The [portal](portal.cpp) parses the exact certificate buffer it passes to the HTTPS server. The [fingerprint helper](certificate.cpp) uses Mbed TLS to select the leaf and PSA Crypto to hash its DER bytes. The portal requires a readable certificate before starting. Supply DER or a null-terminated PEM chain with the leaf first. The dial uses the bound endpoint and all 64 hex digits while the window is open.

In the [simulator comparison](../../desktop/firmware/README.md#compare-the-server-certificate), the [virtual PC](../../tests/board/clients/browser.cpp) makes a separate ESP-TLS connection with the test CA and hostname check. It reads the peer leaf from that handshake before sending any password. Only the simulator enables `CONFIG_MBEDTLS_SSL_KEEP_PEER_CERTIFICATE` for this purpose. No Webmin route supplies a fingerprint. For the physical build, use the browser's certificate viewer and the dial.

## Login and lifetime

[The policy](access.h) uses a monotonic clock. Keep one `Portal` instance across local openings. Only one sign-in can own the hour-long window. Login cannot extend it.

1. `POST /api/session` checks a password only when the global cooldown has ended. Each wrong answer returns HTTP 401 and a `Retry-After` value of 1, 2, 4, 8, then 10 seconds for each further failure. The wait begins after verification finishes.
2. Before that deadline, even a correct answer receives HTTP 429 and the remaining whole seconds rounded up. No hash runs and the wait cannot be extended by repeated clicks. Switching computers or reopening the listener cannot clear it. Success resets the delay to one second. A reboot clears the in-memory counter and leaves administration closed.
3. A successful sign-in returns a random session and a one-use grant. An accepted [display edit](#display-editor), [button edit](#page-buttons), [scene edit](#scenes), [room edit](#room) or `POST /api/firmware` consumes it. The session still permits `GET /api/firmware` after a lost reply. Only the dial can approve installation.

The HTTP server serializes login and grant checks. The owner opens the [listener](portal.h) from a worker and stops it outside the HTTP task. Wait for stop to return before releasing the upload context. The [test network](../../tests/board/peripherals/network.cpp) demonstrates the lifetime and supplies simulated addresses only after a real loopback peer check.

## Live view

[Live sharing](../../desktop/firmware/README.md#watch-the-running-dial) is a local choice after login. The virtual PC follows automatically. The separate HTTPS page has a **Watch dial** button. Authenticated `GET /api/live` returns 204 until local sharing starts. After that it returns one JSON array of SVG drawing commands and an ETag. Supplying the last tag in `If-None-Match` returns 304 with no body while the picture stays the same. The settings and update routes are unavailable while sharing.

The LVGL task draws the current face with the same page function as the panel. The portal keeps only the latest frame. A reader copies it under a short lock and sends after releasing the lock. The simulator models the client using a persistent TLS connection on the P4.

Only **Allow control** on the puck enables input. The [browser](web/dial_svg.js) sends an authenticated `POST /api/live` with the current `X-Puck-Input` version and an `X-Puck-Gesture` header. A touch sends `touch x y endX endY` in 466 x 466 dial coordinates using the version from pointer down. No body or upload grant is needed.

The [knob](web/dial_knob.js) tracks signed movement around the center. Each six degrees is one step. Grabbing the rim cancels an unfinished swipe and blocks screen gestures until release or cancellation. Dragging through the hub resets the angle reference. Each wheel event uses the pointer coordinates relative to the two visible circles. Inside the screen a scrollable list owns the wheel, even at either end of its range. Over the rim, or anywhere on a page with no scroll range, the wheel turns the knob. Arrow keys on the focused rim always turn it. Saved and draft previews scroll locally.

Prioritize responsive input in Webmin. Keep the same actions, layout and hit regions as the puck. Fonts, outlines and scrollbar positions can differ slightly. Use the [emulator display](../../desktop/room_pc/README.md#what-runs-on-the-p4) to examine exact panel output separately.

The [SVG renderer](web/dial_svg.js) keeps the drawing elements in order. A new frame updates attributes in place and replaces the remaining elements if the layout changes. Settings and remote pictures use one scrolling path. A drag measures the screen once and translates the picture or rows and the thumb together. Earlier replies can arrive during a second swipe. Keep one destination and send only the remaining movement after a matching reply. A scrollbar without a clipped list identifies a row-at-a-time menu, where the puck supplies each new set of rows.

The room host mounts the remote artwork and its button polygons together. The browser lights the touched key immediately. The firmware checks the completed gesture and reports the result. A slow key reply can delay the next command while the user keeps scrolling. A change of remote or zoom cancels pending motion. A tap on an unconfirmed view cannot send a key.

A live `turn N` sends one to six signed steps at once. Turns and mouse-wheel swipes share one queue. Only one request can be in flight. Switching between the two discards pending steps from the old target. The HTTPS reply supplies the resulting `X-Puck-Input` version, captured under the display lock. Further steps wait for the matching frame. A local change or lost reply discards leftover turns. Outside the handset viewer, queued turns also expire after 1.2 seconds without fresh movement. The virtual PC uses the emulated P4 clock for this timeout so a slow host or paused simulator does not count as network delay. Never retry an input after a lost reply.

The [board handler](../../hardware/main/webmin/server.cpp) checks the session mode, version, local contact and coordinates under the display lock. An input or screen power transition invalidates older gestures. Clock updates alone leave the controls valid. HTTP 204 means handled, 409 means the dial changed or a finger is down, 403 means refused and 400 means malformed. The shared [face widget](../../src/face.cpp) resolves coordinates through the same tap map as local touch. Approval and sharing controls are separate local widgets. The indicator on the puck shows the mode and stops sharing.

## Dial preview

After sign-in, `GET /api/dial` returns the saved drawing commands. [Preview draft](../../desktop/firmware/README.md#preview-the-dial-as-svg) posts the same section body and credentials as the editor to `/api/preview/display`, `/api/preview/pages` or `/api/preview/scenes`. The P4 runs the USB validator, draws a temporary copy of the startup face and returns drawing commands for Home, [Favorites](../page_config/README.md#favorites), Scenes, Keypad, Settings and [Network](../page_config/README.md#network-info), including a Home view for each scene with overrides. Invalid drafts return HTTP 422 without replacing the previous preview. No preview stages a change or consumes the grant. Review submits the current editor contents for fresh validation.

## Display editor

The [form and JSON editor](web/settings_editor.js) runs on both the HTTPS page and the simulator's virtual PC. Both call the same [portal](portal.cpp). The application provides the [settings callbacks](../../hardware/main/webmin/server.cpp). The portal treats their proposal as opaque data.

- `GET /api/display` requires `X-Puck-Session`. The response contains just the current display object. Private connection settings and the rest of the wheel stay on the puck.
- `POST /api/display` requires the session, the same `X-Puck-Upload` grant as firmware, and an `application/json` body of up to 8 KiB. The [wheel store](../../hardware/main/storage/wheel_store.cpp) replaces only the display input to the USB validator. Invalid settings return HTTP 422. An unchanged display returns HTTP 200. Both leave the grant available.
- A valid change returns HTTP 202 and consumes the grant for all operations. The handler stages the proposed wheel in memory. Stop the server before taking that proposal. Only **Apply** on the dial writes it to NVS and restarts the puck. On a missing reply, check the dial before starting over.

## Page buttons

[Edit buttons](../../desktop/firmware/README.md#edit-buttons-in-webmin) uses the same session, grant, return codes and approval path as the display editor. The combined pages request allows up to 16 KiB, including whitespace. The form removes indentation if necessary. **Edit JSON** sends the text as entered. Each individual USB file still has an 8 KiB limit.

- `GET /api/pages` returns `pages`, `defaults`, `choices`, `labels` and `devices`. The [ring picker](web/ring_picker.js) shares Home action choices with Favorites. Favorites drops the self-link and reserves the center for Back. The [Network page](../page_config/README.md#network-info) contains the layout. Its live readings appear in the dial preview. The [button editor](web/pages_editor.js) uses the [parser's allowed actions](../page_config/page_config.cpp) and the scene labels in order. This response contains no scene targets, connection details or switch links.
- `POST /api/pages` takes just the `pages` object shown in JSON view. The P4 combines it with the active wheel and applies the USB file checks, including the restriction on embedded IR timings. Catalog references keep their revision and command. Display, scene and room settings stay in place.
- The browser swaps occupied scene tiles, keypad corners, Settings sections and display options. [Menus](../page_config/README.md#settings-and-generated-menus) edits selection and exit behavior independently for each source. The firmware still checks required navigation, repeated actions and unsupported positions before accepting the proposal.

## Scenes

[Edit scenes](../../desktop/firmware/README.md#edit-scenes-in-webmin) uses the same authentication and local approval as the other editors. `GET /api/scenes` returns an object with the active `scenes` array, available `groups` (ID and label) and `bindings` mapping [named receiver properties](../../docs/json-controls.md#scene-properties) to their form controls. Only the scene array is edited and posted. Private connections and switch assignments stay on the device.

The [form](web/scenes_editor.js) updates the chosen fields and ordered Before setup and After routing groups in each scene. The JSON view also supports list changes, sub-scene references and a [codec rule](../../docs/json-controls.md#conditional-compression). With a rule, the form disables the fixed compression field and preserves the rule through other edits. `POST /api/scenes` checks the complete array against the saved room and button configuration with the USB validator. A preview changes only the drawing copy. It shows the draft names and player icons while keeping the startup snapshot for equipment readings.

## Room

[Edit room](../../desktop/firmware/README.md#edit-room-in-webmin) uses the [same split](../wheel_files/wheel_files.cpp) as the USB files. After sign-in, `GET /api/room` returns the public `room` object plus `scenes` containing only IDs and labels for the startup picker. The [form](web/room_editor.js) edits the existing plan. Its JSON view contains only `room`, with no picker data, private links or credentials.

Both POST routes accept that room object. `/api/preview/room` checks it against the other saved settings and returns `{}` on success or HTTP 422 on validation failure. This check leaves the grant available and never runs a scene. `/api/room` validates again. A changed proposal needs local approval and a restart to take effect.

## Verification

- [Theme tests](../../tests/config/admin_theme.cpp) compare CSS variables to JSON settings, including sparse overrides.
- [Core tests](tests/test.cpp) exercise subnet boundaries, exact retry deadlines and session reuse.
- [Setup tests](../../desktop/firmware/tests/test_webmin.py) exercise local generation, verification and replacement with temporary credentials.
- [Page restore tests](tests/check_pages.mjs) cover individual pages, shortcuts, reordered menus and cancellation.
- [Room form tests](tests/check_room.mjs) cover custom groups, absent delays and switching to a minimal document.
- [Display, button, scene and room tests](../../desktop/firmware/tests/updates/check_web_display.mjs) exercise validation, denial, cancellation, one shared write, a restart, and agreement between HTTPS and the live USB file. They check edits in both directions, reject missing exits, repeated assignments and raw IR, and tap a moved IR button on the running dial.
- [Knob tests](tests/check_knob.mjs) exercise two revolutions each way, both frame and reply orderings, local interruption and loss of a reply. [Live P4 checks](../../desktop/firmware/tests/updates/check_live.mjs) verify the signed step range and version returned by the HTTPS server.
- [P4 checks](../../desktop/firmware/tests/updates/check_lan.mjs) compare the TLS peer and dial fingerprints, verify the SDK certificate when `IDF_PATH` is set and check the sign-in page, stylesheet parity with the booted P4, guest refusal, typed passwords, rate limits across reopen, a Wi-Fi change and rejected uploads. [Signed update checks](../../desktop/firmware/tests/updates/check_ota.mjs) exercise staging and recovery after reply loss.

[ADMIN-02](../../docs/backlog.md#optional-work) and [FW-04](../../docs/backlog.md#firmware-updates) track private provisioning, the physical listener lifecycle, end-to-end browser checks over Wi-Fi and hardware tests.
