# Webmin on the puck

Use the [live room](../../docs/live-room.md) on the board or in ESP-EMU. The [room server](../../rust/app/product/src/admin/web.rs) serves the [dashboard](room/) and handles [sign-in](#private-settings) on the configured Wi-Fi. The password is generated when the device first connects. No desktop server interprets requests.

The [offline update rehearsal](../../desktop/firmware/README.md#temporary-lan-administration) has a separate temporary listener, simulated Wi-Fi and a public test login. Its setup editors and single-change approvals are described below. The public test login is excluded from room builds.

The [network policy](../../rust/app/policy/src/network.rs) validates the current lease. The [Webmin package](../../rust/app/webmin/src/) owns login, request limits and typed routes. The [HTTPS adapter](../../rust/app/product/src/admin/) owns credentials, sessions for the current listener and response delivery. See [the request path](../../docs/rust-modules.md#from-an-https-request-to-a-reply). The [setup listener](../../rust/app/product/src/trial/portal/) is specific to the rehearsal. [web](web/) contains the browser code and icon builder. Both [ESP-IDF](../../hardware/main/CMakeLists.txt) and the [offline simulator](../../desktop/firmware/pack.mjs) read assets from that directory. [tests](tests/) covers access policy, the room editor and dial input.

## Display theme

The [sign-in page](web/webmin.html), upload and firmware comparison use the puck's [display theme](../page_config/README.md#dial-themes). To change the running simulator, [edit the display in webmin](../../desktop/firmware/README.md#edit-the-display-in-webmin) or change `theme` in [`display.jsonc` on the USB drive](../../desktop/firmware/README.md#usb-wheel-settings). To change the factory template, edit [src/defaults/display.json](../../src/defaults/display.json) and [rebuild the image](../../desktop/firmware/README.md#signed-firmware-updates). For example, copy just the `display.theme` object from the [amber example](../../display.example.json).

The [adapter](../../rust/app/webmin/src/theme.rs) accepts a validated `puck_dial::model::Theme`. It resolves the optional fills once for both LVGL and CSS. Only numeric RGB and pixel values enter the stylesheet. The P4 serves the [same CSS](web/webmin.css) the virtual PC uses, plus Montserrat Medium and the dial symbols from LVGL. Both fonts and their licenses are embedded at build time. The firmware stores the full Montserrat file and [public scripts](web/pack_scripts.py) with gzip compression. Webmin sends them directly from flash with `Content-Encoding: gzip` so the browser does the decompression. The browser needs no internet connection.

The [icon builder](web/dial_icons.py) reads the private-use characters from LVGL's symbol header and extracts them from its Font Awesome 5 source font. It names the subset Puck Symbols. The SVG renderer keeps the firmware's text intact, including labels that mix symbols and words. CSS selects the symbol font only for private-use characters. The signed simulator embeds the same generated WOFF file as a data URL. Changing the page or refreshing the live view sends no artwork.

| Puck roles | Webmin usage |
| --- | --- |
| `text`, `secondary`, `accent`, `warning` | Labels, help text, active controls and errors |
| `background`, `button`, `highlight`, `on_accent` | Page, controls, proposed build and primary button text |
| `track`, `border` | Empty meters, input outlines and separators |
| `fonts.label`, `fonts.scene`, `fonts.readout` | Controls, headings and versions, remaining session time |
| `button_radius`, `progress_height` | Control corners and thickness of progress indicators |

An allowed client can request `/`, `/webmin.css`, `/dial.js`, `/knob.js`, `/display.js`, `/ring.js`, `/pages.js`, `/scenes.js`, `/room.js`, `/device_choice.js`, `/ha.js`, `/settings.js`, `/webmin.js`, `/Montserrat-Medium.ttf`, `/dial-icons.woff`, `/OFL.txt` and `/FontAwesome-LICENSE.txt` before signing in. The [page handler](../../rust/app/product/src/admin/web.rs) supplies only the public interface, time remaining and appearance. All asset requests pass the station, peer, host and origin checks. The [browser client](web/webmin.js) keeps the grant in memory for one change. A lost upload reply triggers one read-only status request. The dial owns the final decision.

In the offline update rehearsal the listener runs on the emulated chip's loopback interface. The virtual PC shows the same styling and adds test controls. Opening the simulator file on Windows does not expose a web server on the PC or LAN.

## Home Assistant

**Find Home Assistant** requests `GET /api/ha-search` in the authenticated settings window. The [P4 search](../ha_discovery/README.md) returns names and local addresses. The server rechecks the station and session before returning results. The request carries no Home Assistant token and leaves the change grant available.

**Check saved links** requests `GET /api/ha-check` in the same window. The puck reads the approved [switch and light assignments](../ha_enrollment/README.md#webmin-enrollment) once. Each result shows the saved entity and its state. Editing the form does not redirect the check. You can still review and apply a pending edit afterward.

The [private enrollment editor](web/ha_editor.js) uses the same session, single change grant and local approval as wheel edits. The [account module](../ha_enrollment/README.md) owns the server, sealed long-lived token and switch assignments. Webmin and [the USB settings](../ha_enrollment/README.md#shared-account-settings) share a single account record and approval screen. The live `home_assistant.jsonc` shows the server and assigned switches. A separate one-use entry file accepts a token. Neither editor reads the saved token back.

## Private settings

On a fresh connected puck, open **Settings > Network info**. A local
[password card](../../rust/app/product/src/lvgl/admin.rs) reveals the password
for 30 seconds. Browser gestures and the exported drawing commands cannot
open or read it. [First-run steps](../../docs/live-room.md) apply to the board
and ESP-EMU.

The [P4 generator](../../rust/app/profiles/src/account.rs) selects 20 independent characters from
a 32-symbol alphabet. Hyphens are for readability. The verifier compares
one SHA-256 digest of the normalized input using Mbed TLS. This is a random
100-bit credential. Do not use this verifier for human-chosen passwords.

The [private store](../../rust/app/product/src/platform/store.rs) keeps one
device-wrapped copy for local recovery. It is absent from the public wheel,
drive templates and browser assets. Wrapping protects against accidental
exposure. Full physical flash access is outside this protection. ESP-EMU also uses Windows DPAPI
for its flash snapshot.

## Live room sessions

The [live server](../../rust/app/product/src/admin/web.rs) listens on HTTPS port
18443 for the configured station. Login and setup share a rate limit. A
wrong entry delays the next check by 1, 2, 4, 8 and then 10 seconds. An
early request receives HTTP 429. Cookies are Secure, HttpOnly and
SameSite=Strict. Background tabs stop polling. Sessions expire after 15 minutes without requests. Pairing
requires password confirmation and closes after five minutes. The puck
generates and retains a self-signed certificate across reboots.

### First sign-in and room checks

The [room guide](room/guide.js) moves the existing device forms into a
dialog and returns them when leaving a step. The first-use banner is
optional. A locked dashboard reports `guide.mode` only. The modes are
`start` for a blank room, `resume` for a saved, unfinished checklist and
`available` for a completed guide or an existing room.

During setup the owning browser receives `selected`, `devices` and
`revision`. Use [`POST /api/guide`](../../rust/app/product/src/board/guide.rs)
with the latest revision. Send `action` set to `plan` or `finish` with
a `selected` object of booleans named `denon`, `tv`, `shield` and
`home_assistant`. Only the checklist is saved. Finishing must match the
previous selection. It cannot pair, remove or control equipment. The
browser then closes setup through `/api/allow-pairing`.

**Forget connection** shows the device and its saved address when
available. The form sends `device` and the `guide.revision` shown at
confirmation to `POST /api/forget`. A changed pairing, edited settings or
reopened setup window invalidates that request even at the same address.
After a conflict, check the new connection before deciding again. The
puck never retries a removal automatically.

`check` takes a revision and returns the [current assignments](../../rust/app/equipment/src/guide.rs),
device status and switch roles. It reads an in-memory snapshot. The
separate `scene-inputs` operation requests the Denon source list only on
demand. The [report](room/guide_report.js) distinguishes a conditional
guard from a missing required switch. A fresh reading confirms communication,
without promising that a physical route will work. The [guest check](../../tests/standalone/check_guide.mjs)
exercises sign-in, refusal, partial setup, a changed subnet and later visits.

[Check wiring](../../docs/live-room.md#check-wiring-from-a-phone) uses the
[scene preview](room/scene_preview.js) with setup locked. Its `route`
contains the installed power, source, TV input and playback targets.
Switch targets reference positions in `health.switches` for the same
scene revision. The browser takes current observations from dashboard
updates. It requests the main-zone list only on demand, using the
reported source ID and assignment. All off has no receiver list row.
Changing scenes aborts the pending read and drops the local observation.

### Live settings requests

The [live menu](room/preferences.js) uses the shared display, scene, room
and page forms. The [room owner](../../rust/app/product/src/board/configuration.rs)
checks the active setup owner and revision for `POST /api/configuration`.
Send `open` with a `section` of `display`, `scenes`, `room`, `backup` or
`restore`. The result contains `revision` and `data`. Send the unmodified
revision and literal JSON `draft` string with `preview` or `review`. A
review also includes a per-request alphanumeric `request` value. Use the
same value for `status` or `cancel`. The approval expires with the setup
window or after two minutes. Browser input cannot reach the local controls.

The [validator](../../rust/app/config/src/editor/document.rs) accepts one
versioned backup envelope with `format` set to `media-puck-settings-v1`
and a complete `wheel`. It requires a null receiver ceiling. The separate
receiver form checks the paired device and old limit. Button-only changes
use `/api/buttons` and the existing page revision. See the
[owner instructions](../../docs/live-room.md#backup-and-restore) and
[guest coverage](../../tests/standalone/check_settings.mjs). The temporary
port and one-use login described below belong to the signed rehearsal.

### Live firmware requests

The [phone controller](room/firmware.js) uses the same session and setup
window. On signed builds, send a JSON object to `POST /api/firmware` with
`action` set to `open` to read the running version and slot capacity.
`begin` takes a byte `size`, the selected file's `sha256` (64 lowercase
hex digits) and an alphanumeric `request` of 12 to 64 characters. The puck returns a matching code for the local upload prompt.
Use `status` or `cancel` with the same `request`. Only the owning session
and window can query that request. Cancelling after installation starts
cannot reverse the local decision.

Local permission yields a `transfer` value, `block` limit and next
`offset`. Send exactly one block or the remaining tail to
`POST /api/firmware-image` as `application/octet-stream` with
`X-Puck-Transfer` and `X-Puck-Offset`. The [session table](../../rust/app/webmin/src/session.rs)
authenticates the cookie before reading the bounded body. The
[owner](../../rust/app/product/src/board/firmware.rs) checks the grant
before handing off the writer for that block. Only the expected receipt
advances the phone. Check status after a missing reply. Never resend
an ambiguous request automatically.

Withdrawing the initial prompt also cancels a grant arriving in the
same reply. Hiding the phone page during transfer stops further blocks.
The phone tries to cancel the original request, including after a stale
receipt. If the network is gone, cancel on the puck or wait for expiry.
After a local Install decision the phone follows verification through
the status endpoint. If the last block reply is lost, the same request
may already be in `verifying` or `restarting` when status arrives.
Webmin hides upload progress and follows the result without sending
another block or cancellation. Earlier blocks still need the expected
offset and transfer ID. The [browser checks](tests/check_firmware.mjs)
run the approval dialog and uploader together.

On the final block the puck checks both length and digest against
`begin` before offering Install. A mismatch ends the transfer in `failed`.
When `state` reaches `review` the phone also checks the returned length
and digest before displaying the versions and requesting a decision. The local panel owns Install and runs signature verification
before reboot. See [live update checks](../../docs/firmware-updates.md#signed-live-test).

## Network boundary

[Portal](../../rust/app/product/src/admin/mod.rs) opens only HTTPS on port 8443. Supply a device-specific certificate and matching private key. A self-signed certificate is fine once the owner can verify its fingerprint on the dial and establish trust on the PC. The SDK example keys are public and are confined to the loopback trial.

- [Read the station](../../rust/app/product/src/platform/station.rs) from `WIFI_STA_DEF`. Capture its interface, associated SSID, IPv4 address and netmask at opening. Missing association, wrong SSID, missing address, empty mask or a non-contiguous mask prevents opening.
- Bind [the server interface](https://docs.espressif.com/projects/esp-idf/en/stable/esp32p4/api-reference/protocols/esp_http_server.html) and check `getpeername` against the derived subnet on every request. Ignore forwarding headers. Apply the IPv4 rule to mapped IPv6 addresses and deny native IPv6. Restrict Host to the bound IP and port. Require the exact HTTPS Origin on all writes. A status GET can omit Origin but still requires the session.
- Check the current station against the opening snapshot. Stop the listener on disconnect, an address or network change, manual closure, expiry or reboot. Reopening requires a local action. Clients on the same subnet, including wired clients, still need the password. Keep WAN forwarding and guest routing disabled. An SSID by itself does not authenticate a computer.

## Certificate comparison

The live listener and the [OTA rehearsal](../../rust/app/product/src/trial/portal/server.rs) share the [fingerprint helper](../../rust/app/product/src/admin/certificate.rs). It decodes the first certificate in the PEM chain and computes SHA-256 over its DER bytes. In the room choose [Identity and access](../../docs/live-room.md#identity-and-access) on the local panel. A change of login keeps this identity. A factory reset replaces it. The [server](../../rust/app/product/src/admin/sdk.rs) retains the exact certificate and key buffers until shutdown.

In the [simulator comparison](../../desktop/firmware/README.md#compare-the-server-certificate), the [virtual PC](../../rust/app/product/src/trial/portal/server.rs) makes a separate ESP-TLS connection with the test CA and hostname check. It reads the peer leaf from that handshake before sending any password. The check runs in the signed rehearsal image. It does not verify a physical board.

## Login and lifetime

The live dashboard uses `POST /api/login`. Its [session table](../../rust/app/webmin/src/session.rs) allows six browsers. A seventh sign-in retires the oldest login. Sessions expire after 15 minutes of inactivity. Replacing a login or signing out releases its controls and setup grants. The next request removes expired logins. A listener restart requires signing in again. The `GET /api/ready` probe does not extend a login. The [room owner](../../docs/rust-modules.md#setup-and-browser-ownership) sees only a separate per-login identifier. The HTTPS task keeps the cookie.

### Update rehearsal

[The policy](../../rust/app/webmin/src/access.rs) uses a monotonic clock. Keep one `Window` and `LoginLimit` across local openings. Only one sign-in can own the hour-long window. Login cannot extend it.

1. `POST /api/session` checks a password only when the global cooldown has ended. Each wrong answer returns HTTP 401 and a `Retry-After` value of 1, 2, 4, 8, then 10 seconds for each further failure. The wait begins after verification finishes.
2. Before that deadline, even a correct answer receives HTTP 429 and the remaining whole seconds rounded up. No hash runs and the wait cannot be extended by repeated clicks. Switching computers or reopening the listener cannot clear it. Success resets the delay to one second. A reboot clears the in-memory counter and leaves administration closed.
3. A successful sign-in returns a random session and a one-use grant. An accepted [display edit](#display-editor), [button edit](#page-buttons), [scene edit](#scenes), [room edit](#room) or `POST /api/firmware` consumes it. The session still permits `GET /api/firmware` after a lost reply. Only the dial can approve installation.

The HTTP server serializes login and grant checks. The owner opens the [listener](../../rust/app/product/src/admin/mod.rs) from a worker and stops it outside the HTTP task. Wait for stop to return before releasing the upload context. The [test network](../../rust/app/product/src/board/cable.rs) demonstrates the lifetime and supplies simulated addresses only after a real loopback peer check.

## Live view

[Live sharing](../../desktop/firmware/README.md#watch-the-running-dial) is a local choice after login. The virtual PC follows automatically. The separate HTTPS page has a **Watch dial** button. Authenticated `GET /api/live` returns 204 until local sharing starts. After that it returns one JSON array of SVG drawing commands and an ETag. Supplying the last tag in `If-None-Match` returns 304 with no body while the picture stays the same. The settings and update routes are unavailable while sharing.

The LVGL task draws the current face with the same page function as the panel. The portal keeps only the latest frame. A reader copies it under a short lock and sends after releasing the lock. The simulator models the client using a persistent TLS connection on the P4.

Only **Allow control** on the puck enables input. The [browser](web/dial_svg.js) sends an authenticated `POST /api/live` with the current `X-Puck-Input` version and an `X-Puck-Gesture` header. A touch sends `touch x y endX endY` in 466 x 466 dial coordinates using the version from pointer down. No body or upload grant is needed.

The [knob](web/dial_knob.js) tracks signed movement around the center. Each six degrees is one step. Grabbing the rim cancels an unfinished swipe and blocks screen gestures until release or cancellation. Dragging through the hub resets the angle reference. Each wheel event uses the pointer coordinates relative to the two visible circles. Inside the screen a scrollable list owns the wheel, even at either end of its range. Over the rim, or anywhere on a page with no scroll range, the wheel turns the knob. Arrow keys on the focused rim always turn it. Saved and draft previews scroll locally.

Prioritize responsive input in Webmin. Keep the same actions, layout and hit regions as the puck. Fonts, outlines and scrollbar positions can differ slightly. Use the [emulator display](../../docs/live-room.md#code-layout) to examine exact panel output separately.

The [SVG renderer](web/dial_svg.js) keeps the drawing elements in order. A new frame updates attributes in place and replaces the remaining elements if the layout changes. Settings and remote pictures use one scrolling path. A drag measures the screen once and translates the picture or rows and the thumb together. Earlier replies can arrive during a second swipe. Keep one destination and send only the remaining movement after a matching reply. A scrollbar without a clipped list identifies a row-at-a-time menu, where the puck supplies each new set of rows.

The room host mounts the remote artwork and its button polygons together. The browser lights the touched key immediately. The firmware checks the completed gesture and reports the result. A slow key reply can delay the next command while the user keeps scrolling. A change of remote or zoom cancels pending motion. A tap on an unconfirmed view cannot send a key.

A live `turn N` sends one to six signed steps at once. Turns and mouse-wheel swipes share one queue. Only one request can be in flight. Switching between the two discards pending steps from the old target. The HTTPS reply supplies the resulting `X-Puck-Input` version, captured under the display lock. Further steps wait for the matching frame. A local change or lost reply discards leftover turns. Outside the handset viewer, queued turns also expire after 1.2 seconds without fresh movement. The virtual PC uses the emulated P4 clock for this timeout so a slow host or paused simulator does not count as network delay. Never retry an input after a lost reply.

The [board handler](../../rust/app/product/src/admin/web.rs) checks the session mode, version, local contact and coordinates under the display lock. An input or screen power transition invalidates older gestures. Clock updates alone leave the controls valid. HTTP 204 means handled, 409 means the dial changed or a finger is down, 403 means refused and 400 means malformed. The shared [face widget](../../rust/app/dial/src/model/mod.rs) resolves coordinates through the same tap map as local touch. Approval and sharing controls are separate local widgets. The indicator on the puck shows the mode and stops sharing.

## Dial preview

After sign-in, `GET /api/dial` returns the saved drawing commands. [Preview draft](../../desktop/firmware/README.md#preview-the-dial-as-svg) posts the same section body and credentials as the editor to `/api/preview/display`, `/api/preview/pages` or `/api/preview/scenes`. The P4 runs the USB validator, draws a temporary copy of the startup face and returns drawing commands for Home, [Favorites](../page_config/README.md#favorites), Scenes, Keypad, Settings and [Network](../page_config/README.md#network-info), including a Home view for each scene with overrides. Invalid drafts return HTTP 422 without replacing the previous preview. No preview stages a change or consumes the grant. Review submits the current editor contents for fresh validation.

## Display editor

The [form and JSON editor](web/settings_editor.js) runs on both the HTTPS page and the simulator's virtual PC. Both call the same [portal](../../rust/app/product/src/admin/mod.rs). The application provides the [settings callbacks](../../rust/app/product/src/admin/web.rs). The portal treats their proposal as opaque data.

- `GET /api/display` requires `X-Puck-Session`. The response contains just the current display object. Private connection settings and the rest of the wheel stay on the puck.
- `POST /api/display` requires the session, the same `X-Puck-Upload` grant as firmware, and an `application/json` body of up to 8 KiB. The [wheel store](../../rust/app/storage/src/wheel.rs) replaces only the display input to the USB validator. Invalid settings return HTTP 422. An unchanged display returns HTTP 200. Both leave the grant available.
- A valid change returns HTTP 202 and consumes the grant for all operations. The handler stages the proposed wheel in memory. Stop the server before taking that proposal. Only **Apply** on the dial writes it to NVS and restarts the puck. On a missing reply, check the dial before starting over.

## Page buttons

[Edit buttons](../../desktop/firmware/README.md#edit-buttons-in-webmin) uses the same session, grant, return codes and approval path as the display editor. The combined pages request allows up to 16 KiB, including whitespace. The form removes indentation if necessary. **Edit JSON** sends the text as entered. Each individual USB file still has an 8 KiB limit.

- `GET /api/pages` returns `pages`, `defaults`, `choices`, `labels` and `devices`. The [ring picker](web/ring_picker.js) shares Home action choices with Favorites. Favorites drops the self-link and reserves the center for Back. The [Network page](../page_config/README.md#network-info) contains the layout. Its live readings appear in the dial preview. The [button editor](web/pages_editor.js) uses the [parser's allowed actions](../../rust/app/config/src/pages.rs) and the scene labels in order. This response contains no scene targets, connection details or switch links.
- `POST /api/pages` takes just the `pages` object shown in JSON view. The P4 combines it with the active wheel and applies the USB file checks, including the restriction on embedded IR timings. Catalog references keep their revision and command. Display, scene and room settings stay in place.
- The browser swaps occupied scene tiles, keypad corners, Settings sections and display options. [Menus](../page_config/README.md#settings-and-generated-menus) edits selection and exit behavior independently for each source. The firmware still checks required navigation, repeated actions and unsupported positions before accepting the proposal.

## Scenes

[Edit scenes](../../desktop/firmware/README.md#edit-scenes-in-webmin) uses the same authentication and local approval as the other editors. `GET /api/scenes` returns an object with the active `scenes` array, available `groups` (ID and label) and `bindings` mapping [named receiver properties](../../docs/json-controls.md#scene-properties) to their form controls. Only the scene array is edited and posted. Private connections and switch assignments stay on the device.

The [form](web/scenes_editor.js) updates the chosen fields and ordered Before setup and After routing groups in each scene. The JSON view also supports list changes, sub-scene references and a [codec rule](../../docs/json-controls.md#conditional-compression). With a rule, the form disables the fixed compression field and preserves the rule through other edits. `POST /api/scenes` checks the complete array against the saved room and button configuration with the USB validator. A preview changes only the drawing copy. It shows the draft names and player icons while keeping the startup snapshot for equipment readings.

## Room

[Edit room](../../desktop/firmware/README.md#edit-room-in-webmin) uses the [same split](../../rust/app/config/src/files.rs) as the USB files. After sign-in, `GET /api/room` returns the public `room` object plus `scenes` containing only IDs and labels for the startup picker. The [form](web/room_editor.js) edits the existing plan. Its JSON view contains only `room`, with no picker data, private links or credentials.

Both POST routes accept that room object. `/api/preview/room` checks it against the other saved settings and returns `{}` on success or HTTP 422 on validation failure. This check leaves the grant available and never runs a scene. `/api/room` validates again. A changed proposal needs local approval and a restart to take effect.

## Phone layout check

Use the [opt-in phone test](tests/phone.mjs) after changing the dashboard,
setup dialog or remote viewer. It needs Node.js 22 or newer, the Playwright
Node package and Chromium or Chrome. The regular script checks below have
no browser dependency. Missing support fails the phone check with a
diagnostic. It never counts a skipped browser as a pass.

With an existing install, make `playwright` resolvable from Node or set
`NODE_PATH` to its parent `node_modules` folder. Use Playwright's installed
Chromium by default. To use a local Chrome executable instead, set
`PUCK_CHROME` to its full path. For example, a one-time PowerShell setup
with npm and an existing Chrome installation can live outside the checkout.

~~~powershell
$tools = Join-Path $env:LOCALAPPDATA 'puck-phone'
npm install --prefix $tools playwright
$env:NODE_PATH = Join-Path $tools 'node_modules'
$env:PUCK_CHROME = 'C:\Program Files\Google\Chrome\Application\chrome.exe'
~~~

From the repo root, run the following offline.

~~~powershell
node modules/local_admin/tests/phone.mjs
~~~

The default loads the shipped HTML and its individual scripts and styles
with fallback fonts. For changes to packaging or fonts, rebuild the P4
image and also run against the fresh [packer](web/pack_room.py) output.
Pass the directory containing `dashboard0.gz` through `dashboard4.gz`
under the product crate's build output. Select the intended build if
multiple profiles are present.

~~~powershell
node modules/local_admin/tests/phone.mjs --packed $assetDirectory
~~~

Each run uses a temporary browser profile. The [fixture](tests/phone_room.mjs)
intercepts page requests with synthetic readings, setup already unlocked
and one anonymous TV remote. The test checks the dial and four tabs at
360 by 740 before scrolling, then a setup choice, scrolling and focus
return at 320 by 480. On the same small screen it holds a backup preview
across a second visit, dismisses a setup prompt during a delayed reply
and checks a rejected password followed by a successful unlock. The
[editor checks](tests/preferences.mjs) also reverse the order of section
requests, reopen the dialog and confirm that an older backup cannot download.
The [firmware viewer test](../../tests/standalone/check_view.mjs) runs
these checks with the bundled script from the emulated P4.
At 720 by 390 it closes the viewer before releasing
held artwork, checks that it stays closed, and restores a scrolled remote.
At 320 by 480 it also marks a stable picture and checks the planned
action and screen marker in the downloaded room comparison.
The four navigation taps and one equipment Back must be the only inputs.
The test waits for UI and response events. On failure it prints the path
to a viewport PNG in the temporary directory. Use `--screenshot path.png`
to request a capture on success too. These checks do not exercise device
authentication, radio behavior or physical touch.

## Verification

The standard desktop CTest build includes the eight Webmin script tests
when CMake finds Node.js 22 or newer. From the configured build directory
run `ctest -C Release -R "^webmin_" --output-on-failure`. For just the
[dashboard test](tests/check_dashboard.mjs), run
`node modules/local_admin/tests/check_dashboard.mjs` at the project root.
It delivers a newer Cast frame while the dashboard is still paused, replaces
a preview while a read is outstanding, and checks the omitted switch count.
These checks run the actual scripts with local data and no browser.
Use the P4 tests for the firmware, HTTP and equipment side of the same flows.

- [Theme tests](../../rust/app/product/tests/settings.rs) compare CSS variables to JSON settings, including sparse overrides.
- [Station tests](../../rust/app/policy/src/network/tests.rs) exercise subnet boundaries and interrupted joins. [Access tests](../../rust/app/webmin/src/access.rs) check exact retry deadlines. [Live request tests](../../rust/app/webmin/tests/requests.rs) exercise the same login and routing code as the board.
- [Login tests](../../tests/standalone/check_access.mjs) exercise local reveal, sign-in, rate limiting, persistence and separate device identities.
- [Page restore tests](tests/check_pages.mjs) cover individual pages, shortcuts, reordered menus and cancellation.
- [Room form tests](tests/check_room.mjs) cover custom groups, absent delays and switching to a minimal document.
- [Display, button, scene and room tests](../../desktop/firmware/tests/updates/check_web_display.mjs) exercise validation, denial, cancellation, one shared write, a restart, and agreement between HTTPS and the live USB file. They check edits in both directions, reject missing exits, repeated assignments and raw IR, and tap a moved IR button on the running dial.
- [Knob tests](tests/check_knob.mjs) exercise two revolutions each way, both frame and reply orderings, local interruption and loss of a reply. [Live P4 checks](../../desktop/firmware/tests/updates/check_live.mjs) verify the signed step range and version returned by the HTTPS server.
- [P4 checks](../../desktop/firmware/tests/updates/check_lan.mjs) compare the TLS peer and dial fingerprints, verify the SDK certificate when `IDF_PATH` is set and check the sign-in page, stylesheet parity with the booted P4, guest refusal, typed passwords, rate limits across reopen, a Wi-Fi change and rejected uploads. [Signed update checks](../../desktop/firmware/tests/updates/check_ota.mjs) exercise staging and recovery after reply loss.

[ADMIN-02](../../docs/backlog.md#on-device-webmin) and [FW-04](../../docs/backlog.md#firmware-updates) track physical Wi-Fi and signed update checks on the same server.
