# Follow the selected player

The emulated P4 routes navigation keys from Home and the keypad to one player. The [live room](live-room.md#use-the-dial) uses Android TV Remote for Shield and named IR keys for [Blu-ray](#blu-ray-navigation-over-ir) and [Roku](#roku-navigation-over-ir). The [keyboard demo](../desktop/firmware/README.md#virtual-keyboard) uses simulated equipment for Shield and Roku. The demo can also pair a simulated Shield and send it Bluetooth navigation reports. Physical keyboard pairing and Shield compatibility still need [board tests](backlog.md#bluetooth-media-keys).

## Try it

1. Run `.\run.ps1 -Firmware -HidDemo`. Tap **Player** and choose **Scenes > Shield**. Watch **Navigation** below the dial and the equipment log.
2. Turn on **Hold keys**, press **Right**, then select Roku on the dial. Use **Repeat report**. With Shield unpaired, only the first Shield press should be logged. Choose **Release all** and press **Right** again to see a single Roku IR entry.
3. Try **Next receiver input** to simulate the handheld. Navigation follows the confirmed input, including changes made outside the puck. The Phone and Blu-ray samples have no navigation transport.
4. For real Shield control, open the live room locally or in Webmin and check the destination under **Keyboard**. Press **Use PC keys** to capture only the navigation keys while that button has focus. Tab or click away to stop. Selecting content can start playback.

`pages/keypad.jsonc` stores `keyboard` as `"follow player"` (default) or `"off"`. Both the live room and the Webmin page editor offer the choice. Off leaves the touch keypad available. Browser key capture always starts inactive. The offline demo's controls reset on restart.

## Which keys go where?

| Keyboard input | Destination in normal use |
| --- | --- |
| Arrows | One step per fresh press. The paired Shield in the Bluetooth demo also repeats held arrows. |
| Enter or keypad Enter | Select once. |
| Escape | Player Back. In Scenes or Settings, close the local page. |
| Home | Player Home. |
| Modified keys | Reserved for [shortcuts](keyboard-shortcuts.md). Ctrl + Right never becomes a player arrow, even when Ctrl is released first. |
| Other keys | Outside this mapping. Media buttons and knob volume keep their own routes. |

Tap **Done** at the top to leave the keypad. Its Back and Home buttons address the player. Setup, confirmation and local menus consume input before it can reach the player. Navigation does not need the keypad open.

## Decide once per press

The [input map](../rust/app/room/src/observed.rs) matches Denon aliases against [scene playback destinations](../src/defaults/scenes.json). Two Shield presets on Media Player identify one player without selecting a preset. Conflicting destinations, an old or missing receiver reading, standby or a known powered-off TV block navigation. A scene can also [check the LG port](json-controls.md#check-the-lg-input).

With `tv.input` set, the Denon and LG readings must both be fresh. A built-in TV app, another port or missing feedback disables player navigation and playback. If several presets use one Denon input, selecting a preset uses its own check. When following that input without an explicit selection, any of its configured LG ports can match. Inputs with no configured ports keep the receiver-only check.

[Shared firmware](../rust/app/policy/src/routing.rs) resolves a single destination. The [live dial](../rust/app/controller/src/live/dial/input.rs) produces the same command for a keyboard, a panel touch and a Webmin gesture. The [room adapter](../rust/app/product/src/board/controller.rs) checks the exact Denon input that the firmware used for the key. Each routed press gets one second for a fresh model and main-zone read, including time waiting for a poll. The [firmware receiver](../rust/app/product/src/board/dispatch.rs) can request the main zone alone to skip optional audio and video diagnostics.

While a [live scene](live-room.md#run-a-scene) is pending, the P4 disables player keys on Home, the keypad and the keyboard. The old input may still be visible on the Denon. An early match on the new input also leaves keys disabled until the last scene step finishes. On completion, cancellation or a blocked scene, the dial checks the latest observations again.

Webmin checks each press against the controls you saw. If the dial shows Roku and then returns to Shield, a delayed Play/Pause tap from the first Shield view expires. The same rule covers a scene cancellation, a page change and a volume change followed by a return to the old level. Press again to send a new command. Cast progress alone leaves the controls usable.

The room adapter checks the [LG subscription](../rust/app/equipment/src/drivers/players.rs) again after the receiver replies. The webOS client can report a new app or input before the next monitor tick. Reading the subscription adds no network request and keeps the original expiry time. For scenes that require an LG port, replacing the TV connection during the check also cancels the key. [Compare the live readings in Webmin](live-room.md#compare-the-tv-and-receiver) when setting up a route.

If the receiver changed inputs between polls, the dial updates to the new source and discards the key. Standby, a failed read or an app change also cancels the press. Returning to the previous source requires a new press. **Equipment log** shows which keys were submitted or skipped. A successful send confirms submission to the Android TV client or acceptance by Home Assistant. Check the screen to see the effect.

Android TV Remote reports the foreground app. Cast can separately report playback. The Home toggle shows **Play / Pause** using both configured captions. Explicit `play` and `pause` bindings send separate keys. The direct Shield and TV cards ignore the receiver route.

### Check Shield controls in each app

An awake Shield can report its app even when its Android TV Remote session does not accept keys. In that case Webmin hides the direct Shield buttons and the dial disables routed IP keys. **Watch Cast** can still report playback on the selected route. A paired Bluetooth output uses its own available keys. When Android TV accepts keys but the app is unknown, navigation remains available and playback keys stay disabled.

The [P4 route check](../tests/standalone/check_shield_route.mjs) exercises both kinds of session. It verifies the Android TV packets. Use the visible Shield to check what each app does with those packets.

1. Note the foreground package, Denon input and connection method. Check directions and Back first. At a low listening level, try each playback action separately on content where the effect is visible. Use separate Play and Pause assignments for the two individual tests.
2. Record the visible effect, including an ignored key or a different action such as a seek. Leave untested actions unknown. Repeat with the next app. Record Cast state and progress independently of key delivery.
3. Check that volume and mute change the Denon. Switch the receiver away and back during a press. Verify that neither player gets a delayed action. Record the time to the next successful fresh press.

| App package | Method (IP or Bluetooth) | Play | Pause | Play/Pause | Previous | Next | Cast state and progress |
| --- | --- | --- | --- | --- | --- | --- | --- |
| | | | | | | | |

Keep the results as a baseline for the [Bluetooth trial](#bluetooth-in-the-isolated-live-guest).

## Choose one transport per player

**Shield.** The [room adapter](../rust/app/equipment/src/drivers/players.rs) passes the displayed app revision to the [Android TV client](../rust/clients/players/src/android.rs). A pending key expires on power changes, reconnection or an app switch, even if the previous app comes back. The [emulator test](../tests/standalone/check_shield.mjs) changes the input on a loopback Denon between polls and decodes the Android TV messages with an in-memory peer.

### Bluetooth in the isolated live guest

The [HID trial](../modules/hid_remote/README.md#send-keys-in-the-live-guest)
can select a saved Shield for routed keys or a Phone for audio controls.
A saved Shield needs its own navigation subscription. An unavailable
Bluetooth channel blocks the corresponding routed keys. The ordinary live
build keeps the Android TV path.

### Direct Bluetooth in the P4 demo

1. From the opening Bluetooth menu, tap **Shield** on the dial, click **Choose puck** in the simulator and tap **Codes match** on the dial. Choose **Player > Scenes > Shield**. Wait for **Shield / Bluetooth** under Navigation.
2. Tap **Esc**, **Home** and **Enter** on the virtual keyboard. Each sends one [navigation report](../rust/hid/README.md#output) and a release. Hold an arrow to repeat. **Drop Shield** and **Link Shield** should stop the repeats. Release and press again to resume. An interrupted Bluetooth command never switches to Android TV Remote.
3. Choose **Drop Denon** or **Drop LAN**. Automatic routing stops. Tap **Control Shield** at the top of the dial. Selecting this mode sends no key. **Done**, a player disconnect, a scene change or restored receiver routing ends the manual selection. While offline you must choose the remote again after a disconnect.

The puck hosts the keyboard and appears to Shield as a separate HID device. The proposed Consumer Control usages follow the [Linux HID mappings](https://raw.githubusercontent.com/torvalds/linux/master/drivers/hid/hid-input.c), [input codes](https://raw.githubusercontent.com/torvalds/linux/master/include/uapi/linux/input-event-codes.h) and [Android generic key map](https://android.googlesource.com/platform/frameworks/base/+/refs/heads/main/data/keyboards/Generic.kl). We want launcher Home, Back and D-pad Center. HID-02 checks their behavior and repeat timing in the actual launcher and an app.

### Blu-ray navigation over IR

The live dial reuses the [selected Panasonic handset](full-remotes.md#control-method). No separate keypad file is needed.

1. In Webmin, choose **Remote layouts > Blu-ray player** and select the UB420 or UB450. Choose **IR only** or **IP first, IR backup**. There is no direct Panasonic key API connected yet.
2. Choose the [IR puck and device](full-remotes.md#read-installed-ir-keys). Tap an arrow, **OK**, **Return** or **Home**. Leave its assignment on **Original** and set its **IR command** to a tested key. Choose **Save layouts**.
3. On the Denon input for a scene with `"playback": "disc"`, check for **Blu-ray / IR** under Keyboard. Use **Keypad** or **Follow player > Use PC keys**. Webmin lists the available keys for this input. Enter sends OK, Esc sends Return and Home sends the player Home command. Top Menu and Pop-up Menu stay on the full remote.

The dial checks the installed `disc` profile and `remotes.disc.ir` in `room.jsonc`. Each button ID must still match its navigation action. A missing, disabled or reassigned key stays dim and ignores keyboard presses. **IP only** disables this IR route even if command names are saved. A lost reply shows **IR uncertain** once. Check the screen before pressing again.

Navigation does not establish whether a disc is loaded or playing. The physical player, its remote mode and sight line from the emitter still need checking.

### Blu-ray playback and chapter keys

The UB420 and UB450 layouts have separate Play and Pause buttons. The puck cannot tell which one to send for **Play/Pause** without playback status. Even with both commands available, Home hides the combined center button and the keypad dims it.

1. In **Remote layouts > Blu-ray player**, keep **Original** on Play, Pause, Skip back and Skip forward. Give each button you want to use a tested **IR command**, then choose **Save layouts**. Use **IR only** or **IP first, IR backup** as [above](#blu-ray-navigation-over-ir).
2. In **Edit buttons > Home > Home for**, choose the Blu-ray scene. Set **Center** to **Play**. This keeps the default Play/Pause behavior for other scenes. Try **Pause** on a spare ring button or under **Keypad > Transport**. The keypad layout is shared across players.
3. Select the Blu-ray input. **Previous** and **Next** use the two Skip buttons, independent of the arrows. Each unassigned key stays dim. The same rule applies to Favorites and [keyboard shortcuts](keyboard-shortcuts.md). A missing command never falls back to a different button.

The JSON actions `"play"`, `"pause"`, `"previous"` and `"next"` use the matching entries in `remotes.disc.ir.commands` in `room.jsonc`. **IR sent** means Home Assistant accepted the request. It does not confirm playback or start a progress clock. After **IR uncertain**, check the player before pressing again. The puck does not retry a chapter skip.

### Roku navigation over IR

The live room starts with Roku keys disabled. Check the model and sight line from the [Athom](../modules/closet_ir/README.md). [Roku's IR player remote](https://www.roku.com/en-us/products/accessories/roku-simple-remote) works with most boxes. [Streaming Sticks are excluded](https://www.roku.com/products/accessories). The pinned [Roku_4k profile](https://github.com/openinfrared/database/blob/31929ce275a9addc79d13ef3ca559974ff89e4ec/Cable%20Box/Roku/Roku_4k.json) decoded offline to distinct Up, Down, Left, Right, Ok, Back and Home signals of about 67-73 ms. The offline demo only records presses.

1. [Connect Home Assistant](live-room.md#connect-home-assistant). Check one arrow on the actual Roku with a learned `remote.*` command or a named key on the [Athom emitter](../modules/closet_ir/home_assistant/README.md). Confirm one visible move per press.
2. In Webmin, open **Remote layouts**. Choose **Roku keypad** under **Equipment**, then **IR only**. Select the IR puck and its learned device name. For an `infrared.*` emitter, [read the installed keys](full-remotes.md#read-installed-ir-keys) or type the exact names.
3. Tap a key in the preview and choose its IR command. Start with the arrow you tested. **Undo key edit** restores just that key. Switching to another emitter or device shows its own draft. **Save layouts** keeps only the selected pair in `room.jsonc`. The preview and save send no IR.
4. Select the Denon input for a scene with `"playback": "roku"`. Check **Roku / IR** and the available keys under Keyboard. Open **Keypad** or use **Follow player > Use PC keys** on Home. The keypad dims unassigned keys and ignores their keyboard equivalents.

To clear one key, choose **No IR command** or erase its typed name. To clear all Roku assignments, choose **Off** and **Save layouts**. Shareable exports omit this room's mapping.

**Direct file edits.** Add `roku_ir` alongside `remotes` and choose **Reload settings**. Use the exact entity, device and command names. Assign any of `up`, `down`, `left`, `right`, `select`, `back` and `home` as you verify them. The **OK** button uses `select`.

```json
{
  "roku_ir": {
    "destination": "infrared.closet",
    "device": "roku",
    "commands": { "up": "Up" }
  }
}
```

Each press rechecks the receiver and any required TV input. Webmin briefly shows the result below the dial after a tap. **IR sent** means Home Assistant accepted one request. **IR uncertain** means the reply was lost or inconclusive. Check the screen before pressing again. There is no automatic retry or fallback to a different player. The mapping supplies no playback, wake or power feedback. A direct ESPHome transport remains a separate IR-04 trial.

If IR is unavailable, test one arrow from the LG remote through the actual HDMI chain. Only if that moves the Roku cursor should we try the same LG network action. [Roku 1-touch play](https://support.roku.com/article/disable-auto-power-savings) can switch inputs. It does not demonstrate navigation in the other direction. [Roku restricts third-party ECP commands](https://developer.roku.com/dev/docs/external-control-api), so leave IP key sending out of the plan unless applicability is clarified.

### Other players

Use the [LG remote](../rust/app/product/src/board/controller.rs) for an explicitly selected TV or a confirmed built-in app. Merely displaying HDMI does not make LG the destination. In Phone and All off, leave directional keys idle.
