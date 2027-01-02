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

## Recovery history on the puck

The [room task](../rust/app/product/src/board/mod.rs) owns a
[64-entry history](../rust/app/equipment/src/recovery.rs) in RAM. It is
available to the controller even when Webmin is down or no browser is
connected. Each entry uses milliseconds since boot. Older entries are
overwritten in order. The overwrite count, listener retry count and
per-service totals survive eviction. A reboot or simulated factory reset
clears them all. No history is written to flash.

- The [station owner](../rust/app/product/src/board/network.rs) distinguishes
  loss, return, direct lease replacement and setup failure. The existing
  full station comparison catches an address or mask change on the same
  network. Webmin records start, ready, offline and retry. Retry reasons
  distinguish HTTPS startup, identity, approval and other setup failures.
  Repeated identical failures add to the retry count without filling the ring.
- [Observation](../rust/app/product/src/board/observations.rs) uses the
  same freshness and failure decisions as the room. Pausing observation
  retires the current readings. A new binding starts with a fresh baseline.
  The recorder distinguishes waiting, reporting, stale, failed and
  degraded service. An unavailable switch can degrade Home Assistant
  while other devices continue reporting.
- Only typed transitions and counts are retained. No names, addresses,
  keys, configuration data, media text, control values or error strings
  enter the record. The ring reserves storage once and removes the oldest
  row before inserting into a full ring. Recording adds no worker lock,
  network request, retry timer or allocation on the steady path.

| Per-worker count | Interpretation |
| --- | --- |
| Queued | A control send accepted by the worker queue. Excludes busy refusals, polls, reads, route checks, guards and setup. A scene may queue several sends. |
| Reports | Worker results collected from the current subscription. Retiring a queue can leave a submission without a report. |
| Uncertain / rejected | Subsets of reports with unknown delivery or a blocked/refused result. |
| Changes | Updates with at least one observed transition between known values. Includes receiver power, input, level or mute, TV power or input, Shield power or app, and switch state. |

A delivery report alone cannot establish an equipment change. An observed
change may have another cause. Recovery from an unknown value, a renamed
input, a diagnostic refresh or a Cast clock tick adds no change. Counts
are per worker, so player commands sent via Home Assistant count there.

The [dial reply](../rust/app/product/src/board/reports.rs) has no history
reader. Its [snapshot encoder](../rust/app/controller/src/view/snapshots.rs)
takes presentation data only. Fresh, cached and unchanged dial checks run
alongside the [recovery tests](../rust/app/equipment/src/recovery/tests.rs).
From `rust` run the following with cached dependencies.

~~~powershell
cargo test --locked --offline -p puck-controller -p puck-equipment -p puck-webmin --lib --test equipment --test reports --test requests
~~~

### Collect a report from a phone

1. With the PC off, sign in to Webmin over HTTPS. Open **Equipment status**
   and choose **Recovery report**. Save a baseline with **Download fresh JSON**.
   Keep the file on the phone. The report omits identifiers and control values
   but can still reveal activity patterns.
2. Close the report and reproduce the interruption. Note the elapsed time
   and what you see on the puck and equipment. The puck keeps recording
   without the phone. Avoid Refresh or a second command while checking
   automatic recovery.
3. After service returns, check Network info on the puck for the current
   address. Sign in again, reopen the report and download before rebooting.
   Each download reads a new snapshot and updates the display. A hidden
   tab or interrupted dashboard discards the displayed copy.
4. Compare worker totals only within one boot. Check for missing rows and
   look at the earliest retained time. JSON events run oldest first, the
   phone shows the newest first. Subtract event times to estimate observed
   gaps. A station return, a ready HTTPS listener and a reporting worker
   can occur at different times. A poll may detect a failure late or miss
   it entirely. If Webmin never returns, record the visible symptoms.
   Rebooting to restore access loses the evidence.

Each explicit read uses authenticated `GET /api/recovery`. No setup grant
is required. The room copies the [typed snapshot](../rust/app/equipment/src/recovery/report.rs)
and the web task builds JSON. The [dashboard test](../modules/local_admin/tests/check_dashboard.mjs)
checks late replies and interrupted downloads. Run the
[receiver case](../tests/standalone/trial/recovery-report.mjs) with the
[standalone runner](../desktop/firmware/README.md#run-one-affected-check)
and `--recovery hardware/build-recovery/fixtures --case recovery-report`.
It uses a disposable station and receiver, refuses the old session and
checks for unexpected requests with polling paused.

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

The [room controller](../rust/app/product/src/board/network.rs) checks the
lease against the configured network before making local addresses available
to equipment clients or updating Webmin's saved network. An unexpected SSID
leaves both offline, even at the old address. A Wi-Fi change saved on the
puck lets Webmin follow the new network once the station joins it. Sign in
again with the existing Webmin password. Plain HTTP access to Home Assistant
still requires its own matching network and subnet.

### Changing the lease without going offline

The [room](../rust/app/product/src/board/network.rs) compares the interface,
SSID, address and mask. A signal change updates the bars. A material change
revokes browser control, closes setup, hides the local password, interrupts
the scene, discards recording and Cast state and replaces the equipment
subscriptions. It drops the old inbox before waiting for HTTPS shutdown.
A queued edit cannot cross into a new session. An in-flight command may
still have reached its peer.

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
each ordinary API request, including the response body. This covers setup, sign-in,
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

### A phone stops halfway through a request

The puck serves HTTPS on one task. It can keep six sockets open, but a
partial request can hold up another phone. The
[listener](../rust/bridge/web.c) allows two seconds of inactivity on a
receive. The first read starts a four-second window shared by headers
and ordinary body reads. Firmware blocks get a longer window after the
headers. The next request gets a fresh window. Both the station and
setup listeners also configure a three-second handshake timeout. IDF
checks it between socket waits, so the measured hold can be longer.
An idle connection between requests does not occupy the handler.

A [body read failure](../rust/app/product/src/admin/sdk.rs) stops dispatch.
The handler can send an error with `Connection: close`. It then tells
ESP-IDF to close that socket. Returning success here used to make
ESP-IDF wait for the rest of the body a second time during cleanup.
Other sessions remain valid. Neither side resubmits a command.

Repeat with the [six-session test](../tests/migration/viewers.mjs) and
the [ordinary merged image](benchmarks.md#equipment-and-contention).

~~~powershell
node tests/migration/viewers.mjs $env:ESP_EMU_DIR $normalImage --stall
~~~

NET-08 compared ordinary merged images `d3b82a7c3091a8ab` and
`61201473f053dbbd` (SHA-256 prefixes) on ESP-EMU 1.5.0. The rows below
are one run per image, in guest milliseconds. The header case starts
80 ms after sending the incomplete header. The body case starts with
two warm TLS sockets and a complete JSON command on each, both missing
the last two declared bytes. A third request reads the dial after 100 ms.

| Observation | Before | After |
| --- | ---: | ---: |
| First local change during header wait | 34 | 33 |
| Other viewer response during header wait | 4,929 | 1,930 |
| First incomplete body rejected | 5,010 | 2,010 |
| Dial request finished after both bodies started | 10,020 | 2,025 |
| Second incomplete body rejected | 15,021 | 4,021 |
| Complete POST with two 1,200 ms gaps | 2,415 | 2,430 |

Both swipes moved Settings 153 units and consumed all 11 reports.
Neither partial command changed the page. The new run returned 400 for
both, closed both by 4,031 ms and accepted the complete command on the
same login. The [body test](../tests/migration/uploads.mjs) now checks
closure as well as replies. The earlier image exceeds its time budget.

The [slow viewer check](../tests/migration/delays.mjs) holds one
connection while a second requests a full dial. Run with `--delays --stall`
on the same command above. NET-11 compared recovery images
`5a006de88f9d1dbd` and `8f3ebbb7fac8ec15` with disposable flash. Six
logins first read concurrently. The test then reopens one warm reader,
adds one held connection and releases it after five 1,300 ms gaps unless
the puck closes it first. Headers and bodies get one more space per gap.
The body already contains valid JSON but lacks its promised tail.

| Held phase | Other dial before (ms) | Other dial after (ms) | Held socket closed after change (ms) |
| --- | ---: | ---: | ---: |
| Idle after TLS | 10 | 10 | 6,639 |
| Waiting for TLS handshake | 6,545 | 3,906 | 4,016 |
| Application paused while receiving one dial | 10 | 11 | 6,645 |
| Header in progress | 6,549 | 3,909 | 4,014 |
| Body in progress | 6,635 | 3,919 | 4,019 |

These are single observations in guest time. The reader starts 100 ms
into the hold. Its interval ends after decoding a usable dial on its
existing socket. The held socket interval includes cleanup. Only the
healthy connection remained after each case. The local Settings swipe
moved the center row in 81 to 86 ms and consumed all 11 reports including
release at 400 ms. Each case then accepted fresh input. Two abandoned
bodies returned 400 and closed within 4,031 ms. The valid POST with two
1,200 ms gaps succeeded in 2,410 ms.

A repeat with handler timing enabled on recovery image
`a76546bbba3d5a9e` recorded 4,002 ms inside the partial body handler.
No other held phase reached one second inside a handler. The handshake
and header waits occur before dispatch. The trial logs durations only.

The [SDK adapter](../rust/bridge/web.c) keeps the same TLS task, stack
and six-connection limit. The P4 link map adds 384 static bytes for
24 possible lwIP descriptors. Each slot borrows the SDK TLS pointer
until close. The receive callback uses the smaller of the idle wait
and remaining time, checking elapsed time again after the TLS read.
Four seconds leaves about two seconds for a queued dial and accommodates
the measured slow POST. A 64 KiB firmware block has 23 seconds to
preserve slow transfers within the phone's 25-second wait. The
[dashboard test](../modules/local_admin/tests/check_dashboard.mjs)
expires both browser timers without sleeping and checks that a lost
reply cannot cause another POST.

For a short [signed transfer check](../tests/standalone/check_firmware.mjs)
use the live update trial image and its matching signed files.

~~~powershell
node tests/standalone/check_firmware.mjs $env:ESP_EMU_DIR hardware/build-live-update/board-merged.bin --first-block
~~~

The authorized block missing its last eight bytes returned 400 and
left the offset at zero. Sending all 65,536 bytes with four 1,200 ms
gaps succeeded in 5,102 guest ms. A duplicate offset was refused and
the writer stayed at 65,536. The short check cancels staging there.

The paused application still had room in the transport buffers for
one dial. This case does not measure a full TCP send window. Multiple
delays in sequence, a long authorized upload or a blocked send can
still outlast another phone's wait. Check state before issuing another
command. NET-05 and FW-04 cover real radio behavior and upload speed.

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

**Read receiver inputs** in the room guide and **Check scene inputs**
on the dashboard each start a fresh
connection for the model and input list. The receiver may have closed the
idle polling connection while you set up another device. The
[room guide test](../tests/standalone/check_guide.mjs) closes that connection
before requesting the list. This check sends no control commands.

Some servers close even the identification response. Perform one model
check immediately before the operation in that case. Requiring a persistent
connection would lock those receivers out or produce a loop of identity
requests. Two separate HTTP requests cannot prove that a responder did
not change between them. Reserve the receiver's IP in DHCP and check the
actual receiver after equipment changes.

The installed AVR-X3900H returned one direct `Device_Info/MacAddress`
element in standby. Two fresh reads agreed. This tests repeatability on
one interface only. A different interface on the same unit could have a
different address. The field is optional and unauthenticated. The puck
still checks the model and requires manual verification.

For NET-05, run the [read-only tool](../modules/denon/README.md#windows-tools)
on the approved host. Keep that process open across a planned restart.
Recheck the original address, then enter the new address after a DHCP change.
Compare a second unit of the same model separately if available. Each line
starts a fresh connection. A missing, ambiguous or invalid field, unexpected
model or failed read leaves the reference unchanged. Keep only the comparison
outcomes and interface type. Do not share the terminal session or raw replies.
The [loopback trial](../modules/denon/tests/http_test.py) covers replacement,
unavailable data and recovery with only Deviceinfo reads.

### A silent connection and a delayed TV key

The [LG client](../rust/clients/players/src/webos.rs) maintains separate
control and input [WebSocket health](../rust/clients/players/src/lib.rs).
It probes at five-second intervals and expires evidence at 15 seconds.
A matching pong or validated inbound message supplies evidence. Writing to
a socket or polling an empty queue cannot renew it. On reconnection it
uses the saved identity and obtains current foreground app and input
information. It must hear back on the input connection to enable keys.

WebSocket pongs can arrive inside a fragmented message. A pong in that
interval cannot renew the socket deadline or clear a pending source
change. The worker keeps polling without updating the timestamp on the
previous observation. A stalled message therefore expires even when the peer still
answers pings. In the [firmware test](../tests/standalone/check_room.mjs),
an Up pressed between halves of a foreground report stayed unsent on
both inputs. A fresh press on the new input arrived once.

There are two retry paths. If the TV is on and its control connection is
healthy but the input socket is missing, the client can ask for the input
socket again after five seconds. A socket error during polling tears down
both connections. The [equipment worker](../rust/app/equipment/src/drivers/players.rs)
then schedules another poll after three seconds. It must reconnect, register
and request the input socket again. Time between new sockets also includes
the time a test spends using a working connection. See the
[separate measurements](combined-load.md#lg-reconnects).

For a button it sends both challenges together and allows up to 450 ms
in the equipment worker for the matching replies. Losing either answer
blocks that press. Cancellation and the job deadline still apply. This
reduces the time a key could be sent to an already stalled TV. There is
always a race if the network fails after the last check or the TV buffers
a delivered key. A later reconnection cannot recall it.

### Shield playback during a TV change

The selected player's Play/Pause goes through a fresh receiver check.
While it waits, the [TV and Shield workers](../rust/app/equipment/src/drivers/players.rs)
can receive new reports independently. A message that is still arriving
may describe a different input or app. The [equipment queue](../rust/app/equipment/src/queue.rs)
retires the previous route as soon as the worker reports the incomplete
message. It keeps the last complete display reading with its original
timestamp. A pending press cannot use it, and a new tap during the gap
cannot borrow the next report. Wait for the new reading and tap again.
This also applies when the completed message shows the same app.

Run the [three-device check](../tests/standalone/check_shield_route.mjs)
on a live emulator build with disposable flash and local test peers.

```powershell
python -m desktop.firmware.tests.standalone $env:ESP_EMU_DIR hardware/build-live/board-merged.bin --case shield_route
```

The test holds the Denon reply and splits the LG foreground report
across two WebSocket frames. Check for a blocked result on the dial
and zero Shield keys. The test also drops the Shield connection during
a receiver check. Only a new tap after reconnect may send Play/Pause.
A change the puck has not observed yet cannot stop a key already sent.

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
also respects a 429, certificate failure or access refusal on commands
and on both IR setup requests using the saved account. An HTTP 401 or
403 while listing emitters or keys stops polling and control until you
restore access and tap **Refresh** or replace the account. A 429 or
certificate failure starts the same eight-second delay as a switch read.
An individual emitter's error inside a successful response, or a missing
`puck_ir` service, leaves switch polling available.

When the account is paused, the puck skips even the immediate switch check.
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
  compares a lost reply, a 429 and a 403. It also refuses only the emitter
  list (401) or key list (403 and 429) while the server still accepts
  switch requests. Check for silence during the pause, fresh readings
  after recovery and no deferred lamp command. The
  [scene check](../tests/standalone/check_scenes.mjs) includes a failed
  outlet guard before dispatch.

For repeated failures and heap measurements in a single boot, see the
[endurance checks](endurance.md).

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
revocation. Before time arrives, check that `clock` is `waiting` and
`checked` is empty. After the simulated time reply, expect `set` and a
dated Home Assistant reading. The date check only suppresses timestamps
earlier than the device certificate's 2026 start. It cannot establish the
accuracy of a time source. The [time service](../rust/app/policy/src/network/clock.rs)
retries a failed start at station checks with the usual backoff up to
30 seconds. After a successful start the SDK owns synchronization.
Count authenticated requests at each server. A failed
certificate check must send no HTTP request.

The [lease test](../tests/standalone/trial/leases.mjs) runs Denon, LG,
Shield, HA, HEOS and Cast together. It changes signal strength, drops
the lease twice with an incomplete HTTPS request and a held switch read,
changes the address directly and narrows the mask. It then changes Wi-Fi
names through the phone form and local Save button in both directions.
The [setup test](../tests/standalone/check_provision.mjs) also changes
just the reported SSID before and after a save. Neither unapproved
observation should cause a Webmin startup attempt.
Check startup and rejoin listener failures, independent local touch
and receiver reads, one successful start per lease, invalid old cookies,
fresh readings and no unintended writes. HEOS and Cast require new starts
after lease loss. Finish with one fresh Shield key.

The guest runs the real room and client code. The virtual cable stays up
while the test changes station observations. These checks cannot exercise
the external radio, a DHCP exchange with an access point or TV standby.
The [release checks](../hardware/release/tests/test_board_inputs.py)
reject test adapters and the test CA before signing a board image.

### Webmin login after a network change

Run the [access case](../tests/standalone/trial/webmin-access.mjs) with
the recovery image built above.

~~~powershell
$image = "hardware/build-recovery/board-merged.bin"
python -B -m desktop.firmware.tests.standalone $env:ESP_EMU_DIR $image --recovery hardware/build-recovery/fixtures --case webmin-access
~~~

The test opens setup and reveals the password by local touch. Changing
only signal strength preserves both. A new IP address hides the password
even when HTTPS restarts between screen updates. The test then opens
setup and reveals the password again, drops Wi-Fi and returns at the same
address. Both changes reject the previous session on a new socket. A
fresh login shows setup locked and the certificate fingerprint unchanged.
Private pixels are compared in memory and never written to the report.

One ESP-EMU run took 14 seconds on the host. Times below are guest
milliseconds. Connection time starts at the HTTPS request and includes
TCP and TLS through the client's secure connection event. Login time
covers the remainder of that request. The first dial read uses the same
socket. Each sign-in starts with a new connection and TLS session.

| Sign-in | Connect | Finish login | Read dial |
| --- | ---: | ---: | ---: |
| First boot | 904.1 | 15.0 | 15.1 |
| Changed address | 883.3 | 15.1 | 15.4 |
| Same address after Wi-Fi loss | 848.3 | 15.1 | 15.4 |

After rejoining, a Home command took 15.1 ms to receive a reply over
the open connection. A separate dial read confirmed the page change.
Repeat on the physical radio and compare the browser certificate with
the four rows under [Identity and access](live-room.md#identity-and-access).

### Receiver poll memory and latency

Run the [receiver case](../tests/standalone/trial/receiver-heap.mjs)
with the recovery image built above. It needs only the local simulated
receiver. It sends no receiver commands.

~~~powershell
$image = "hardware/build-recovery/board-merged.bin"
python -B -m desktop.firmware.tests.standalone $env:ESP_EMU_DIR $image --recovery hardware/build-recovery/fixtures --case receiver-heap
~~~

The [trial driver](../rust/app/product/src/board/recovery.rs) arms one
scheduled Denon poll at a time. It reads the guest clock around the live
driver and starts a fresh ESP-IDF heap monitor for each poll. The log
reports free bytes and largest blocks in both pools before and after,
the minimum free bytes during the poll, and the drop from the initial
free space to that minimum. Other tasks share these heaps. The timeout
row includes a local page change and a Webmin read to verify it.

One ESP-EMU run took 24 seconds on the host. Times below use the guest
clock. Memory columns are bytes. The largest free internal block was
155,648 bytes before and after every poll.

| Poll | Guest ms | Internal free before | Internal minimum | Internal free after | Peak drop in free PSRAM |
| --- | ---: | ---: | ---: | ---: | ---: |
| Ordinary diagnostics | 38.0 | 207,327 | 207,327 | 207,327 | 6,892 |
| 32 KiB diagnostics | 226.0 | 207,327 | 207,327 | 207,327 | 86,752 |
| 32 KiB repeat | 225.6 | 207,327 | 207,327 | 207,327 | 86,784 |
| Silent main zone | 4,024.9 | 207,327 | 207,151 | 207,439 | 28,204 |
| Reconnect | 58.5 | 207,551 | 207,439 | 207,439 | 9,512 |

The large replies use the same [240 extra XML parameters](../rust/app/product/src/receiver/fixture.rs)
as BOARD-03c. The [earlier display test](../tests/denon_display/README.md#memory-and-hardware)
recorded a 328,736-byte minimum over 34 steps and a 425,984-byte largest
block at the end. That smaller application measured from boot. The live
room starts these polls with less internal memory, and the extra demand
during parsing shows up in PSRAM. Repeat on Wi-Fi with the physical
panel buffers before budgeting for another reader.

When the reused socket went silent, the driver verified the model and
tried the zone read once more. The center scanline changed 156 ms after
touch injection. Webmin confirmed the switch from Home to Scenes before
the poll finished. On the next scheduled poll the puck verified the
model again and displayed the new -48 dB reading. The fixture recorded
zero writes. These timings include emulator scheduling and simulated
network traffic. They do not predict physical touch latency.

## On the board

Record each case under [NET-05](backlog.md#network-recovery). Use the
physical dial and phone with the PC and companion services off. The
[release rehearsal](../hardware/release/README.md) defaults to unprotected
NVS. That build cannot save or unlock real credentials. Complete BOARD-03f
with protected storage before testing a live station. Capture
elapsed times, state changes and command counts without account names,
tokens or device identifiers. A clean recovery leaves no pending controls.

Use the [phone procedure](#collect-a-report-from-a-phone) for before and
after snapshots. Observe radio rejoin, dial responsiveness, physical
equipment changes and any duplicate actions directly. Neither the counters
nor the emulator can establish those outcomes.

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
