# Media Puck with live equipment

The physical board and ESP-EMU run the [same room controller](../rust/app/product/src/board/controller.rs).
It owns the dial, Webmin, JSON settings, device clients and credentials. On a physical
puck the phone talks directly to the puck. There is no room service to install.

For outages, see [what recovers by itself](network-recovery.md).
The puck keeps retrying Wi-Fi after a long outage. Check **Network** on
the dial for progress and the current Webmin address. A new lease ends
the old session. Sign in again and reopen setup only when needed.

Reserve the receiver's address in DHCP if you can. The puck checks the
model on a new connection. It can still
[confuse two receivers of the same model](network-recovery.md#a-different-receiver-at-the-saved-address).
If a press loses its reply, check the equipment before trying again.
The puck will not replay the press. HEOS can rejoin a running comparison
after a server restart. Lease loss ends the recording. Start a new
comparison and choose **Start** again for Cast.

## Start the emulator

Use the **Media Puck** desktop shortcut or run `.\run.ps1`
from a configured checkout. The local screen opens at <http://127.0.0.1:18442/>.
On the local display, the mouse wheel over the face sends a swipe. The
firmware can ignore it, for example on Home. Scroll on the rim or in unused
window space to turn the knob. The output log, USB editor and a scrollable
page keep their normal scrolling outside the puck.

In Webmin, scrolling over the face moves a list or full remote, even at the
ends where further scrolling has no effect. On other pages, including Home,
it turns the knob. Both displays let you scroll on the rim or drag it to turn.
The panel log comes from the firmware. This build can operate real equipment.

On a fresh development machine, follow [Build and check](../desktop/firmware/README.md#build-and-check)
to prepare ESP-IDF, the Waveshare component, ESP-EMU and Node. Install the
[pinned web packages](../third_party/README.md) and run these commands once.

```powershell
.\desktop\firmware\build.ps1 -LiveRoom -Check
.\desktop\firmware\install.ps1
```

`-Check` uses isolated test equipment. It does not load your saved room.
The first launch needs one connected Wi-Fi adapter. During development, changing
firmware sources or the factory JSON starts a rebuild. When the new firmware differs, the emulator
restarts and ends browser sessions. Failed builds and identical images keep
the current session running. Check `build/emulator/reload.log` for errors.

## Find Webmin and identify the build

1. Open **Settings > Network info**. The first connected boot opens this page.
   It shows the Wi-Fi name, IP, Webmin address and a build line.
2. Tap **Tap puck to show password** on the local display. Tap again to hide it,
   or wait 30 seconds. The four groups can be typed without spaces or hyphens.
   Webmin cannot display the password.
3. Open **https://PUCK-IP:18443/** at the address on the dial. The emulator
   also has an **Open Webmin** link. Each puck creates its own self-signed
   certificate. Expect a browser warning on first use.
4. To connect a phone to the emulator, select **Share on Wi-Fi** and approve
   the Windows firewall prompt, or use **Media Puck - Share Webmin**. The local
   display and virtual USB controls stay on loopback. The temporary firewall
   rule covers only the current adapter, local IP, subnet, process and port.
   The emulator stops if the Wi-Fi network or address changes.

The [device password](../modules/local_admin/README.md#private-settings) is generated once and survives restarts. Save it in your password manager if you like. The login accepts lowercase, spaces and omitted hyphens. The old prototype's
settings, passwords and pairings are never loaded. On this first run, pair again.
Sign out when finished. Webmin checks for changes while the dashboard is visible.
A background tab stops polling. After 15 minutes without requests, or after a
puck restart, Webmin asks you to sign in again.

## Connect the room

Open **Pair equipment** in Webmin, confirm the password to unlock setup for
five minutes, and use **Scan for devices** or enter a local IPv4 address.
Discovery reads advertisements. Selecting a device is a separate action.

- **Denon** verifies the model and reads the main zone. Volume and mute stay
  disabled until you choose a ceiling under **Volume limit**. Confirm the
  actual listening level before enabling it.
- **LG** requests approval on the TV. Leave the TV on the intended network,
  accept the prompt there, and wait for confirmation. The session keeps an
  input socket open for button presses. The television chooses what to show
  in its prompt.
- **Shield** uses Android TV Remote Service. Request a code, type the code
  shown on the TV and confirm. The active app and receiver input determine
  whether the shared navigation buttons can follow the player.
- **Home Assistant** uses the [token form](#connect-home-assistant). Other
  equipment has its own connection. Only actions with an HA dependency wait
  for it.

The dial also has **Settings > Pair equipment** for discovery and simple
approvals. Use Webmin for codes, tokens and replacing saved links.
Pairing changes take effect in the running room. Closing setup, signing out or
opening setup in another browser cancels pending approval requests. A change
of network or a saved settings revision also invalidates pending work.
Search again before approving. A search started on the dial can use your
current Webmin setup window. The password and any code stay private.
Replacing a saved receiver requires its current address and clears the
old receiver's volume limit. Confirm a suitable limit on the new one.

## Connect Home Assistant

Select the advertised server or enter its origin. Use HTTPS when available.
Sending a token to an HTTP server requires explicit consent. Create a long-lived
access token in your HA profile and enter it in the form. Choose the switch,
light and scene assignments and review the reported states before saving.

Verified HTTPS needs a valid clock. The physical puck requests an NTP
server from DHCP. If the router does not supply one, set `wifi.time_server`
in [Wi-Fi setup](../modules/wifi_settings/README.md#file-format).
A refused token stops automatic polling. Restore access and select
**Refresh** or save a replacement token.

A plain HTTP token is bound to the approved server, SSID, subnet and mask.
Enter it once more for an older HTTP account. A new puck IP on that same
network is fine. A different server at the same address could still read
the token. Prefer [verified HTTPS](network-recovery.md#home-assistant-access).

On USB, edit `home_assistant.jsonc` and supply the token separately in
`home_assistant_token_entry.json`. The public settings contain entity IDs.
The private credential is wrapped and the entry template is restored after
a successful import. See [switch actions](switch-subscenes.md).

## Use the dial

Tap the center for the selected player's Play/Pause. Use the remote button
for a named handset. Presses on that handset target it directly. A shared
player key checks the active route before sending. When using the optional
**Watch Cast** control, a route change stops progress monitoring. This reader
cannot start an application or playback.

**Remote layouts** shows the [handset library](full-remotes.md).
Choose a controller, its handset, API or IR mode, and any per-button changes.
**Edit buttons** works on the same page definitions as the dial. Previewing a
change leaves the running dial and USB files alone. Applying it saves the
edited pages. Reopen the editor if another tab saved a newer version.

**Restore defaults** asks for confirmation on the Settings page. It resets
the public wheel, including the volume ceiling and stock remotes. The Webmin password,
Wi-Fi and equipment pairings are kept.

## Run a scene

Open the scene picker at the bottom of Home. The scene lists the selected
receiver input and the switch actions defined in [room settings](json-controls.md).
Use **Check scene inputs** in Webmin to compare assigned sources against the
receiver before starting a scene. Switching sources can leave shared outlets on.
Cancel stops subsequent steps. An action already sent may still take effect.
Download a scene report to see the most recent 96 observations and decisions.
The history is cleared on reboot.

## Compare the TV and receiver

**Compare TV and receiver inputs** marks a starting point and shows the
latest readings from each device. Use **Check picture settings** with one
LG setting at a time. Compare the original, changed and restored value on
the same input. This test only reads the TV.

## Check Denon audio settings

Compare the reported fields against the receiver's INFO screen. Start
**Record receiver readings** for a minute of status samples. **Compare HEOS
playback** optionally connects to the HEOS player at the same receiver address.
**Review readings** displays the timeline in the browser. **Save JSONL** exports
it for offline analysis. No audio, URLs or track titles are captured.

## Edit settings

On hardware, [protected storage](../hardware/release/README.md) must be provisioned before saving credentials. Use **Setup & updates** to offer the USB drive. Edit the live
JSONC files, eject and review the changes on the puck. Wi-Fi provisioning
uses `wifi_password_entry.json`. The local setup screen stays available
even when the station cannot connect. See the [Wi-Fi format](../modules/wifi_settings/README.md).

In ESP-EMU use **USB settings** on the local panel. Saving an edit reboots the
guest for import. Templates are read-only. The Windows user account protects
the virtual flash and drive together at `%LOCALAPPDATA%\MediaPuck\ESP-EMU\controller.dpapi`.
The controller uses a fresh pre-release profile. It leaves the original
`flash.dpapi` untouched. Set up Webmin and pair devices on the new puck.
The firmware stores the selected bank and a digest of its exact contents
together. If the pack is damaged, it checks the previous approved pair
and leaves the editable files available for repair.
There is no checkout USB directory. Use the panel to download a file, replace
one, or add a handset. Never share a flash snapshot or a filled credential file.

## Firmware updates

For a development build the source watcher reloads the new firmware. This
ends browser sessions and keeps the protected flash. The [offline update
exercise](firmware-updates.md) covers USB file copy, the USB tool and browser
upload using disposable equipment. The live Webmin server has no firmware
upload route yet. Physical USB and recovery checks are tracked in the
[backlog](backlog.md#firmware-updates).

## Code layout

- The [board](../rust/app/product/src/board/mod.rs) supplies Wi-Fi, flash and USB.
  The [virtual peripherals](../rust/app/product/src/device/emulator.rs) supply a virtual station,
  entropy and storage to the same controller.
- The [emulator host](../desktop/firmware/host) runs ESP-EMU, connects the display,
  GPIO and local disk, and relays network bytes. TLS, login, discovery and device
  commands run in the P4. Node runs the emulator. Python is used for SDK builds,
  tests and optional stand-alone diagnostic tools.
- [Webmin](../modules/local_admin/room) runs in the browser. It handles immediate
  touch feedback and scrolling. Firmware selects the action and reports the result.
- [Tests](../tests/standalone) supply independent protocol peers on loopback.
  They never require an actual receiver, television or account.
  [Editor checks](../tests/standalone/check_editor.mjs) compare the running dial
  and USB files before and after preview, save and restart.
