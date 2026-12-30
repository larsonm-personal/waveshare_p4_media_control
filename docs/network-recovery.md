# When the network goes away

The puck keeps trying to join its configured Wi-Fi. After a router
restart, check **Network** on the dial for its address. A working dial
can show a Webmin retry message while the HTTPS listener restarts.
Open the displayed address, sign in and reopen setup if needed.

An interruption never queues a new press for later. If a device received
a command just before the connection failed, it may already have acted.
Check the equipment before trying again. A scene can still use its own
[bounded checks for a requested state](../rust/app/policy/src/scene/retry.rs)
while its route and authority remain valid.

The [original study](network-recovery-baseline.md) preserves the earlier
failures and timings. This page describes the current implementation,
[repeatable tests](#repeating-the-checks) and [remaining room checks](#on-the-board).
The recovery tests use simulated equipment and temporary flash. The puck
owns these connections. The [optional desktop viewers](network-recovery-baseline.md#optional-desktop-tools)
are separate prototypes with their own retry policies.

## What a user will see

| Connection | Automatic behavior | When to intervene |
| --- | --- | --- |
| Wi-Fi | Retries startup, association and address acquisition. Shows current progress on the dial. | Correct a changed SSID or passphrase in local setup. |
| Webmin | Retries startup on a usable lease. A stalled dashboard disables input and asks for fresh state. | After a lease change use the new address and log in again. |
| Denon | Rechecks the expected model after a disconnect, including a clean HTTP close. | Check the actual unit at a reused IP before turning the dial. A model match cannot distinguish two units of that model. |
| Home Assistant | Continues reading healthy switches. Retries network, clock and service failures with a delay. | Restore access and tap **Refresh** after a refusal, or enter a replacement token. For plain HTTP see [network changes](#home-assistant-access). |
| LG webOS | Checks both sockets. Resumes with its saved identity and refreshes app and input information. | Wake a sleeping TV. A refused registration requires **Refresh** after access is restored. Approve a replacement explicitly. |
| Shield / Android TV | Reopens a lost or silent remote and checks its identity. | A changed certificate requires review. Never assume that a new responder at the same address is the original Shield. |
| HEOS | During a comparison reconnects and finds the player again. Records a gap while Denon continues. | Start a new comparison after logout, lease loss, a route change or the end of the recording. |
| Cast | Drops unavailable playback on a failed status read, disconnect or route change. | Select **Start** once the intended player and app are back. |

## Losing the Wi-Fi lease

The [station policy](../rust/app/policy/src/network/association.rs) has one
join outstanding. It samples every two seconds and handles a disconnect
notification immediately. It allows 15 seconds for association, then
20 seconds for a usable lease. A missing callback cannot leave the join
pending forever. Failed attempts wait 1, 1, 1, 2, 4, 8, 16 and then 30
seconds between attempts. Success resets that delay. These are scheduled
delays. Driver calls, sampling and the attempt itself also take time.
Missing credentials and explicit shutdown keep the policy idle.

The [radio adapter](../rust/app/product/src/board/wireless.rs) reopens the
saved settings when initialization needs another try. The
[SDK adapter](../rust/bridge/station.c) remembers completed initialization
steps. Wi-Fi credentials stay out of the scheduling state. An unexpected
SSID, unusable address or invalid mask cannot open the room.

### Changing the lease without going offline

The [room](../rust/app/product/src/board/network.rs) compares the interface,
SSID, address and mask. A signal change updates the bars. A material change
revokes browser control, closes setup, interrupts the scene, discards
recording and Cast state and replaces the equipment subscriptions. It drops
the old inbox before waiting for HTTPS shutdown. A queued edit cannot cross
into a new session. An in-flight command may still have reached its peer.

A [listener](../rust/app/webmin/src/inbox.rs) retries independently of the
station. There is one active server or one scheduled start. Lease loss
discards that schedule. The dial can still show status, accept touches and
poll equipment during startup failures. If the set of devices changes
mid-tap, the dial can discard that contact. Check the displayed state
and make a new tap if needed. The [touch test](../rust/app/controller/tests/contacts.rs)
queues a Scenes tap just before the equipment changes, verifies that its
release does nothing, then checks the first fresh tap.

### Browser connected to the puck

The [dashboard](../modules/local_admin/room/room.js) allows six seconds for
each API request, including the response body. This covers setup, sign-in,
handset lookup, state, dial reads and input. A long pairing operation can
continue while its separate status checks succeed. The state and dial
feeds each allow one current read.

When you return to a tab, the dashboard asks for a new state before
restoring controls. This also works if the first reply arrived in the
background. The [dial](../modules/local_admin/room/live.js) discards a
pending gesture on interruption. A failed POST is never replayed. A 401
on a current dashboard read requires a login. A late reply from a
previous session cannot log out the new one. If the address changed,
use the one displayed on the puck.

## Six independent server failures

### A different receiver at the saved address

The [HTTP transport](../rust/clients/transport/src/http.rs) exposes a
connection generation. The [receiver client](../rust/clients/denon/src/lib.rs)
can reuse a model check only while that same connection is active.
After a clean close, an error or a change of target it checks the next
operation again. The [receiver worker](../rust/app/equipment/src/receiver.rs)
keeps prior-session diagnostics out of new readings. An occasional idle
keep-alive drop can restart a read. The separate preflight on a volume
command checks the target, cancellation, current level and original deadline.
A lost reply leaves a write uncertain. It never triggers a duplicate step.

Some servers close even the identification response. Perform one model
check immediately before the operation in that case. Requiring a persistent
connection would lock those receivers out or produce a loop of identity
requests. Two separate HTTP requests cannot prove that a responder did
not change between them. The supported device information in the fixtures
provides only the model. Reserve the receiver's IP in
DHCP and check the actual receiver after equipment changes.

### A silent connection and a delayed TV key

The [LG client](../rust/clients/players/src/webos.rs) maintains separate
control and input [WebSocket health](../rust/clients/players/src/lib.rs).
It probes at five-second intervals and expires evidence at 15 seconds.
A matching pong or validated inbound message supplies evidence. Writing to
a socket or polling an empty queue cannot renew it. On reconnection it
uses the saved identity and obtains current foreground app and input
information. It must hear back on the input connection to enable keys.

For a button it sends both challenges together and allows up to 450 ms
in the equipment worker for the matching replies. Losing either answer
blocks that press. Cancellation and the job deadline still apply. This
reduces the time a key could be sent to an already stalled TV. There is
always a race if the network fails after the last check or the TV buffers
a delivered key. A later reconnection cannot recall it.

### Saved TV and Shield identities

The [TV test](../tests/standalone/check_identity.mjs) and
[Shield test](../tests/standalone/check_shield.mjs) change responders on
the saved address. In both cases the original device returned in the
same boot after a certificate mismatch. A rejected LG registration stopped
automatic attempts. An explicit refresh worked once the saved key was
accepted again. An IP move requires review and approval. Discovery does
not silently transfer an existing pairing. A DHCP reservation is useful
for local devices.

### HEOS startup, stale progress and a changed player

The [HEOS observer](../rust/clients/players/src/heos.rs) waits up to five
seconds for the list and another five for registration and initial state.
After eight quiet seconds it requests playback state. If that request
gets no matching state within five seconds, the stream is unavailable.
New playing reports omit a position older than eight seconds. An empty
poll does not create a report. A confirmed pause can remain valid
without changing the event time.

The [driver](../rust/app/equipment/src/drivers/heos.rs) records a single
gap for a continuous failure. It distinguishes missing player, stalled
discovery, unanswered state and loss of the stream. It reconnects within
the original 60-second comparison, starts with an empty parser, matches
the receiver address in a new list, subscribes and reads the new player
ID. It never interpolates across the gap. Denon sampling has its own
worker. Finishing, discarding, signing out, stopping the watch or changing
the receiver, route or lease ends the old subscription. The reader issues
only discovery, registration and status requests.

### A working Home Assistant server with one failing switch

The [poll scheduler](../rust/app/equipment/src/drivers/assistant/poll.rs)
tracks individual switch deadlines. Normal passes are 2.5 seconds apart.
A missing entity, bad reply or isolated transient failure puts that slot
aside for eight seconds. The next regular pass after that deadline may
try it again. Other roles keep their own sample times. Controls can take
priority between reads. An unknown or expired state cannot satisfy a scene
guard.

On a read, a transport failure, certificate failure or rate limit delays
the endpoint for eight seconds. A second consecutive transient error in a
pass also starts that cooldown. Refresh does not bypass a server cooldown. A 401
or 403 parks automatic reads and explains how to resume. Changing the
account retires old work. No failed read schedules a write.

The [service client](../rust/app/equipment/src/drivers/assistant.rs)
also respects a 429, certificate failure or access refusal on commands.
It holds off on further requests, including the immediate switch check.
A lost reply is different. The switch may already have changed, so the
puck can read the actual state. It never resends the command to find out.

### Home Assistant access

Prefer a verified HTTPS hostname. An address change in DNS can work with
the same approved origin and a new valid certificate. The live profiles
check the certificate chain, hostname and validity interval. A TLS failure
reports a certificate or clock problem and keeps retrying securely.
Other clients can continue while that happens.

- The board requests an NTP server via DHCP option 42, or uses a
  [configured time server](../modules/wifi_settings/README.md#file-format)
  if one is approved. The clock starts asynchronously on a usable lease.
  There is no hard-coded public time service. SNTP assumes a trusted time
  source and network. It does not authenticate time replies. All retry,
  input and recording deadlines use elapsed time.
- The normal emulator gets the host time at boot. The isolated test can
  start with an unset clock and deliver a simulated NTP response. It uses
  the same [clock setup](../rust/bridge/clock.h) as a configured board.
  See [ESP-IDF network time](https://docs.espressif.com/projects/esp-idf/en/stable/esp32p4/api-reference/network/esp_netif_programming.html)
  and [HTTP client](https://docs.espressif.com/projects/esp-idf/en/stable/esp32p4/api-reference/protocols/esp_http_client.html).
- Plain HTTP needs explicit consent and a local IPv4 origin. The
  [account](../rust/app/profiles/src/account.rs) binds its saved token
  to the origin, Wi-Fi name, subnet and mask. A new host address for the
  puck within that subnet is fine. A changed network blocks reuse, even
  through the blank-token form. Returning to the original network restores
  the original binding if the account was left alone. Re-enter the token
  once for an older HTTP account. Existing HTTPS accounts keep their
  origin binding.
- Anyone who can observe plain HTTP traffic can read the token. The
  network binding cannot distinguish a substitute server at the same
  address or a different network using the same SSID and subnet. Use
  disposable credentials on a controlled network for replacement tests.

## Repeating the checks

Run these from the repository root with the [normal development
environment](../desktop/firmware/README.md). The station test uses a
simulated clock. The firmware tests require the ESP-IDF Python environment,
an installed ESP-EMU checkout and the project's Node dependencies. They
use temporary flash, loopback peers and disposable keys. Leave real
Wi-Fi, receiver, HA and pairing credentials out of these tests.

~~~powershell
cargo test --manifest-path rust/Cargo.toml --locked -p puck-policy --lib network:: -- --nocapture --test-threads=1
node modules/local_admin/tests/check_feed.mjs
node modules/local_admin/tests/check_portal.mjs
python -B -m desktop.firmware.tests.standalone $env:ESP_EMU_DIR hardware/build-live/board-merged.bin --outages
~~~

- The [station traces](../rust/app/policy/src/network/tests.rs) cover
  immediate errors, repeated disconnects, lost callbacks, a missing
  lease and wrong networks. They include six short interruptions and
  failures lasting one and ten minutes, both at startup and in use.
- [Receiver and paired peers](../tests/standalone/check_identity.mjs)
  cover clean closes, a changed model, pairing refusal and replacement.
  The wrong model must receive zero zone requests, diagnostics or writes.
  A new authorized turn on the matching receiver must arrive once.
- [HEOS](../tests/standalone/check_heos.mjs) starts late, omits replies,
  returns a wrong address, pauses, stops reading and drops a split packet.
  New player IDs must appear in the original recording. Exercise every
  stop path and the original recording limit.
- [Server outages](../tests/standalone/check_recovery.mjs) include
  [each switch position and account failure](../tests/standalone/switch_replies.mjs)
  and [independent LG stalls](../tests/standalone/silence.mjs). Check
  early and late presses on stalled sockets, including after traffic
  resumes. Require zero delayed keys and exactly one new authorized Up.
- Run the [regular standalone suite](../desktop/firmware/tests/standalone.py)
  without flags for the other controller and browser cases. The
  [packed dashboard test](../tests/standalone/dashboard.mjs) opens a
  background tab, stalls response headers and bodies, interrupts sign-in
  and setup, retires late replies and loses an input receipt. The
  [service check](../tests/standalone/check_assistant.mjs)
  compares a lost reply, a 429 and a 403. Count requests before and after
  recovery to catch a burst of reads or a repeated command. The
  [scene check](../tests/standalone/check_scenes.mjs) includes a failed
  outlet guard before dispatch.

### All six clients during two lease interruptions

The following second image enables a test-only link adapter, lease
injection, test time and a temporary CA restricted to
`https://ha.fixture.test:8123/`. Use only the separate build directory.
Reconfigure to renew the short-lived certificates. Serialize IDF builds
in one checkout because the component manager owns a shared directory.

~~~powershell
Push-Location hardware
idf.py -B build-recovery -D PUCK_LIVE_ROOM=ON -D PUCK_NETWORK_TRIAL=ON -D PUCK_TIMING=OFF reconfigure build
Push-Location build-recovery
python -m esptool --chip esp32p4 merge-bin -o board-merged.bin '@flash_args'
Pop-Location
Pop-Location
python -B -m desktop.firmware.tests.standalone $env:ESP_EMU_DIR hardware/build-recovery/board-merged.bin --recovery hardware/build-recovery/fixtures
~~~

The [transport test](../tests/standalone/check_transport.mjs) checks
separate responders sharing a port and filters the simulated DNS answers.
The [HTTPS case](../tests/standalone/trial/https.mjs) changes DNS answers,
starts with an unset clock, supplies time, and tests expiration, wrong
hostname, untrusted issuer, a new valid certificate and credential
revocation. Count authenticated requests at each server. A failed
certificate check must send no HTTP request.

The [lease test](../tests/standalone/trial/leases.mjs) runs Denon, LG,
Shield, HA, HEOS and Cast together. It changes signal strength, drops
the lease twice with an incomplete HTTPS request and a held switch read,
changes the address directly, narrows the mask and switches Wi-Fi names.
Check startup and rejoin listener failures, independent local touch
and receiver reads, one successful start per lease, invalid old cookies,
fresh readings and no unintended writes. HEOS and Cast require new starts
after lease loss. Finish with one fresh Shield key.

The guest runs the real room and client code. The virtual cable stays up
while the test changes station observations. These checks cannot exercise
the external radio, a DHCP exchange with an access point or TV standby.
The [release checks](../hardware/release/tests/test_board_inputs.py)
reject test adapters and the test CA before signing a board image.

## On the board

Record each case under [NET-05](backlog.md#network-recovery). Use the
physical dial and phone with the PC and companion services off. The
[release rehearsal](../hardware/release/README.md) defaults to unprotected
NVS. That build cannot save or unlock real credentials. Complete BOARD-03f
with protected storage before testing a live station. Capture
elapsed times, state changes and command counts without account names,
tokens or device identifiers. A clean recovery leaves no pending controls.

1. Boot with the access point off. Also interrupt a running session.
   Restore after a minute, then ten minutes. Delay DHCP and try a bad
   passphrase. Check the status screen and local setup. Repeat with a
   renewed IP, a changed mask and the original IP.
2. Check DHCP option 42 and an explicit server separately. Withhold time
   at cold boot, correct it and verify HTTPS resumes. Test DNS and HA
   restarts, credential refusal and a single unavailable switch while
   the other devices remain usable. Use a disposable test account.
3. Confirm normal webOS idle and standby behavior on the installed TV,
   including reply time for both pings and one fresh key after waking.
   Check ordinary Shield restart and both identity refusals with test
   peers. Never approve a substitute solely because it kept the address.
4. Check the supported receiver information for a stable per-unit field
   across power cycles. If available, bind it only on approval and
   require explicit replacement. Keep the identifier private. Compare
   actual volume with the display before and after a restart. Check a
   paused HEOS player, a recording gap, an input change and opt-in Cast
   restart. Verify no phantom steps, replayed keys or repeated scenes.
