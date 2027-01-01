# Endurance checks

Start with the failure you want to catch. The [development checks](backlog.md#development-checks)
list the shortest test for each question. The Rust sequence and P4
trial use seed `0x504c4159`. Neither requires the household network,
a saved profile or a host controller. See the [comparison results](#eight-hour-comparison)
for the outcomes of the two extended runs.

- **Elapsed time.** Supply timestamps to the real policy. The [policy time tests](#policy-time)
  cover a full day in under a second on a warm host.
- **Event order.** Hold a reply or cut a known request at the exact
  boundary. From the project root run `node tests/standalone/check_interrupt.mjs`
  to reproduce the [fixture reset](#interrupted-fixture-run) on both
  simulated servers in one short check.
- **Repeated work.** Count completed leases or other operations and
  compare the same settled state. Use recorded samples to check the
  detector. Use a guest when the question is about actual P4 allocations.
  The [original leak](#observations) was visible in six leases.

Use a longer run only for a named risk that depends on real elapsed time.
Set a failure condition and a stopping point before starting. Preserve
a short reproduction for any defect found.

## Policy time

Run from `rust` with dependencies cached. Use `-- --nocapture` for attempt
counts and ordered transitions. Remove the `policy_time` filter to include
the existing fixed-step and seeded checks in these targets.

~~~powershell
cargo test --offline --locked -p puck-policy -p puck-webmin -p puck-dial -p puck-equipment -p puck-room -p home-observer --lib --test requests --test equipment --test sequence --test face --test observer policy_time -- --nocapture
~~~

The [radio trace](../rust/app/policy/src/network/tests.rs) advances to
the next callback, outage boundary or check requested by the station.
It rejects a deadline that fails to advance. The original 100 ms loop
and the event-driven loop must produce identical join times and online
transitions for short outages. The longer traces use only events. They
cover 10 minutes, one hour and one day both at startup and after a lease.

| One-day outage | Join attempts from boot | Attempts including initial connection | Recovery after outage, boot / connected |
| --- | ---: | ---: | --- |
| Disconnect callback | 2840 | 2840 | 14.5 s / 14 s |
| Immediate failure | 2887 | 2887 | 5 s / 5 s |
| Missing callback | 1925 | 1926 | 5 s / 35 s |

Each boot outage ended with one online transition. Each connected case
went online, offline and online once each in that order. A separate pause
skips the join watchdog with a valid lease waiting when the owner resumes.
A changed address at the next sample needs no extra join.

The remaining tests pass explicit times to each owner. They probe one
millisecond before, at and after deadlines without advancing a global clock.

- [Webmin](../rust/app/webmin/tests/requests.rs) checks ten failed starts,
  one successful start after a long pause, idle cookie expiry and a
  replacement listener rejecting a still-valid cookie from the old address.
- [Equipment and approval](../rust/app/equipment/tests/equipment/soak.rs)
  checks both orders of cancellation and completion at the operation and
  setup limits. After a day, an expired command produces zero writes and
  the next fresh command produces one.
- [Scene feedback](../rust/app/room/tests/sequence/feedback.rs) checks
  retry timing with fresh evidence and suppresses stale work after a day.
  [Display power](../rust/app/dial/tests/face.rs) checks dark and sleep
  thresholds, wake and the next deliberate press.
- [Observer freshness](../rust/libs/home-observer/tests/observer.rs)
  crosses the wrapping millisecond counter for elapsed age. Absolute
  polling deadlines use saturating arithmetic.

The nine focused tests took 0.46 host seconds with a warm build. The
[six-lease guest check](#six-lease-check) took 26.73 host seconds and
18.48 guest seconds on recovery image `969a2361a88c4f3d`. It exercised
HTTPS, listener replacement, a confirmed turn and a touch repaint with
normal TCP timers. Only the host policies saw a simulated day. Physical
radio, panel and power behavior still require the board.

## Rust sequence

From `rust`, run the three tests together.

~~~powershell
cargo test --locked --release -p puck-controller -p puck-equipment -p puck-storage --test contacts --test equipment --test activation soak
~~~

- [Equipment and access](../rust/app/equipment/tests/equipment/soak.rs)
  runs 8,192 operations through one queue. It interleaves stale source
  and browser permissions, expiry, truncated receiver XML, cancellations,
  failed delivery and late receipts after a link change. A second worker
  must keep making progress. The test checks send counts, pending slots,
  the original authorization and the first fresh operation after recovery.
- [Contacts](../rust/app/controller/tests/contacts.rs) replays 4,096
  handset contacts with lost edges, a changed TV, movement and overflow.
  Each accepted press delivers once. Each cancelled press delivers nothing.
- [Settings](../rust/app/storage/tests/activation.rs) reboots from the same
  simulated storage after each of 60 saves. Interruptions before backup,
  during staging and before activation must leave the previous document.
  Loss of readback after a durable activation must recover the new one.

A failing step is reproducible by rerunning the same test. For a debugger,
break on its step number. No wall-clock scheduling or random service is
needed. These tests model I/O boundaries and do not exercise real sockets,
the HTTP server, PSRAM or physical flash.

## Six-lease check

Run `node tests/standalone/trial/check_capacity.mjs` to replay the recorded
faulty and healthy series for both the short check and the 34-cycle
detector. To sample actual guest allocations, use the existing
[recovery build](network-recovery.md#all-six-clients-during-two-lease-interruptions).

~~~powershell
$image = "hardware/build-recovery/board-merged.bin"
python -B -m desktop.firmware.tests.standalone $env:ESP_EMU_DIR $image --recovery hardware/build-recovery/fixtures --case lease-heap
~~~

The [case](../tests/standalone/trial/lease-heap.mjs) boots once. It
alternates station addresses after listener shutdown. The first lease is
idle, the second signs in and the last four each sign in and read the
dashboard and dial once. Each visitor drains its responses and closes
its sockets. After 1.3 guest seconds the test samples both heaps through
the trial link. Pairing and control traffic start only after measurement.

The [short rule](../tests/standalone/trial/retention.mjs) allows the first
read to fill caches. It fails if all three repeats increase internal
block count while reducing free internal bytes. A one-time step, a low
watermark or a PSRAM fluctuation alone cannot trigger it. Use the longer
window check for gradual drift or fragmentation.

| Merged image | Idle blocks | Login blocks | Blocks after each pair of reads | Host seconds |
| --- | ---: | ---: | --- | ---: |
| Original `f89938dfcb51ccb9` | 360 | 363 | 365, 367, 369, 371 | 17.73 (failed) |
| Fixed `394357f214b35d03` | 360 | 363 | 363, 363, 363, 363 | 20.92 (passed) |
| Later recovery `969a2361a88c4f3d` | 360 | 363 | 363, 363, 363, 363 | 21.69 (passed) |

From the first to last read pair the original lost 532 internal bytes.
The fix held at 208,675 free. Largest blocks stayed at 159,744 internal
and 31,457,280 external on all three images. Free PSRAM on the original fix
ranged from 31,617,292 to 31,617,324 bytes.

The fixed run used 13 measured HTTP requests and then verified a fresh
login, a single confirmed receiver turn and a touch repaint. Compared
with the [886-second repeat](#observations), that saved about 865 host
seconds (98%), 28 interruptions and 63 sign-ins. It isolates this leak
and leaves service failures and scene changes to the broader trial.

## Ordered interruptions

From the project root run `node tests/standalone/check_interrupt.mjs`.
The [loopback cases](../tests/standalone/check_interrupt.mjs) use request
events to decide when to cut. Timeouts only bound a stalled test.

| Event order | Expected result |
| --- | --- |
| Withhold the last byte of a valid XML or JSON prefix, then disconnect | One incomplete body, zero writes. A separate complete control succeeds. |
| Arm on an existing receiver connection, accept POST headers, stop before the body | Zero zone reads and zero writes. Releasing the body before stopping gives one read and zero writes. |
| Accept a switch command, apply it, drop the reply | One write. The caller sees a reset. One GET confirms on. The acknowledged control also writes once. |
| Press Shield Select, change receiver input, release | Zero eligible keys. Releasing before the change gives one eligible key. Neither order leaves a queued release. |

From `rust` run the controller and queue checks with simulated peers.

~~~powershell
cargo test --locked -p puck-controller -p puck-equipment --test contacts --test controls --test equipment
~~~

The [switch controller](../rust/app/controller/tests/controls/buttons.rs)
takes an uncertain result through a read check to confirmation. The
[worker test](../rust/app/equipment/tests/equipment.rs) replaces the
subscription while dispatch is held. The retired job produces zero
writes and no receipt. Only the new job writes once. The
[contact tests](../rust/app/controller/tests/contacts.rs) count actions at
the handset boundary, without transmitting a physical key.

**Reduction.** For seed `0x504c4159`, step 1 of the 4,096-contact run
needs only a queued Down, TV replacement and Up. Removing the preceding
successful tap preserves the failure. In a disposable copy without the
handset loss notification, the seeded run, this three-event reduction
and the held Shield case all delivered a stale key. Restoring the guard
passed all three. Separately, removing the incomplete-reset guard in
a disposable fixture reproduced the unhandled `ECONNRESET` in one
interaction. This tests the failure class seen after 547 and 1,027 cycles.
The original logs could not identify which peer failed.

**P4 replay.** Only the receiver cut needs guest traffic. From the project
root use the [recovery image](network-recovery.md#all-six-clients-during-two-lease-interruptions).

~~~powershell
python -B -m desktop.firmware.tests.standalone $env:ESP_EMU_DIR hardware/build-recovery/board-merged.bin --endurance cut
~~~

Cycle two verifies the receiver again, cancels the display edit and
arms a [loopback relay](../tests/standalone/receiver_cut.mjs). It tracks
Content-Length across reused connections. The peer must see the selected
AppCommand headers before the outage. The relay withholds the entire body.
On image `969a2361a88c4f3d` the run took 79.62 host seconds and about
61 guest seconds. The receiver discarded one request, HA discarded zero,
and all three scenes confirmed with one input write each. There were
no switch writes or TV keys. The test used seven logins, two pairing
passes, two saves, one cancellation, three lease losses and six touches.

## Run records

Each `--endurance` invocation prints a new directory under the ignored
`build/endurance/` tree. Save its identifier. After each cycle the progress
line shows elapsed host seconds and the stopping condition. From the
project root, substitute that directory and the recovery image used.

~~~powershell
$run = "build/endurance/<run-id>"
$image = "hardware/build-recovery/board-merged.bin"
$report = "tests/standalone/trial/report.mjs"
node $report $run
node $report $run --csv > "$run/cycles.csv"
node $report $run --verify-image $image
~~~

The [reader](../tests/standalone/trial/report.mjs) returns zero only for
a verified pass. CSV still exports the valid prefix on a nonzero result.
It includes cycle, elapsed host seconds, guest microseconds, abort counts,
cumulative operations and both heaps. Compare separate exports by cycle.
The reader checks counts against the preset and independently recomputes
first and last complete six-cycle medians after four warmup cycles.

- `summary.json` is replaced at phase boundaries. It includes the case,
  preset, fixed seed, stopping condition, boot identifier, image SHA-256
  and a digest of the trial code, peers and scene input. `round` is the
  current cycle. `lastCompleted` advances only after a checked sample.
- `samples.jsonl` holds at most 16,384 completed rows per boot. The
  reader stops before the first broken line, missed cycle, changed
  identity or backward clock. Use `verifiedCycles` for the usable count.
  Never append records across boots. No serial text, paths, network
  addresses, keys or error messages are copied into these files.
- Until shutdown succeeds, a missing terminal record is treated as
  interrupted, including a hard kill that leaves no witness. Peer loss
  is interrupted. Assertions and stalls fail. A caught signal or a
  supervisor cancellation, timeout or external termination is stopped.
  The Python runner can leave `exit.txt` when the child cannot report.
  The reader reconciles all files. A full row count alone cannot pass.

For replay, check the image and fixture digests with `--verify-image`.
Use the printed preset with the [single-boot command](#single-boot-p4-trial).
A fresh run has a different ID. This reproduces the test inputs and event
order. Clock readings can vary. For a receiver interruption use the
[cycle-two cut](#ordered-interruptions) even if the first observation
came from a longer trial. Keep that comparison separate from the original.

Run `node tests/standalone/trial/check_record.mjs` or CTest
`endurance_record` to check recorded outcomes and damaged copies offline.
The archived 34-cycle example yields 69 logins, 11 cancellations and
first and last PSRAM free medians of 31,487,328 and 31,483,474 bytes.

## Single-boot P4 trial

Build and merge the [separate recovery image](network-recovery.md#all-six-clients-during-two-lease-interruptions).
From the project root, use the three-cycle smoke check for actual
listeners, sockets and display callbacks. Keep the image fixed.
The image is restricted to the emulator. Never distribute its trust root.

~~~powershell
$image = "hardware/build-recovery/board-merged.bin"
python -B -m desktop.firmware.tests.standalone $env:ESP_EMU_DIR $image --endurance smoke
~~~

For a question about sustained drift, replace `smoke` with `repeat`.
The `overnight` preset is retained to reproduce the original comparison.
It is outside routine development and release checks.

| Preset | Stop condition | Purpose |
| --- | --- | --- |
| cut | 3 cycles | Interrupt one real receiver poll after the peer accepts its headers. |
| smoke | 3 cycles | Lose each service once and verify recovery. |
| repeat | 34 cycles | Measure warmup, a baseline and four more windows. |
| overnight | 8 host hours plus the last complete cycle | Exercise the same firmware and flash continuously. |

The [runner](../tests/standalone/trial/endurance.mjs) creates a fresh flash
and temporary credentials for each run. The only sockets on the host are
loopback fixtures. It pairs the receiver, TV and two HA switches. It verifies
the receiver again every fourth cycle, or on cycle two for `cut`. It rotates through server outages,
two browser sessions, denied stale input, a locally accepted or cancelled
display edit, an abandoned HTTPS request, station loss and rejoin at another
address. The old session must fail. A new authenticated reader must see
current equipment and a physical touch report must repaint the panel and
confirm one new input change. Only the two alternating Disc and Shield
receiver input writes are expected, one per cycle. The outlets stay on.
Codec-specific audio steps are left to the separate receiver tests.

Use the [run records](#run-records) to compare boots. Each `Sample` gives the current
step, both elapsed times, free bytes, largest free block, low watermark and
allocated block count for internal RAM and PSRAM. The UART heap query is
compiled only for `PUCK_NETWORK_TRIAL`. It adds no Webmin route. The runner
trims fixture histories and serial text after checking them. A failed cycle
prints its phase and seed. First isolate the operation and repeat its
event order. Recreate a full boot history only if the failure depends on
earlier cycles. A stuck cycle fails after four host minutes. The outer
test also bounds boot and shutdown.

`receiverAborts` and `assistantAborts` count incomplete request bodies
on the simulated Denon and Home Assistant servers since startup. A peer
can stop after headers arrive while the P4 is still sending a POST. The
[body reader](../tests/standalone/body.mjs) discards the prefix only on
a reset of a destroyed, incomplete request. The [loopback check](../tests/standalone/check_interrupt.mjs)
forces that cut on both servers and verifies the next complete operation.
Run `node tests/standalone/check_interrupt.mjs` or use `endurance_interrupt`
in a desktop CTest build with Node.js 22 or newer. Other stream errors and
assertion failures still stop the run. Unexpected callback failures include
the current cycle and phase in the diagnostic output.

The [capacity check](../tests/standalone/trial/capacity.mjs) ignores the
first four cycles. It compares medians of non-overlapping six-cycle windows.
A single low reading does not fail the run. Two consecutive windows below
baseline by more than both thresholds fail it.

| Measurement | Absolute loss | Relative loss |
| --- | ---: | ---: |
| Internal free | 8 KiB | 4% |
| Internal largest block | 16 KiB | 18% |
| PSRAM free | 96 KiB | 0.5% |
| PSRAM largest block | 512 KiB | 4% |

Four consecutive decreases of at least 256 bytes per window internally
or 2 KiB in PSRAM also fail. This catches gradual losses under the absolute
threshold. The lifetime low watermark is diagnostic only. Run
`node tests/standalone/trial/check_capacity.mjs` to exercise these decisions
without the emulator.

## Observations

In the original image, six successive leases with a dashboard and dial
read each left two extra internal allocations per lease. The same sequence
with the per-request wait in [Webmin](../rust/app/webmin/src/inbox.rs)
kept 364 internal allocations and 208,563 free bytes across all six.
The test also checked idle leases and login alone. The controller releases
an unanswered request before the HTTP task joins on shutdown.

The three-cycle smoke run passed. The original 34-cycle run lost
5,820 bytes of internal free memory from the first sample to the last
(207,407 to 201,587). Its allocation count grew from 376 to 442. The
revised 34-cycle run on one boot took 886 host seconds and 744 guest
seconds. It passed with seed 1347174745, 69 sign-ins, 9 pairing passes,
23 saves, 11 cancellations, 34 abandoned requests, 34 interruptions,
68 touches and 34 scene changes. Every sample had 372 internal blocks
allocated. Only the page selector can refresh and retry after an explicit
version conflict. Commands are never retried by the runner.

| Revised repeat run | First steady window | Last window |
| --- | ---: | ---: |
| Internal free | 207,759 | 207,759 |
| Internal largest block | 159,744 | 159,744 |
| PSRAM free | 31,487,328 | 31,483,474 |
| PSRAM largest block | 30,932,992 | 30,932,992 |

The first run used a simpler threshold that missed this gradual loss.
Replaying its actual samples against the current capacity check failed on
cycle 34, after four consecutive drops in the internal free window
median. Replaying the per-request fix passed. Their merged image SHA-256
prefixes were `f89938dfcb51ccb9` and `394357f214b35d03` respectively.

After the [request timeout change](network-recovery.md#a-phone-stops-halfway-through-a-request)
a second 34-cycle repeat used image `7455d5f08c13b706` (merged image
SHA-256 prefix). It passed the same operation counts in 1,262 host
seconds and 638 guest seconds. Every sample still had 372 internal
allocations. The first and last six-sample windows both had a median
207,755 bytes free internally, and 159,744 in the largest block. The
PSRAM medians were 31,486,990 and 31,482,404 bytes, with a largest block
of 30,932,992 throughout. Host load and guest timing differed between
runs. Compare steady samples within each boot.

### Interrupted fixture run

The first extended run on `974065f1801ea945` completed 547 cycles
in 17,561 host seconds and 11,927 guest seconds. The last sample still
showed 372 internal allocations and 207,759 bytes free. Node then
stopped on an unhandled `ECONNRESET` in its HTTP server. Keep those
samples separate from a completed trial. The original log did not
identify the peer, so the scheduled receiver outage in cycle 548
is a clue only.

Sending one byte less than the declared length and stopping either
simulated HTTP server reproduced the same error without a P4. The
loopback test now covers both. In a three-cycle replay, a local relay
delivered the P4 receiver POST headers and withheld the body during
the outage. The simulated receiver counted one incomplete body, then
the P4 recovered. Each fresh touch selected its requested input once.
The original eight-hour test restarted at cycle one on fresh flash.

### Current image and accelerated replay

The current recovery image `aeadc96dea7b2042` used the bounded HTTP
read from NET-08. Its process had already loaded the earlier simulated
servers when the reset fix landed. It completed 1,027 cycles in 27,447
host seconds (7 h 37 min 27 s) and 19,290 guest seconds. Then Node's
HTTP server stopped with the same `abortIncoming` and `ECONNRESET`
stack as the [earlier attempt](#interrupted-fixture-run). Cycles 548 and
1,028 both scheduled re-pairing, cancelling an edit and taking the
receiver offline. Neither log identified which peer failed. The shared
stack is evidence about the test server. It does not establish a firmware
crash or the precise point where the request was cut.

All 1,027 samples showed 372 allocated internal blocks. The first and
last complete six-sample windows after warmup had 207,747 internal
bytes free and a largest free block of 159,744. PSRAM free went from
31,486,346 to 31,482,196, with a largest block of 30,932,992 in both
windows. The last three samples fall outside the 170 complete windows.
The recorded cycles passed the memory checks. The process exited
with code 1 before final checks. This is an interrupted trial.

**Focused replay.** On the same current image with fresh virtual
flash and the corrected peers, a three-cycle replay took 70 host seconds
and 60 guest seconds. The test moved the receiver pairing check to
cycle two to coincide with the cancelled edit and outage. A temporary
relay forwarded the real `POST /goform/AppCommand.xml` headers and
withheld the body. The test waited for the peer to see the incomplete
request before allowing the scheduled disconnect. The receiver counted
one incomplete body and Home Assistant counted zero. The run passed
with seven sign-ins, two pairing checks, two saves, one cancellation,
three lost leases, six touches and three confirmed scene changes.
This verifies recovery from the forced cut. It does not extend the
other run or prove its cause.

The [loopback regression](../tests/standalone/check_interrupt.mjs) is
the first check for this defect. The ordinary `smoke` preset leaves request timing alone. Use
[ordered interruptions](#ordered-interruptions) for a forced cut.

### Eight-hour comparison

On 2026-12-30, the earlier image completed the preset. The current image
stopped in the simulated HTTP server. These were separate boots with
separate flash and peers. They shared a host for part of the run. Image
IDs are SHA-256 prefixes of the merged binaries. Times are in seconds.

| Image | Simulated servers | Cycles | Host | Guest | Outcome |
| --- | --- | ---: | ---: | ---: | --- |
| Earlier `974065f1801ea945` | Fixed | 1,067 | 28,809 | 23,174 | Passed final checks |
| Current `aeadc96dea7b2042` | Original | 1,027 | 27,447 | 19,290 | Interrupted before final checks |
| Current `aeadc96dea7b2042` | Fixed, forced receiver cut | 3 | 70 | 60 | Passed focused replay |

The earlier image contained the per-request cleanup fix and predated
NET-08. Its fresh run finished with 2,135 sign-ins, 267 pairing checks,
711 saves, 356 cancellations and 2,134 touches. Each of the 1,067 cycles
abandoned one Webmin request, interrupted the lease, restored access
and confirmed one scene change. Neither simulated server counted a
partial incoming body. The [focused replay](#current-image-and-accelerated-replay)
deliberately exercised that condition on the current image.

All 1,067 samples on the earlier image showed 372 internal allocations.
Across the 177 complete windows, the median internal free memory stayed
at 207,759 bytes and the largest block at 159,744. The first and last
PSRAM free medians were 31,487,874 and 31,483,250 bytes. The largest free
PSRAM block stayed at 30,932,992. After excluding warmup, the hourly medians
of free PSRAM ranged from 31,483,320 to 31,483,492 bytes over the eight
full hours.

**What to repeat.** The six-lease check exposed the retained allocations.
The [loopback test](../tests/standalone/check_interrupt.mjs) and 70-second
replay exercised the HTTP reset directly. For a recurrence use the [shortest applicable check](backlog.md#development-checks).
The long runs add evidence about memory over more cycles.
No additional long run is scheduled. Keep the incomplete result visible
under [SOAK-03](backlog.md#endurance-checks).

These are simulator observations. Use NET-05 and PERF-15 on the physical
puck for actual Wi-Fi recovery, memory pressure during display work and
power measurements. Do not use simulated seconds as a throughput claim.
