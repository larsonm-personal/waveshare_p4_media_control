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
comparison and choose **Watch Cast** again for Cast.

If a connection to Home Assistant opens slowly, the puck checks that the
command still applies before sending its data. Removing the account in
that gap cancels the pending action. An earlier request may already have
reached Home Assistant. Check the actual state before issuing another
switch, lighting scene or infrared command.

## First Wi-Fi connection

Use a [provisioned board](../hardware/release/README.md#protected-storage).
With no saved Wi-Fi, the puck opens **Setup & updates** after its boot
checks. If the router or password changes, press **PWR** with the dial lit to return there.

1. Choose **Phone setup > Set Wi-Fi > Start**. The puck disconnects from
   its previous network. Wait for the network name and password to appear.
   The private setup network accepts one phone for up to five minutes.
2. On the phone join the displayed `Puck-` network. Include the hyphens in
   its temporary password. Stay connected if the phone warns about internet
   access. Open the HTTPS address displayed by the puck.
3. Tap **Certificate** on the dial and compare all four rows with the
   SHA-256 fingerprint in the browser certificate viewer. Stop on a
   mismatch. Go back on the dial and enter the home Wi-Fi name and password
   on the phone. Leave **Network time** blank for the router default.
4. Select **Review on the puck**. Check the network, optional time server
   and matching digits on the dial. Tap **Save** there within two minutes
   and before the five-minute setup window expires. **Cancel** keeps the
   previous network. The setup network closes and the puck restarts.
   If the browser loses the reply, tap **Check the result** in the
   original tab. Reloading that tab also works if the phone allows
   session storage. A different form cannot recover the code. If the
   original tab is gone or the details differ, cancel on the puck and
   start again.
5. Rejoin the home Wi-Fi on your phone. Use the Webmin address displayed
   under **Settings > Network info**. Saving validates the fields. If the
   router refuses the credentials, return to **PWR** and repeat setup.

A [USB form](../modules/wifi_settings/README.md#file-format) is available
on builds with USB enabled. The normal desktop emulator uses its virtual
network. Only the separate network trial offers the phone setup test.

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
   or wait 30 seconds. Losing Wi-Fi or changing the network address hides
   the password. Tap again when Webmin is available. The four groups can
   be typed without spaces or hyphens.
   Webmin cannot display the password.
3. Open **https://PUCK-IP:18443/** at the address on the dial. The emulator
   also has an **Open Webmin** link. Each puck creates its own self-signed
   certificate. Before entering a password, compare the full SHA-256
   fingerprint in the browser certificate viewer with the
   [local fingerprint](#identity-and-access). If your phone cannot show
   the certificate, use a browser with a certificate viewer.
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

### Identity and access

On the physical screen, tap the password line in **Network info** and
select **Identity and access**. On hardware, **PWR > Phone setup** also
opens these options when the router is unavailable. These controls are
absent from Webmin, including its dial viewer.

- **Webmin certificate** shows the SHA-256 fingerprint of the first server
  certificate. Compare all four rows in order. Colons, letter case and
  spaces in the browser can differ. Stop on a mismatch.
- **New Webmin password** signs out all browsers. Confirm **Replace** and
  read the new password in **Network info**. The certificate, room and
  equipment pairings stay in place.
- **Factory reset** asks twice. **Continue** and **Erase** forget Wi-Fi,
  the Webmin password and certificate, paired equipment, Home Assistant
  assignments and the associated local secrets. The puck restores default
  controls, remote choices and settings. Set up Wi-Fi again on hardware.
  The emulator reconnects to its supplied test network and generates a
  new login. A reset interrupted during storage changes resumes at boot.
  Files outside the managed settings and factory remote profiles remain
  on USB. Firmware and hardware provisioning stay in place. This is a
  logical reset. Revoke any server-side tokens separately.
  A full or damaged USB drive can retain old files even after the puck
  resets. Keep the puck with you until you can check the drive. The next
  handoff must restore both blank credential forms before sharing the
  drive. If that fails, the drive stays offline.
- **Restore defaults** in the normal settings menu only restores the
  public room configuration and keeps access.

## Set up a room

1. At the first Webmin login, tap **Start setup**. Confirm the Webmin
   password to unlock setup for five minutes. An existing room has
   **Room guide** instead. You can also [pair just one device](#connect-the-room).
2. Choose the equipment to include. Tap **Continue** to save this list
   on the puck. Unchecking a device leaves its saved connection alone.
3. Follow the prompts for each device. Use **Find** or type its address.
   Check the model, TV prompt, Shield code or Home Assistant assignments
   before saving. Wait for a fresh reading. **Skip for now** lets you
   continue if the device is unavailable.
4. Under **Make it your room**, review the [settings](#edit-settings).
   Each editor saves separately. Leave volume and mute disabled until
   you can choose a safe limit for the connected receiver.
5. **Check your room** compares the latest readings with the saved
   scenes and switch roles. **Read receiver inputs** requests a list
   from the Denon and flags missing or hidden inputs. These checks
   send no control commands. Confirm the actual cabling, TV inputs
   and listening level separately before running a scene.
6. Use **Back** to fix a link, then **Check again**. **Finish and lock**
   closes setup even if some devices still need attention. You can
   return to **Room guide** at any time.

**Later** closes the guide. Use **Lock setup** to end access immediately.
**Continue setup** resumes at the first selected device without a fresh
reading or at the settings step. The checklist stores no pairing code,
token or draft. If setup expires, unlock it again.
After a router change check that the saved addresses are still correct.
See [network recovery](network-recovery.md) before replacing a link.

## Connect the room

Open **Room tools > Pair equipment** in Webmin, confirm the password to unlock setup for
five minutes, and use **Scan for devices** or enter a local IPv4 address.
Discovery reads advertisements. Selecting a device is a separate action.

- **Denon** verifies the model and reads the main zone. Volume and mute stay
  disabled until you choose a ceiling under **Volume limit**. Confirm the
  actual listening level before enabling it. If the Denon displays 0-98,
  subtract 80 from a numeric listening level to enter dB. Check the
  equivalent shown below the field and again before confirming. On this
  scale 0 dB means 80, well above minimum. Leave controls disabled if
  the level is uncertain. The puck limit does not change the receiver's
  [startup level, mute or volume limit](https://manuals.denon.com/avrx3900h/na/en/GFNFSYwrfimgdw.php).
- **LG** requests approval on the TV. Leave the TV on the intended network,
  accept the prompt there, and wait for confirmation. The session keeps an
  input socket open for button presses. The television chooses what to show
  in its prompt.
- **Shield** uses Android TV Remote Service. Request a code and enter the
  six characters shown on the TV in Webmin within 90 seconds. If the code
  fails or expires, request a fresh one. The active app and receiver input determine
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

### Confirm LG and Shield pairing

Keep an existing LG connection. With the TV visible, open
[Equipment status](#check-equipment-status) and compare the latest LG
input or app with the screen. If the Shield runs through the receiver,
the LG may report the receiver's HDMI port while the Shield reports an
Android package name. Compare each with its own part of the route.

For an unpaired Shield, use **Find Shield** while its screen is visible.
Choose its Android TV Remote result and complete the code prompt above.
If you cancel and start again, enter only the code from the new prompt.
Record whether discovery or manual entry worked. Keep codes and keys
out of the notes.

Reopen Media Puck and wait for fresh readings from both devices without
another approval. **Paired** confirms a saved link. If the row says
**Updates paused**, choose **Resume updates**. If it says **Waiting for
a reading**, give the device time to reconnect. Leave the comparison
open for any device whose reading is missing or expired. No power,
input or playback command is needed for this check.

## Connect Home Assistant

Select the advertised server or enter its origin. Use HTTPS when available.
Sending a token to an HTTP server requires explicit consent. Create a long-lived
access token in your HA profile and enter it in the form. Choose the switch,
light and scene assignments and review the reported states before saving.

Changing the server address, token or permission to use HTTP clears the
draft channel list immediately. Use **Find devices** again for the new
connection. A delayed reply from the previous search or state check
cannot restore the old choices. Review **Saved channels** separately
if a save was already in progress.

For multi-channel plugs, compare the full entity ID below each selector
with the matching channel in Home Assistant. Select **Check states** to
read the chosen channels without saving or switching a load. If a check
fails, **Unchecked** means the reading is unknown. Retry the check before
saving. If two channels look alike, confirm their wiring separately.

After saving, reopen Webmin, unlock **Pair equipment** and expand
**Connect Home Assistant**. Under **Saved channels**, compare each role,
full entity ID and on/off reading with Home Assistant. You can do this
without entering the token again or choosing **Find devices**. The list
uses ordinary room updates. A draft stays separate until saved.

Each channel has its own timing at the last page update. **Reply age** is
the time since the puck received that channel's reply. **Read took** is
the duration of that request to Home Assistant. A fast reply can still
contain an old state. Neither value measures how quickly the relay moved.
A read of one outlet leaves the other outlet's timing alone. These values
use the puck's elapsed time and work before its wall clock is set.

If a reading is paused, expired, waiting or unavailable, wait for a fresh
reading before confirming the assignment. Resume updates if needed.
Matching on/off readings alone cannot distinguish two channels. Verify
the channel suffix and the physical wiring separately. Closing setup
hides the IDs.

Verified HTTPS needs a valid clock. The physical puck requests an NTP
server from DHCP. If the router does not supply one, set `wifi.time_server`
in [Wi-Fi setup](../modules/wifi_settings/README.md#file-format).
**Waiting for network time** means the puck has no plausible date yet.
**Retrying network time setup** means the time service could not start.
Webmin leaves reading times blank until it can display a calendar time.
Local controls and reconnection timers keep using elapsed time.
A refused token stops automatic polling. Restore access and select
**Equipment status > Refresh** or save a replacement token.

A plain HTTP token is bound to the approved server, SSID, subnet and mask.
Enter it once more for an older HTTP account. A new puck IP on that same
network is fine. A different server at the same address could still read
the token. Prefer [verified HTTPS](network-recovery.md#home-assistant-access).

On USB, edit `home_assistant.jsonc` and supply the token separately in
`home_assistant_token_entry.json`. The public settings contain entity IDs.
The private credential is wrapped and the entry template is restored after
a successful import. See [switch actions](switch-subscenes.md).

## Use the dial

The live dial goes black after the **Screen off** interval (60 seconds
by default). Polling and watching the dial in Webmin leave it dark.
A tap on the puck or its Webmin picture only wakes it. Tap again to use
the control. On hardware, a short **PWR** press while dark wakes the dial.
Press **PWR** with the dial already lit to open maintenance.

A turn on a dark list scrolls once. On Home or Favorites it wakes the
screen, reads the receiver again and applies the change relative to the
current level. The first turn starts a single 1.2-second window for
the fresh read, the check before sending and confirmation. Stale data,
a different input or a lost connection cancels the turn. Check
the receiver before trying again. Turning while the receiver is in
standby does not start a scene.

The panel scans a black frame while the processor and Wi-Fi stay awake.
The live build saves the deep sleep preference but leaves CPU sleep off
until the physical wake inputs are qualified.

In Webmin, use the four tabs below the dial for **Home**, **Scenes**,
**Keypad** and **Settings**. **Full remotes** opens a scrollable handset.
**Room tools** holds pairing, discovery and editors. Use **Equipment status**
to refresh or pause observations. **Lock setup** remains visible while setup
is open. Closing a remote while its artwork loads cancels the visit.

On the puck, open **Scenes** at the bottom of Home, then tap Settings.
The stock Settings footer takes you back to the page you came from.
**Network info** shows the Webmin address. Go back to return to the same
part of the settings list. The handset header's **Close** and the keypad's
**Done** stay local. The pictured **Back** and **Home** keys go to the device.

Tap the center for the selected player's Play/Pause. Webmin shows the
available playback keys below the dial. A shared player key checks the
active route before sending. Use **Full remotes** to control a named
device directly. If a held button changes target, release it and check
the new player before tapping again.

### After a press

The highlight follows your finger. Look for the result on the dial, next
to the phone control or on the handset. You can navigate while waiting.

| Message | What to do |
| --- | --- |
| Sending, setting or checking | Wait for the result. Tapping again can issue a second action. |
| Sent or accepted | Check the device. An IR send or a service acknowledgement alone cannot confirm a state change. |
| Confirmed or already set | A reading matched the target or the device confirmed the command. |
| Blocked | Check the indicated condition. For example, open **Volume limit** under **Denon receiver** to enable volume and mute. |
| Cancelled, uncertain or interrupted | Look at the equipment or a fresh reading before trying again. A write may already have reached it. |

Tap **Mute** once. If the dial says **Wait for receiver**, it dropped
that tap. An earlier command can still finish. Check the mute indicator
before tapping again.

Tap a dimmed ring control once for a hint. The hint sends no command.
Webmin follows the latest press from that browser. If another control
replaces its pending result, check the actual state before trying again.

### Playback and signal

On the phone, expand **Source and signal** to compare the receiver input,
listening mode, audio and video with the Shield app and any reported Cast
codecs. An app can be open while nothing is playing. The player buttons
work independently of playback observation.

For an existing Shield Cast session, choose **Watch Cast**. The dial and
phone use reported positions, including pauses and backward seeks. A live
stream or a missing duration can leave the progress bar blank. Native
apps may provide no Cast data. Changing the app or route stops watching.
Choose **Watch Cast** again for the new session. Watching cannot start an
app or send playback commands. HEOS comparison data stays in the recording
requested by its owner.

On the Phone route, **Source and signal** can still show the receiver
input, audio and listening mode with the TV off. The dial drops HDMI
details on Bluetooth even if the receiver continues to report them.
Selecting Bluetooth alone cannot confirm a connected phone, playback
or its position. Receiver recordings keep the original diagnostics for
comparison with INFO. A switch of input ends the HEOS comparison. To
observe the new input, save the first report and start another comparison.

### Type a short search on Shield

After pairing the Shield, select its input on the receiver. Open a
search box on the TV. In signed-in Webmin, use **Home** or **Keypad**
with the dial awake. Look below **Use keyboard** for **Send text to
Shield** and compare the app name with the TV. If the player reports
no active app or no usable keyboard and field counters, this section
stays hidden. Use the physical remote instead.

Type a short search and tap **Send** once. The limit is 96 UTF-8 bytes,
so accented letters and emoji can use more than one byte. Avoid passwords
and other private information. The puck sends one insertion. Check the
field on the TV before using Select or Next. The app can ignore the
insertion. There is no automatic Enter or retry. If the reply is lost,
inspect the TV before trying again.

If the Shield disconnects, wait for the keyboard section to return.
The app name alone is not enough. The Shield must report a focused
field again. Check the TV, reopen the search box if needed and send
only the text still missing. The puck never resends the old request.

Webmin clears a draft when the field or control version changes or the
tab is hidden. The puck rechecks the receiver and the paired Shield
before sending. The status is visible to the submitting login for up
to 30 seconds. It contains a request ID and delivery state. The puck
keeps the text out of equipment history and saved settings. The
destination app and the phone keyboard have their own history settings.

This is an emulator-tested feature. For a room trial, use a harmless
word on an empty search field. Check the foreground package, accents,
cursor placement and whether the original remote and TV keyboard still
work after leaving the search screen. Change scenes with a draft open
and verify nothing appears on either player. Check the known
[Android TV keyboard limitations](https://www.home-assistant.io/integrations/androidtv_remote/#sending-text-input)
before relying on a particular app.

### Layouts and defaults

**Room tools > Remote layouts** shows the [handset library](full-remotes.md).
Choose a controller, its handset, API or IR mode, and any per-button changes.
**Edit buttons** works on the same page definitions as the dial. Previewing a
change leaves the running dial and USB files alone. Applying it saves the
edited pages. Reopen the editor if another tab saved a newer version.

**Restore defaults** asks for confirmation on the Settings page. It resets
the public wheel, including the volume ceiling and stock remotes. The Webmin password,
Wi-Fi and equipment pairings are kept.

## Check equipment status

Open **Equipment status** in Webmin to see each saved connection, including
devices outside the current network and expired or paused readings. The list
uses ordinary room updates. Opening it starts no scan. **Review** opens that
device's connection settings after setup confirmation. **Resume updates**
restarts paused monitoring.

A server can be reachable while an individual Home Assistant switch is
unavailable. Check the switch list and preview the scene you want. Cast
appears during observation or after an interruption. A HEOS comparison
appears only for the browser that started the recording. Its status
describes the comparison, not the receiver's power.

## Check wiring from a phone

Sign in to Webmin and open **Equipment status > Check wiring**. Choose
one scene, including All off. Setup can stay locked. Changing the
selection here only reads the plan. To review the order of commands
and conditional power guards, use [Preview a scene](#run-a-scene).

1. Compare **Configured route** with **Current readings**. A blank target
   leaves that choice unspecified. Several players may share the TV
   input carrying the receiver output. **Input unconfirmed** means the
   LG reported the foreground app but the puck could not match it to a
   unique input. Check the TV's input menu. The dial player is inferred
   from the route. Check the actual picture and sound separately.
2. Choose **Read receiver inputs** for a main-zone snapshot. Match the
   source ID before checking its label, visibility and HDMI assignment.
   Labels can repeat. No HDMI assigned can be correct for audio-only
   sources. An unknown assignment means the list did not establish it.
   Use [Compare TV and receiver inputs](#compare-the-tv-and-receiver)
   to leave this view and mark a starting point before changing anything
   with the original remotes.
3. Check each **Switch role** separately. Numbers follow the configured
   list even when two labels look alike. An on or off reading cannot
   identify the physical load. Confirm channels and a safe receiver
   limit in person. For missing or expired evidence, return to
   **Equipment status** and check the connection or refresh readings.
4. Optionally choose what you saw and heard. This choice stays on the
   phone only while this route is open. Changing scenes, closing the
   view or losing the session clears it. Nothing is saved to settings,
   exported or added to a worksheet.

### Compare the front panels

Keep **Check wiring** open while using the original remotes. During
normal use, compare standby and active readings for each device. Check
the Denon input, level and mute indicator together. Webmin shows both
scales, so -42.5 dB reads as 37.5 on the 0-98 display. A muted receiver
can still have a high level set. Check it before unmuting. A missing
mute reading leaves mute unknown.

For Disc, Shield and Roku, trace the player to its socket. Compare the
main-zone input and assigned port with the LG input carrying the picture.
For Phone, check whether the receiver stays on and playing when the TV
goes into standby. Keep a private copy of the table and leave any
unverified fields unknown.

| Scene | Player connection | Denon source / port | LG input / sound out | Picture, sound and power changes |
| --- | --- | --- | --- | --- |
| Disc | | | | |
| Shield | | | | |
| Roku | | | | |
| Phone | | | | |

Record reported models and the LG **Sound out** value alongside the
connector markings. An ARC output setting alone cannot establish the
physical cable path or whether eARC is active. If the TV or receiver
stops reporting during shutdown, record the last indication you saw on
each front panel. Loss of contact alone cannot establish standby.

## Run a scene

Open **Scenes** at the bottom of Home. A tile starts a scene and the center
starts **All off** when available. Tap **Preview** first to check without
sending any commands. Scroll with the dial or a finger, then use **Previews**
and **Scenes** to go back. The gear beside Preview opens Settings.

On a phone, **Preview a scene** opens a separate read-only view. Choose
a saved scene or **All off**. Review the receiver, TV, switch groups,
waits and sound changes in order. The preview uses existing reports.
A guard can depend on a future power change. A linked TV change requires
a new receiver check. The puck checks the route, limits and current
equipment again when you actually start a scene.

See [room settings](json-controls.md) for switch assignments.
Use **Check scene inputs** in Webmin to compare assigned sources against the
receiver before starting a scene. Switching sources can leave shared outlets on.

Starting a scene returns you to Home. To stop it, open **Scenes** again
and tap **Cancel** in the center while the scene is running. Check the
label before tapping. The center can show **All off** once the scene
has finished. Cancel stops subsequent steps. An action already sent
may still take effect.

If a receiver change is visible during the final check, the puck can
stop a pending write. **Not sent** means the puck stopped the command.
Check the actual input, volume and switches before choosing again.
An earlier step may already have turned the subwoofers off. **Result
unknown** means a request may have reached the device. Wait for a new
reading before deciding whether to retry.

Open the latest result below **Preview a scene** for the two most recent
attempts. It lists matches at the last check, skipped steps, actions whose
outcome is still unknown and what to check next. The most recent confirmed
scene can show later differences, such as a new HDMI input. A difference
does not identify who or what made the change. The puck leaves it alone.

**Shield route confirmed** means the room is on the selected input.
The scene sends no wake or play command. On Home, **Wake Shield** means
the player reported sleep. **Check Shield** means its power is unknown.
Webmin keeps the report from the end of each completed Shield scene under
**Shield at completion**. Waking the player updates Home and leaves that
earlier report intact.

For a long list Webmin shows eight names and the number left in each
category. If the same switch appears before and after routing, the result
identifies which step was skipped. A later confirmed state still counts
when checking for changes. A skipped final step has no confirmed state
to compare.

Download a scene report from **Equipment log** for the most recent 96
observations and decisions. It uses numbers to identify switches.
Result summaries and history stay in memory and clear on reboot.

## Compare the TV and receiver

Open **Compare TV and receiver inputs** with room updates running. Select
the planned action and choose **Mark start**. Wait until the countdown
appears before trying the action. The panel only records observations.
It sends no equipment commands.

- Start in a built-in TV app. Switch to the receiver's HDMI port and
  compare the LG input ID, app and sound output. Then make a separate
  recording while changing the receiver source. Does the TV stay on the
  same HDMI port?
- When the room is ready for a power test, try each direction separately.
  Start with TV standby or TV on, then repeat with receiver standby or
  receiver on. Leave time for a second input change. Do not infer that
  the reverse direction works or that HDMI control caused a change.
- For a paired Shield, start at Home. Compare Android TV power, the app,
  Denon input and the display. Use **Watch Cast** when available to include
  HDMI active and standby. Either flag can be missing. If the session
  ends, start a fresh watch once the app and route return.

For a Shield trial, choose **Put Shield to sleep** or **Wake Shield**.
Select the Shield's actual connection, Ethernet or Wi-Fi. For wake, record
the planned method and the **Simplified wake buttons** setting. Leave
unverified choices at **Unknown**. **Mark start** locks these selections
into the phone's comparison. **Save report** includes them under
`shieldTrial`, separate from the puck's timeline. **Start over** clears
the choices. The puck receives no network name or trial settings.

Make separate recordings for sleep, wake and a repeat while already on.
Mark the screen even when the HDMI flags disagree. Compare the foreground
app before sleep and after wake. A power report alone cannot confirm a
picture or a restored app. Note receiver and outlet changes separately.
The [manual wake test](../modules/android_tv/README.md#manual-wake-test)
uses its own pairing and bypasses scene sequencing. Only try it with the
screen visible and the room prepared for possible linked power changes.
Choosing it in Webmin never runs the command.

**Unconfirmed** in the LG input row means the TV reported a foreground
app but the puck is still waiting for the input list, or several different
ports claim the same app. The app ID remains visible. Leave the port
unknown until the list identifies a single port. Check that ID against
the TV menu. The dial also waits for the list before treating an unmatched
app as a built-in TV source. Repeated entries for one port are harmless.

The report marks these readings with `input_unresolved: true` and omits
`input_id`. A corrected list can resolve the input even if the app never
changes. The timeline records that transition separately.

For a subtitle trial, choose **Check subtitles during dialogue** and mark
the start. Use the original remote to change the subtitle setting. Tap
**I see subtitles** or **No subtitles visible** while someone is speaking.
Repeat on a second title. Record the player and app separately. A screen
mark records your observation and sends no player command.

During **Watch Cast**, compare the number of caption and subtitle tracks
listed and selected. Zero selected requires an explicit selection list.
An omitted list means unknown. A forced track can be selected even when
the normal subtitle option is off. Native apps may draw subtitles without
reporting any tracks. The [evidence and limits](button-actions.md#device-research)
apply only to this Cast session.

Tap **I see a dark screen** or **Picture is stable** when you see it.
Choose **Save report** before closing the panel or choosing **Start over**.
Keep the downloaded file private. It includes model, input and app IDs.

The puck stores four initial readings in RAM (TV, receiver, Shield and
Cast), then up to 48 changes and screen marks over two minutes. Each
`timeline.events` entry gives the elapsed time in `at_ms` when the puck saw
the report or received the mark. This includes polling and reaction delays.
The puck can catch a standby report between browser updates. A transition
between equipment samples can still be missed. Loss of contact alone
cannot confirm power off.

If the puck sees the TV become unavailable or its reading expire, the
panel shows the first interruption and the preceding TV power report.
This stays visible after reconnection. In the download, `timeline.tv_gap`
records the interruption type and elapsed `at_ms` from the start.
`previous_on` is `false` for reported standby and `true` for on. If the
preceding state was unknown, the field is absent. A dark screen mark or
a lost connection alone never counts as a standby report.

The phone adds the planned action, initial and latest browser readings
and the first TV interruption it saw (`tvGap`). When available,
`tvGap.previous` gives the preceding power and reading time. The panel
labels this browser observation separately when no puck gap is available.
The two observations can differ because the phone samples less often.

Save from the same session within five minutes of starting. Logging out, pausing
updates, changing the paired equipment or losing the puck's network
connection can clear the recording sooner.

Use **Check picture settings** with one LG setting at a time. Choose
TruMotion, Upscaling or Brightness and record the signal displayed on
the TV. Read the original, make one change with the TV remote, read the
change and restore the original on the TV. Use **Check restore** before
saving the report. The puck only reads the TV.

The puck reads the picture preset before and after the group. It rejects
a changed preset or a source change during a read. Returning to the same
input after a reported switch also ends the comparison. Restore the
original setting on the original input and start over. A missing value
means the TV did not report that control. Check the preset on the TV
when it is missing. These are separate readings, so they can miss changes
the equipment never reports.

The receiver fields show the reported HDMI resolution and range when
available. Bluetooth can leave old HDMI readings in receiver diagnostics,
so this comparison omits them on that input. Use the TV menu to check
what is actually on screen. Menu notes stay in the tab and its download.

## Check Denon audio settings

Use **Check audio settings** to compare one change at a time. Keep the
same input and soundtrack throughout. Choose **Read original** and note
the setting in the Denon menu. After making the change, wait for the
receiver card to update and choose **Read change**. Restore the original
value on the receiver, then choose **Check restore**. The comparison
uses regular diagnostic polls. If Webmin asks for a fresh reading, wait
a few seconds and retry the same button without repeating the change.
**Save report** keeps the settings and sample times. The comparison
itself sends no control commands.

**Not reported** means that sample cannot establish the value. For
example, a missing listening mode between two Stereo readings does
not establish a change and restore. An explicit Off for Dynamic EQ
or Loudness Management is a reading you can compare. If the setting
you changed is missing, check its original value in the receiver
menu before starting another comparison.

Compare the reported fields against the receiver's INFO screen. Start
**Record receiver readings** for a minute of status samples. **Compare HEOS
playback** optionally connects to the HEOS player at the same receiver address.
If the main zone is in standby, the puck waits up to ten minutes for it to
turn on. Choose **Finish now** to end a recording early. **Review readings**
shows each sample number, elapsed time and reported input. While the receiver
is on, compare its level and mute state with the front panel. The timeline
shows dB and the equivalent 0-98 level, even during mute. A blank field
means the receiver did not report it. **Offline** means the read failed.
**Expired** means a reading arrived too late to use.

When comparing HEOS, a paused position can remain still. Resuming clears
the paused clock until the next progress event. Stop clears it and ignores
late progress. A reported zero position is valid. A zero duration is unknown.
Track changes clear the former source and position. If a previous media query
is still in flight, the puck drains its reply and asks once about the latest
track. If the old reply fails to arrive within five seconds of the change,
the recorder marks a gap and looks up the player again. An ambiguous address
leaves the observer disconnected. Keep phone progress unconfirmed until the
observations agree with the actual phone.

Compare **Input codec**, **Input channels** and **Sample rate** with the
incoming signal on INFO. **Listening mode** is the receiver's processing
choice. It can stay the same when the incoming format changes. Compare
**HDMI in** and **HDMI out** independently, including **Range in** and
**Range out** when reported. A resolution alone cannot establish HDR.
A level or player check can read only the main zone. The timeline leaves
the codec and HDMI fields empty on that row, even if the dial can still
show recent diagnostics. A reply taking six seconds or more is expired.

Enter a private note under the matching reading. To compare on the phone,
start the note with `INFO `, for example `INFO codec=PCM | channels=FR,FL`.
**INFO field names** lists the supported observations. Webmin checks each
entered value locally. It ignores channel order and distinguishes a
difference from an unavailable field. Compare the input with the alias in
the recording. Keep personal labels in ordinary notes.

Use the volume scale you see on the receiver. For example, enter
`INFO level=33.5 | muted=off` for the 0-98 display or
`INFO db=-46.5 | muted=off` for the same reading in dB. Use only one
scale in each note. If the panel shows only mute, enter `INFO muted=on`
and leave the level out. On the first reading after a manual change,
check the input and mute independently. A missing field stays unknown.

Choose **Save notes** and **Save JSONL**
before leaving, signing out or the recording expiring. Notes stay in the
browser until exported or cleared. The recording contains no audio, URLs
or track titles. Tabs signed in together can share a recording. A
replacement clears the previous review and notes. A delayed Finish,
Discard or download for the older run cannot act on its replacement.

Optional Windows check with the native replay tool built in the checkout
and both original downloads in the current directory.

```powershell
python tools/denon_info.py receiver.local.jsonl --notes denon-notes.local.json
```

For example, a stereo signal processed in surround mode could have a note
like `INFO codec=PCM | channels=FL,FR | rate=48 kHz | sound=Dolby Surround`.
For video, use fields such as `INFO hdmi_in=2160p | hdr_in=HDR10 | hdmi_out=2160p | hdr_out=SDR`.
Combine fields in one note per reading and omit anything you cannot verify.

The tool checks the recording checksum and reading times. It compares only
fields marked with `INFO ` and skips ordinary notes. Keep both files private.

## Edit settings

Open **Room tools > Puck settings** in Webmin on a phone or computer. **Buttons** opens
the same direct page and shortcut editor as **Edit buttons** on the dashboard.
For **Display**, **Scenes** or **Room**, confirm your Webmin password when
prompted. This unlocks setup for five minutes. While the puck checks the
password, **Skip action** dismisses the original request. The puck may
still unlock setup. Use **Lock setup** to close that window. An earlier
reply cannot confirm a later prompt. If you tap two sections while the
first is loading, only the last one opens.

If setup locks or another save changes the settings, Webmin keeps an
open draft available to copy. Reopen the section to edit the latest
settings before requesting another preview or review. Ordinary dashboard
updates leave the draft alone. **Edit buttons** works with setup locked.

Use **Preview draft** for a read-only copy or **Check draft** for room rules. The live room keeps its
saved settings during preview. **Edit JSON** exposes the full section.

Choose **Review on puck**, compare the summary and six digits on both screens
and tap **Save** on the physical screen. A dial drawn by Webmin cannot approve
the request. **Cancel** on either screen discards it. The shorter of two
minutes and the remaining setup time applies. Changing networks, locking
setup or signing out ends review. A lost reply triggers a status check.
If the result is still unknown, reopen the editor and check the saved values
before trying again.

### Backup and restore

Use **Room tools > Puck settings > Backup and restore > Download backup**. The JSON file
contains the public room definition, display theme, pages, shortcuts, scenes
and names of the remote profiles. Treat room names and commands as private.
The file contains no Wi-Fi login, Webmin identity, equipment credentials,
Home Assistant account or token, setup checklist, panel history, artwork
or firmware. It cannot grant permission to adjust volume.

Restoring a backup clears the volume limit, including on the same receiver.
An older form cannot turn volume and mute back on. If you restore settings,
replace a receiver or reopen setup while editing, check the receiver and
enter the intended limit again in the current form.

Choose a file in the same panel to check it before asking for approval.
Closing **Puck settings**, locking setup or changing the saved settings
clears the selection and drops any pending preview or backup download.
Choose the file again to check it against the current settings.
The file can be at most 16,640 bytes. Install referenced profiles and
artwork on the destination first. Review the sections and tap **Restore**
on the puck. The public settings change together. If necessary re-pair
the equipment, check switch assignments and set a **Volume limit** for
this receiver. A backup from another puck cannot authenticate to any service.

### USB editing

On hardware, [protected storage](../hardware/release/README.md) must be provisioned before saving credentials. Use **Setup & updates** to offer the USB drive. Edit the live
JSONC files, eject and review the changes on the puck. USB Wi-Fi setup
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

1. Download the signed app file for this board and its storage profile to
   your phone. Plug the puck into power. The release ZIP, a merged factory
   image and the USB drive backup are unsuitable here.
2. Stop equipment operations and finish any USB or pairing work. In
   **Room tools > Puck settings** select **Firmware and updates** and unlock setup.
   Read the installed version and build. Choose the signed .bin file.
3. Tap **Ask to upload**. Compare the matching code on your phone and
   on the puck. Tap **Allow** on the puck. Stay on this page during
   transfer. Either side can still cancel.
4. Compare both versions and builds and the SHA-256 digest on both
   screens. A rebuild or downgrade is labeled. Treat the proposed details
   as unverified until the signature check completes. Tap **Install** on
   the puck only if you expect this change. It will verify the signature
   before switching the startup slot. Leave power connected.
5. After restart, sign in again. Reopen **Firmware and updates** to check
   the running build. If the last reply was lost, check the display and
   running version before starting another transfer. A failed first boot
   can return to the previous firmware.

The [live update flow](firmware-updates.md#lan-administration) is available
on signed board builds. An upload writes the inactive slot, so even a
cancelled transfer can replace an older fallback image there. The ordinary
development emulator reloads source builds and has uploads disabled. Use
the [signed live emulator](firmware-updates.md#signed-live-test) to test
the actual update path. For USB checks use
the [separate rehearsal](firmware-updates.md#signed-simulator-results).
[FW-04](backlog.md#firmware-updates) covers the installed board.

## Phone and board acceptance check

Use a spare [provisioned board](../hardware/release/README.md#protected-storage),
test accounts and reversible settings. Keep a known-good signed release and
a recovery package available. Complete the prerequisites in
[SETUP-03](backlog.md#live-webmin-and-first-setup), then turn off the PC.
Mark each result separately. Skip any destructive check on a configured
household device. Leave interrupted boot tests to a prepared bench.

| Step | What to check |
| --- | --- |
| First power | The dial offers setup. The temporary network appears only after a local request. Check the password, URL and certificate on the dial. Confirm the phone receives an address and can reach only the setup form. |
| Cancel and expire | Cancel an offer and let a second invitation expire. Both close the temporary network. The next invitation has a new password. An existing home network still works. |
| Change routers | Try an incorrect passphrase, correct it from **PWR** and join the test network. Rejoin on the phone. Verify the Webmin certificate and use the password from **Network info**. |
| Set up a room | Pair one device, decline another, leave the guide and reboot. Resume from the phone. Compare addresses, receiver inputs and switch roles with the actual room. Verify the room check leaves power, sources and volume alone. |
| Save and recover | Download a backup, save a harmless display change and reject a different edit. Check both after reboot. Preview and restore the backup. Check pairings and artwork remain. Set the receiver limit again only after confirming the current listening level. |
| Recover access | Replace the Webmin password on the dial. Check that other tabs are signed out, the old password fails and the same certificate and device links remain. |
| Update | Cancel a signed transfer, then request a fresh one. Verify the local code and digest on both screens. After approval check the installed build, saved login and room after restart. Use [FW-04](backlog.md#firmware-updates) for negative cases. |
| Start over | On the spare puck only, cancel reset once, then complete both confirmation screens. Check the room returns to the default, the old login and links are absent, and the next setup uses a new certificate. |

Record the board revision, firmware version and profile, phone and browser
versions, outcome and any visible error for each step. Keep passwords,
addresses, keys, credentials, fingerprints and private screenshots out
of the results. The [outage checks](network-recovery.md#on-the-board)
cover service recovery separately.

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
