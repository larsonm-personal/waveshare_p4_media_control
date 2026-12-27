# Follow the selected player

The emulated P4 can navigate a paired Shield from Home or the keypad. The [live room](../desktop/room_pc/README.md#use-the-dial) sends a short key over Android TV Remote. The [keyboard demo](../desktop/firmware/README.md#virtual-keyboard) uses simulated equipment for Shield and Roku. The demo can also pair a simulated Shield and send it Bluetooth navigation reports. Physical keyboard pairing and Shield compatibility still need [board tests](backlog.md#bluetooth-media-keys).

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

The [input map](../modules/room_sim/home/home_source.h) matches Denon aliases against [scene playback destinations](../src/defaults/scenes.json). Two Shield presets on Media Player identify one player without selecting a preset. Conflicting destinations, an old or missing receiver reading, standby or a known powered-off TV block navigation. The current room has no configured mapping for an LG HDMI port. Checking that port against the receiver is future work.

[Shared firmware](../src/ui/navigation.h) resolves a single destination. The [live dial](../modules/live_room/dial.cpp) produces the same command for a keyboard, a panel touch and a Webmin gesture. The [room adapter](../desktop/room_pc/equipment/controls.py) checks the exact Denon input that the firmware used for the key. Each routed Shield press gets one second for a fresh model and main-zone read, including time waiting for a poll. The [receiver helper](../desktop/denon/pc_status.cpp) uses `--zone` to skip audio and video diagnostics.

If the receiver changed inputs between polls, the dial updates to the new source and discards the key. Standby, a failed read or an app change also cancels the press. Returning to the previous source requires a new press. **Equipment log** shows which keys were submitted or skipped. A successful send only confirms submission to the Android TV client.

The Shield reports its foreground app without a playback state. The Home toggle shows **Play / Pause** using both configured captions. Explicit `play` and `pause` bindings send separate keys. Without an app report, the keypad still allows navigation but media keys are unavailable. The direct Shield and TV cards ignore the receiver route.

## Choose one transport per player

**Shield.** The [room adapter](../desktop/room_pc/equipment/shield.py) passes the displayed app revision to the [Android TV client](../modules/android_tv/remote_keys.py). A pending key expires on power changes, reconnection or an app switch, even if the previous app comes back. The [emulator test](../tests/desktop/room_pc/test_navigation.py) changes the input on a loopback Denon between polls and decodes the Android TV messages with an in-memory peer.

### Direct Bluetooth in the P4 demo

1. From the opening Bluetooth menu, tap **Shield** on the dial, click **Choose puck** in the simulator and tap **Codes match** on the dial. Choose **Player > Scenes > Shield**. Wait for **Shield / Bluetooth** under Navigation.
2. Tap **Esc**, **Home** and **Enter** on the virtual keyboard. Each sends one [navigation report](../modules/hid_remote/README.md#send-navigation) and a release. Hold an arrow to repeat. **Drop Shield** and **Link Shield** should stop the repeats. Release and press again to resume. An interrupted Bluetooth command never switches to Android TV Remote.
3. Choose **Drop Denon** or **Drop LAN**. Automatic routing stops. Tap **Control Shield** at the top of the dial. Selecting this mode sends no key. **Done**, a player disconnect, a scene change or restored receiver routing ends the manual selection. While offline you must choose the remote again after a disconnect.

The puck hosts the keyboard and appears to Shield as a separate HID device. The proposed Consumer Control usages follow the [Linux HID mappings](https://raw.githubusercontent.com/torvalds/linux/master/drivers/hid/hid-input.c), [input codes](https://raw.githubusercontent.com/torvalds/linux/master/include/uapi/linux/input-event-codes.h) and [Android generic key map](https://android.googlesource.com/platform/frameworks/base/+/refs/heads/main/data/keyboards/Generic.kl). We want launcher Home, Back and D-pad Center. HID-02 checks their behavior and repeat timing in the actual launcher and an app.

### Other players

**Roku.** The demo records IR commands without transmitting. A verified route can navigate with no playback clock. Live Roku output stays unavailable until the adapter and each button have been tested. Check the model and sight line from the [Athom](../modules/closet_ir/README.md). [Roku's IR player remote](https://www.roku.com/en-us/products/accessories/roku-simple-remote) works with most boxes. [Streaming Sticks are excluded](https://www.roku.com/products/accessories). The pinned [Roku_4k profile](https://github.com/openinfrared/database/blob/31929ce275a9addc79d13ef3ca559974ff89e4ec/Cable%20Box/Roku/Roku_4k.json) decoded offline to distinct Up, Down, Left, Right, Ok, Back and Home signals of about 67-73 ms. Test one direction first, then each remaining key. Reference tested buttons by name in the player mapping. A direct ESPHome connection bypasses Home Assistant but the puck still needs network access to the Athom.

If IR is unavailable, test one arrow from the LG remote through the actual HDMI chain. Only if that moves the Roku cursor should we try the same LG network action. [Roku 1-touch play](https://support.roku.com/article/disable-auto-power-savings) can switch inputs. It does not demonstrate navigation in the other direction. [Roku restricts third-party ECP commands](https://developer.roku.com/dev/docs/external-control-api), so leave IP key sending out of the plan unless applicability is clarified.

**Panasonic, LG and Phone.** Test Panasonic arrows, Enter and Return over a supported player interface or verified closet IR. Disc Top Menu is a separate action. Use the [LG remote](../desktop/room_pc/equipment/controls.py) for an explicitly selected TV or a confirmed built-in app. Merely displaying HDMI does not make LG the destination. In Phone and All off, leave directional keys idle.
