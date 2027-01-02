# Private IR buttons

The [practice guide](../desktop/firmware/README.md#ir-practice) uses the
P4's own private storage. It currently accepts fictional short presses
only. A saved candidate cannot send IR, change an assignment or authorize
fallback. No PC, catalog lookup or rebuild is needed to maintain the list.

## Isolated receiver session

Run [IR practice](../desktop/firmware/README.md#ir-practice) with
`--case ir_session` for the full [four-boot check](../tests/standalone/check_ir_session.mjs).
The host provides ESP-EMU, virtual storage and a Webmin client. No desktop
IR service, real remote, network equipment or Home Assistant is needed.

1. Boot with empty private storage and a [synthetic index](../tests/standalone/ir_fixture.mjs)
   at `ir/index.bin`. Start Identify, then tap Back during the scan. Check
   the menu reappears and the retired generation cannot publish a result.
   Identify again. Answer Yes to Guide and preview **1. Luma Arc**.
2. Save Info, review it, then test once on the TV recorder. Reading status
   again must still show one recording and an unknown effect. Choose
   Worked and explicitly assign the approved token to TV Up.
3. Remove the index and reboot with the same flash. Check that approval
   survived, the recorder count started at zero and one handset tap
   recorded one waveform.
4. Repeat from empty flash without a catalog. Keep the first observation
   manually, test and approve it, bind it and reboot again before use.

The [P4 worker](../rust/app/product/src/device/infrared/worker.rs) opens
a fresh loopback connection to an [emulated receiver](../rust/clients/ir-history/src/fixture.rs).
The [history client](../rust/clients/ir-history/src/receive.rs) checks
the selected identity and reads one or four new observations. Only a
complete batch is eligible for review. Each search borrows the mounted
index in chunks. Back, End, loss of setup, a route or network change,
or loss of the mount invalidates pending work. The emulator mounts its
USB files at boot. The installed board build excludes this client,
peer and guide.

### Reading a match

**Identify** searches the mounted index. **See profiles** keeps all
two-button timing matches, even if a family has no recognized key names.
Only a **Yes** answer filters by a listed key. The puck then asks another
question if a recognized key still separates the remaining profiles.
It favors the most even split among profiles with recognized names.
Uppercase and lowercase spellings count as the same key. A combined
label such as Guide / Help stays separate from Guide.

Use **Skip** for an uncertain answer or **No such key** if the button
is missing. Both keep the current candidates and move past that question.
**Back** undoes one step, including any filter it added. **See profiles**
lets you stop answering at any point. When no useful question remains,
the guide shows all remaining matches. The [catalog comparison](ir-catalog.md#p4-follow-up-questions)
illustrates where that can still leave a tie. **By brand** browses the
built-in fictional examples.

The [results](../rust/app/product/src/device/infrared/results.rs) show
three entries per page in score order. Each number identifies a match
in the original report, so numbers can have gaps after filtering.
Use **More** and **First** to move through a long list. Short labels
include the brand when it fits. Select a number to check the full path.
The score is the larger of the two button errors in microseconds.
A tie or a low error cannot establish the model of a physical handset.

Use **Next** and **Previous** to read the path and the catalog names
matched to Info and Menu. Names with the same frame number for one
button are aliases. Different frame numbers denote equally close
waveforms. **Unnamed** indicates an empty catalog label. **Back** returns
to the same list page. **Save Info** still uses the original observation.
The suggested name for the default receiver is Practice / Info. Review
and confirm it separately. No preview sends a frame or changes a binding.

| Path | What the test can establish |
| --- | --- |
| Independent practice recorder | The P4 can use the approved private waveform with HA disconnected. A count confirms local delivery only. |
| HA integration | Run [assistant](../tests/standalone/check_assistant.mjs) separately. A mock HA advertises entities and learned names and handles the LG Up fallback through `puck_ir/send_command`. This route requires an available HA account and service. |

### Browsing with the knob

In the live emulator, turn counterclockwise to advance and clockwise
to go back, as in Settings. A turn stops at either end of a list.

| Where you are | One step moves to |
| --- | --- |
| After selecting a brand | The next or previous brand |
| Inside a brand preview | Another profile of that brand |
| In the identification results | Another page of up to three profiles |
| Inside a match | Another part of the path or a matched key name |

Tap to select. **Back** returns to the list page you came from. Turning
while holding a profile cancels the press even at the end of the list.
A page change also expires the previous phone choices. Turns cannot
answer questions, save a button or start a test. The volume knob
resumes normal operation after **End**.

The [IR dial check](../tests/standalone/check_ir_dial.mjs) starts on the
first page of five synthetic matches. Opening the Stats alias for Orca
Sea took four taps with touch alone, or one tap and three detents with
the knob. Both paths produced identical screen pixels. The simulated
Denon received no commands while browsing. A new detent after closing
the guide lowered its volume by 0.5 dB. These counts exclude setup
and return. Timing, grip, physical step direction and wrong taps still
need a [handset playtest](backlog.md#closet-ir).

### Emulator measurements

One live ESP-EMU run used 6,403 fictional families in 1,349,566 bytes.
A complete search took 243,132 guest us. Free byte-addressable heap
started at 30,347,783 bytes and reached a local minimum of 30,319,295
bytes during the search. The 28,488-byte drop includes concurrent room
work and excludes the already mounted pack and worker startup. During a
separate cancelled search the menu reappeared 142,916 guest us after
pointer injection. These measurements use guest time and vary with
scheduling. The tests check cancellation and behavior without requiring
these exact numbers.

The live emulator app grew from 0x4326e0 to 0x4f52f0 bytes (+797,712)
with the encrypted client and test peer included. Its 0x600000-byte
slot has 1,092,880 bytes free. Measure installed costs separately when
integrating the real receiver.

For [closet and board qualification](backlog.md#closet-ir), use IR-02
for distinct presses and a reversible effect, IR-07 for two real
remote families and IR-10 for one observed appliance test. Repeat
steps 2 to 4 on installed hardware in IR-11, recording emitter reach,
network state and appliance behavior separately. A synthetic recording
cannot establish optical delivery or authorize automatic retries.

## Names and review

Use 1 to 14 ASCII letters, digits, dots, underscores, hyphens or spaces for
each field. Leading and trailing spaces are invalid. The remote and button
together must be unique ignoring ASCII case. For example, TV / Info and
AVR / Info can coexist. Use Webmin to enter custom names. The dial can
save the suggestions and review a change submitted from the phone.

The [room guide](../rust/app/product/src/device/infrared/library.rs) stages
one proposal at a time. Cancel, End, expiry or loss of setup ownership drops
the proposal. Hide leaves the visit running. A stale request cannot confirm
a different page. Confirm checks the original library revision before writing.

| Operation | Identity and evidence | Binding review |
| --- | --- | --- |
| Save | New candidate with the original timing sequence, terminal idle if present, practice source, boot and press number. Carrier is unknown and repeat was unflagged. | No existing reference can select it. |
| Rename | Preserve identity, frame and evidence. | Existing links keep working. |
| Replace | Take a new press, change the frame revision and return to candidate. | Count every link to the old frame. Those links stop resolving. |
| Delete | Remove only the selected entry. | Count links that will become unavailable. Reusing a name cannot restore them. |

A reference includes a random library identifier, creation revision and
frame revision. Revisions advance even when deleting the last button.
The [profile store](../rust/app/profiles/src/infrared.rs) records the
latest observation for a specific target, emitter and effect.
The guide counts active handset references when the visit begins.
It checks the settings and equipment revision before each decision.
A changed selection closes the visit. Saving another copy of a signal
never copies its approval.

## One test and one observation

The [recorder](../rust/app/product/src/device/infrared/trial.rs) is
inside the emulator firmware. The practice source always supplies an
Info press. The two appliance choices are the simulated TV and Shield.
A custom button label does not change the intended effect. Check the
target, button and warning before using **Test once**.

The room task consumes the numbered choice and commits an unknown
outcome before passing one frame to the recorder. A write failure stops
the test. A crash after activation can leave an unknown outcome even
if the recorder never received the frame. Reopening the guide, restoring
flash or fetching status cannot dispatch a pending test. The recorder
keeps the most recent practice frame and a count in RAM until reboot or
reset. Only the count is reported in the private practice session.

Choose **Worked**, **Wrong effect**, **No effect** or **Unknown** in
the observation step. Each button retains its latest attempt. A missing
observation stays unknown. A new test immediately retires the prior
approval for that button. Even a successful retest requires reassignment.
Real transmitter and appliance checks are separate field work.

### Testing the same signal under another name

Suppose TV Up uses a tested Info recording. A second capture named
Spare / Display can contain the same signal. Before testing it, check
the binding count for each appliance. The confirmation screen shows
the effect on the selected appliance. **Cancel** keeps the current
assignments working.

When you choose **Test once** for the TV, the puck retires any TV
approval for that identical signal in the same write that starts the
new attempt. The original entry shows **Retest required**. Even if
power fails before you answer, deleting Spare or renaming a button
cannot restore the old approval. After a successful observation,
[assign the tested button again](#handset-routing).

The practice recorder compares every pulse and the terminal idle
exactly. Capture numbers and names do not distinguish signals. A
different waveform or another button approved for Shield keeps its
own approval. The button you selected always loses its previous
approval, even when you change appliances. This comparison applies
to a single practice recorder with an unknown carrier and no repeat.
The [emulator check](../tests/standalone/check_ir_review.mjs) covers
cancellation, interruption, reboot and reassignment.

## Handset routing

Only **Worked** makes a practice button selectable for that appliance.
The handset stores an opaque reference to the library and successful
attempt. The [editor](../modules/local_admin/room/ir_editor.js) keeps
the recorder and Home Assistant commands in separate drafts. Changing
the destination affects the whole handset. Undo restores the original
key and requires its original destination.

| Choice | Behavior |
| --- | --- |
| IP only | Use the direct action. The recorder is inactive. |
| IR only or explicit learned IR key | Send a deliberate eligible handset press to the selected practice recorder. |
| IP first | Prefer an available direct action. Only a matching Info action can use a tested Info backup when the API is unavailable at selection. A lost IP response never triggers a second send. |

The existing handset permissions still protect power, volume, input
and other API-only controls. The recorder has no receiver power action,
scene route or HA entity. It cannot bypass the shutdown checks. The
[dispatch path](../rust/app/product/src/board/dispatch.rs) checks the
single-use press permit and resolves the current approval at use time.
If the reference is stale, clear it or choose a new worked button.
No private waveform can be resolved from a public layout alone.

## Storage and recovery

Both limits apply to a snapshot. It can hold up to 12 buttons and up to
6 KiB of serialized data including evidence. Two sealed blobs of at most
8,250 bytes each share the 80 KiB NVS partition with other profiles. Space
for a replacement and NVS bookkeeping can run out before either limit.

The room task is the sole writer. It seals the proposed snapshot with the
device's dedicated IR key and revision context, writes the inactive slot and
reads it back for validation. One NVS number selects the active revision
and its parity selects the slot. A failed stage or full store leaves the
old selection in effect. After a lost activation reply, read the selector
to determine the outcome. Boot never scans for the newest blob. If the
selected snapshot cannot be opened, the library stays unavailable. End
and reopen after a storage error before retrying a change.

## Privacy, export and erase

Only the private card and its authorized setup session show names. The
phone receives review text and editable labels. Raw timings, capture
identifiers and device secrets stay off the setup API. USB templates,
public backups, general status and logs exclude the library. A saved
layout can contain the opaque assignment reference. There is no
private export or import. Treat virtual flash and emulator snapshots
as sensitive because they can include device keys.

Delete is a logical removal. An older sealed copy can remain in the
inactive slot or in flash pages awaiting garbage collection. A locally
confirmed [factory reset](../rust/app/profiles/src/reset.rs) retires
the selector, both slots and the IR key under the retryable reset marker.
It also removes the other private profiles. This makes no physical
overwrite guarantee. External copies of virtual flash are unaffected.

The [fault tests](../rust/app/profiles/src/tests/infrared_library.rs)
exercise interrupted updates, lost replies, capacity and stale references.
The [isolated P4 scenario](../tests/standalone/check_ir_learning.mjs)
uses synthetic data and boots again with its own saved flash. The
[review check](../tests/standalone/check_ir_review.mjs) discards a
response, retries the stale request and reboots before answering. It
also exercises target changes and unavailable assignments.
