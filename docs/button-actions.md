# Bindable equipment actions

**Available now.** Open **Edit buttons** in the [offline simulator](../desktop/firmware/README.md#edit-buttons-in-webmin) or the [live Webmin](live-room.md#use-the-dial). Both use the [same page definitions](../modules/page_config/README.md#equipment-buttons) as the [USB pages folder](../src/defaults/README.md#edit-one-page). An enabled button on the live dial can change Denon compression, control a Home Assistant switch or light, or [activate a lighting scene](#bind-a-lighting-scene). The [backlog](backlog.md#bindable-equipment-actions) covers LG controls.

Use **Settings > Shortcuts** or the **Shortcuts** button in live Webmin to [bind a keyboard combination](keyboard-shortcuts.md#assign-a-shortcut). Shortcuts use the same action definitions and equipment checks, even when every dial position is occupied.

## Choosing a button

In **Edit buttons**, browse by configured device to see what it can do. Choose an action and its value, then pick a compatible position. Starting from an existing button opens the same menu filtered for that position. Local navigation, playback, scene shortcuts and saved IR buttons appear alongside equipment. For example, **Home > Right > Denon > Dynamic Compression > Medium** previews a button labeled "Medium". Give it a short custom label in Webmin or JSON. Editing, moving and previewing a button sends no equipment commands.

- **Set a value** with one tap. "Lamp on" and "Lamp off" work independently. A second tap on "Lamp on" leaves it on.
- **Press a handset key** on the live dial. Choose **LG TV keys** or another installed remote in either picker. The [binding](full-remotes.md#bind-a-remote-key-to-home-or-a-shortcut) follows the assignment in Remote layouts, including its IP and IR policy.
- **Activate once** to run a saved lighting scene. Another deliberate tap runs that preset again.
- **Choose on tap** opens a value list. Try **Home > Right > Denon > Dynamic Compression > Choose on tap**. The saved **DRC** button shows the current level and offers only supported choices. Scroll with the knob or a drag. Tap a level to request it through the same receiver checks and retry policy as a fixed button. Use Up or Down and Enter with a keyboard. **Back** or Esc cancels. Scrolling leaves volume alone.

In `pages/home.jsonc`, the equivalent `right` entry is `{ "device": "denon", "action": "compression", "choose": true }`. The [value list](../rust/app/panel/src/pages/lists.rs) uses the same scrolling and touch coordinates as Settings. If the receiver changes input or stops reporting the control, the list closes. Open it again to see the new choices.

## Bind a lamp

1. Copy the `lamp` member from this example into `switches` in `room.jsonc`. Keep the existing roles and separate members with commas. Apply the [USB settings](live-room.md#edit-settings) or use [Edit room](../desktop/firmware/README.md#edit-room-in-webmin) in the simulator. The lamp needs no scene or group.

   ```json
   {
     "lamp": { "label": "Reading lamp", "via": "home_assistant", "feedback": "state" }
   }
   ```

2. Open **Connect Home Assistant > Find devices** in Webmin. Assign **Reading lamp** to a single `light.*` or `switch.*` entity and save. You can instead set `switches.lamp.entity_id` in `home_assistant.jsonc`. Keep the other assignments. A blank ID unlinks just this role. See the [offline walkthrough](../desktop/firmware/README.md#test-a-lamp-button) for the built-in test server.
3. In **Edit buttons > Home**, select **Right > Home Assistant > Power > Reading lamp > On**. Set **Label** to `Lamp on`. Repeat for **Left** with **Off** and `Lamp off`. Preview the draft and apply it. This writes the following object in `pages/home.jsonc`.

   ```json
   {
     "top": "mute",
     "right": { "device": "home_assistant", "action": "switch", "target": "lamp", "value": "on", "label": "Lamp on" },
     "bottom": "scenes",
     "left": { "device": "home_assistant", "action": "switch", "target": "lamp", "value": "off", "label": "Lamp off" },
     "center": "play/pause"
   }
   ```

The picker lists public roles even before enrollment. It appears when at least one role is eligible. A tap requires an available device. The puck requests a fresh reading, skips an already satisfied request and confirms changes by reading again. A missing reply alone never triggers another write. `scene_worker.timeout_ms` and `max_attempts` limit retries. The equipment log identifies the public role.

Use a different entity for each role. The picker excludes outlets in the receiver power guard and any group with a receiver startup delay. The JSON validator enforces the same rule. To change the lamp later, reassign `lamp` and keep both buttons.

## Bind a lighting scene

A puck scene selects a playback setup. A [Home Assistant scene](https://www.home-assistant.io/integrations/scene/) applies the states saved in Home Assistant. Check every target there first. Choose a lighting-only preset, such as an existing Lutron movie preset exposed as a `scene.*` entity. The puck cannot tell which devices the preset affects.

1. Add this top-level member to `room.jsonc` alongside `switches`. Keep the other settings, then reload. The role name is public and must be distinct from any switch role.

   ```json
   {
     "lighting_scenes": { "movie_lights": { "label": "Movie lights" } }
   }
   ```

2. In **Connect Home Assistant > Find devices**, check the name and full entity ID next to **Movie lights**. Select the reviewed preset, keep the existing outlets and save. Alternatively, edit `lighting_scenes.movie_lights.entity_id` in `home_assistant.jsonc` and reload. Clearing the ID unlinks it. Try the [offline walkthrough](../desktop/firmware/README.md#test-a-lighting-scene) without touching the room.
3. In **Edit buttons > Home**, pick **Right > Home Assistant > Activate lighting scene > Movie lights**. Set the label to `Lights`. Preview and apply. The resulting object in `pages/home.jsonc` can look like this.

   ```json
   {
     "top": "mute",
     "right": { "device": "home_assistant", "action": "activate_scene", "target": "movie_lights", "label": "Lights" },
     "bottom": "scenes",
     "left": "previous",
     "center": "play/pause"
   }
   ```

Tap **Lights** once and check the equipment log. **Accepted** means Home Assistant acknowledged the request. Check the actual lights to verify the effect. **Uncertain** means the lights may have changed even though the reply was lost. The puck never retries this action. **Refused** means the request was declined or could not be sent. There is no `value` or automatic Off. For a different look, bind another reviewed preset.

While a request is pending, further lighting taps are ignored. Volume and playback stay available. A lighting result never counts as a subwoofer outlet reading, changes the puck's playback scene or starts an outlet retry.

## Proposed actions

The proposed `home` section below adds an LG motion menu. The TV action still needs measurements on the installed set.

```json
{
  "home": {
    "top": { "device": "tv", "action": "trumotion", "choose": true, "label": "Motion" },
    "right": { "device": "denon", "action": "compression", "value": "medium", "label": "Quiet" },
    "bottom": "scenes",
    "left": { "device": "home_assistant", "action": "activate_scene", "target": "movie_lights", "label": "Lights" },
    "center": "play/pause"
  }
}
```

The TV and receiver use their existing pairing slots. Reordering, renaming or discovering another device must never retarget a binding.

## One definition, several views

- **Definitions.** The [page parser](../rust/app/config/src/pages.rs) delegates equipment objects to a [separate parser and list of choices](../rust/app/config/src/buttons.rs). A small table can describe each supported operation, target kind, values, default label and whether it sets state or makes a one-time request. Reuse device enums. Keep the device list outside the layout parser. Return one configured device's supported choices at a time if the full menu exceeds the current Webmin response budget. Do not embed network commands, URLs, service names or credentials in a button.
- **Availability.** Combine those definitions with the paired devices, assigned roles and current reports. A supported setting can be temporarily unavailable. Keep a saved button when its device is offline or removed, explain why it is disabled and allow reassignment. Reject malformed bindings with the slot path. Reject a stale draft if the target changed. Keep the Scenes exit and page-specific navigation rules.
- **Editor.** Both Webmin clients render the [firmware menu](../rust/app/config/src/editor.rs) and use the same [USB validation](../rust/app/config/src/files.rs). The live host checks that the saved buttons, scene definitions and equipment assignments still match before saving. A new playback reading alone does not invalidate the draft.
- **Execution.** Resolve one typed request in firmware from the slot the user saw. Share that decision between [simulated equipment](../rust/app/sim/src/dial.rs) and the [live dial](../rust/app/controller/src/live/dial/equipment.rs). Let the [room](../rust/app/product/src/board/controller.rs) dispatch it to the device client. Use the existing bounded worker for a single desired change. Skip an already satisfied target and read after a lost reply. Stop on a changed route, manual override or replacement request. An isolated button must leave the saved scene and unrelated equipment alone.
- **Feedback.** For a one-time activation, send once and distinguish "Requested" from confirmed equipment state. Never replay after reconnect. Show the result on the puck and log the destination, requested value, transport, retry count and result using public labels. A timeout on one device must leave unrelated controls usable.

## Subtitle controls

ACT-06 remains open for the playback checks. These offline tests intercept the installed libraries' messages in memory. The LG and Shield offer separate manual keys. The default layouts leave both shortcuts unassigned.

| Playback owner | What the pinned clients showed | What to check before exposing On and Off |
| --- | --- | --- |
| LG tuner or built-in app | [aiowebostv 2.0.3](../modules/lg_webos/tests/test_remote.py) sends one `CC` button through [TV CC button](full-remotes.md#assign-an-lg-wheel-or-tv-key) with no target state. | Try TV captions and a built-in app separately. Check who draws the text and whether CC opens a menu or toggles. An HDMI port alone cannot identify an external player. |
| Shield app | [androidtvremote2 0.3.3](../modules/android_tv/tests/test_remote.py) sends one short `KEYCODE_CAPTIONS` through [Toggle captions](full-remotes.md#assign-a-shield-shortcut). The adapter rejects explicit subtitle On and Off. | Check the actual app and track. A foreground package alone cannot establish support. Never repeat a toggle to reach a guessed state. |
| Existing Cast media session | [PyChromecast 14.1.1](../modules/cast_status/tests/test_subtitles.py) requested just the chosen text ID for On and an empty active list for Off, twice each. Neither request preserved an active audio ID. A new media session with omitted track fields retained the previous client's cached tracks, active IDs and edit flag. | Require fresh track, active-ID and capability data for the same session and item. Verify other tracks stay selected. A submitted edit cannot confirm an on-screen change. |
| Panasonic disc | [panacotta 0.2](../modules/panasonic_bluray/tests/test_remote.py) rejected UB key requests. The [catalog](ir-catalog.md#compare-handset-keys) has a combined Off/On label. | Check player CC setup separately from disc subtitles and the title's own menu. |

The [puck comparison](live-room.md#compare-the-tv-and-receiver) is read-only.
The [Cast parser](../rust/libs/player-wire/src/cast.rs) joins the current
item's [track list](https://developers.google.com/cast/docs/reference/web_receiver/cast.framework.messages.MediaInformation#tracks)
to its [active IDs](https://developers.google.com/cast/docs/reference/web_receiver/cast.framework.messages.MediaStatus#activeTrackIds).
It counts TEXT tracks with the CAPTIONS or SUBTITLES
[subtype](https://developers.google.com/cast/docs/reference/web_receiver/cast.framework.messages).
A [forced track](https://developers.google.com/cast/docs/web_receiver/tracks)
can be active independently of the user's preference. Track counts alone
cannot establish who draws the text or whether an app supports a setter.
Do not build a write from the counts. An [explicit track selection](https://developers.google.com/cast/docs/reference/web_receiver/cast.framework.messages.EditTracksInfoRequestData)
can affect other tracks, including audio.

For each route, start with a visible subtitle track. Try On twice, Off twice and a title without subtitles. Record the owner, available tracks, selected track and visible result each time. Change the app or input while an operation is pending. A changed owner cancels the request. An uncertain response must never redirect the press to another device.

## Device research

| Choice | What to try | What would count as working |
| --- | --- | --- |
| Denon Dynamic Compression | Start with [the existing receiver commands](../modules/denon/README.md) and [scene audio settings](../src/defaults/scenes.json). Keep Audyssey Dynamic Volume separate. | Confirm the value on the same input and listening mode. The [receiver manual](https://manuals.denon.com/AVRX3900H/na/en/GFNFSYvdfworfs.php) limits compression to compatible signals and excludes Auto for DTS. Check Loudness Management without silently changing it. |
| LG motion and upscaling | Compare [TruMotion](https://www.lg.com/ca_en/support/product-support/troubleshoot/help-library/cs-CT20098005-1399372020442/), [Super Resolution](https://kr.eguide.lgappstv.com/manual/w24/global/Contents/settings/picture/clarity_k_u_b_e_c_a_t_j/enga/w24__settings__picture__clarity_k_u_b_e_c_a_t_j__enga.html) and [AI Picture Pro](https://www.lg.com/us/support/help-library/lg-how-to-enable-ai-picture-pro--20154860021152) with the installed TV's menus. Check whether the player already scales the source. | Record which setting actually changes the intended behavior. Try a built-in app and the AVR HDMI input, with SDR and HDR where available. Confirm a change and restore the original in that same context. |
| LG brightness | Identify the exact [brightness setting](https://eguide.lgappstv.com/manual/w21_mr10/global/Contents/settings/picture/brightness_k_u_b_e_c_a_t_j/enga/w60__settings__picture__brightness_k_u_b_e_c_a_t_j__enga.html). Panel light output, peak brightness, black level and automatic energy saving do different jobs. | Use the TV's label and observed values. Check whether changing picture preset or signal locks the control. Avoid changing the whole preset for a single adjustment. |
| Subtitles | [LG's caption guidance](https://www.lg.com/us/support/help-library/if-closed-captions-aren-t-showing-on-your-lg-tv-CT10000018-20155548538805) distinguishes TV captions from player and app subtitles. Test each real playback route. | Confirm explicit On and Off separately on the owner. A CC key that opens a menu or toggles is a distinct manual action. An unknown owner or unavailable track disables the relevant choice. |
| Home Assistant | [Enrollment](../modules/ha_enrollment/README.md) supports selected switches, lights and reviewed lighting scenes. Use the existing account and the [service API](https://contributors.home-assistant.io/core/internals/rest-api/). | Read back on/off for individual switches and lights. [Activating a scene](https://www.home-assistant.io/actions/scene.turn_on/) is a request. It has no generic Off inverse. Keep room power interlocks independent. |

**LG library boundary.** The installed [aiowebostv 2.0.3](https://pypi.org/project/aiowebostv/2.0.3/) has a generic request method and a CC key. Its endpoint constants alone do not establish picture-setting writes. Use [Check picture settings](live-room.md#compare-the-tv-and-receiver) to compare the installed TV with [read-only observations](../modules/lg_webos/README.md#picture-observations) from that paired client. [bscpylgtv](https://github.com/chros73/bscpylgtv/blob/master/bscpylgtv/webos_client.py) has input- and preset-aware picture methods that use internal Luna services. Evaluate it as a separate dependency only if the current client falls short. Record permission failures and firmware differences. Keep unverified writes disabled and recheck feasibility on the P4 before relying on a PC-only library.
