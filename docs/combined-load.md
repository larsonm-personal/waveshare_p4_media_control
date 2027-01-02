# Combined load after the Webmin changes

PERF-15, 2026-12-30. The Rust firmware consumed every touch report
during a four-second drag with up to two viewers. The first change on the
virtual display came sooner than on the retained C++ image. A direct LG
key reached its peer in about 20 ms on both. Restoring an LG input
connection took longer on the current firmware.

These are ESP-EMU 1.5.0 guest times. A changed DSI band shows what the
controller drew. The actual panel, browser paint, radio and installed
equipment still need the [physical tests](backlog.md#p4-performance).

## Paired runs

Use the [contention commands](benchmarks.md#equipment-and-contention).
For the comparison, use the same workload from `b48cb1a1` on both
ordinary images, including the old test fixtures. Run C++ then Rust,
reverse the order, then C++ then Rust. Each run gets fresh virtual flash,
local peers and two authenticated sessions using `/api/state`. Keep the
[earlier run](rust-results.md#final-combined-load) separate. Both firmware
and features have changed since the C++ reference. This comparison measures
the whole application and cannot isolate the language.

Hold a Home Assistant (HA) read while sending LG Up, scrolling Settings
and reading four times from the second session. Release HA, turn the
dial three detents, then break and restore the LG input connection
three times. Times below are medians in ms, with ranges in parentheses.
There are three observations per image for the first five rows and nine
for the last two.

| Event | C++ | Current Rust |
| --- | ---: | ---: |
| Ready | 3,324 (3,218-3,354) | 2,490 (2,439-2,624) |
| Up parsed by LG peer | 20.2 (20.1-20.3) | 20.5 (20.2-20.5) |
| Peer key and submitting request both complete | 235.5 (30.5-235.5) | 50.5 (50.5-55.5) |
| First changed band after contact | 118.4 (105.0-126.0) | 37.5 (30.3-40.4) |
| Movement on center scanline | 118.4 (105.0-126.0) | 87.6 (80.3-90.4) |
| Drop to replacement LG input socket | 3,371 (367-3,692) | 3,833 (3,730-4,160) |
| Fresh Up on replacement | 20.3 (20.1-20.3) | 20.5 (20.1-25.5) |

All six runs consumed all 11 reports, including release. Settings moved
153 units, then back 60 with the three detents. Each run ended with
four LG keys, one Shield key, no Denon or HA writes and no replay.
The current test separately checks a lost receiver reply and one
deliberate IR selection after these measurements.

## LG reconnects

Socket replacement intervals include time spent sending and checking a
new key before the next failure. They do not identify the retry delay.
A follow-up with the current [instrumented peer](../tests/standalone/tv.mjs)
and ordinary firmware showed both connections reopening after each of
the three input drops.

| Drop | Until control opened (ms) | Control open to input request (ms) | Input request to open (ms) | Total (ms) |
| --- | ---: | ---: | ---: | ---: |
| 1 | 3,454 | 30 | 368 | 3,852 |
| 2 | 3,535 | 30 | 473 | 4,038 |
| 3 | 3,334 | 30 | 594 | 3,959 |

Values round independently. The first column of times includes the
three-second driver delay, detection and connection setup. The
[five-second input retry](network-recovery.md#a-silent-connection-and-a-delayed-tv-key)
applies when control stays healthy. Keep checking registration, identity,
fresh app and input information, and the two replies before sending a key.
Measure this on the installed LG before changing retry times.

## Continuous touch and readers

The [motion test](../tests/migration/motion.mjs) injects 240 positions
at 60 Hz and a release at four seconds. Count distinct changed frames
in the middle three seconds. Report the median over three boots.
The gap is the median of each run's p95. Overwrites are the range of
unread reports replaced per run out of 241, including the end intervals.

| Firmware and readers | Changed frames/s | Gap (ms) | Overwrites | Active reader changes/s |
| --- | ---: | ---: | ---: | ---: |
| C++, none | 25.7 | 66.7 | 129-130 | - |
| Rust, none | 60.0 | 16.8 | 0 | - |
| C++, one state | 24.3 | 66.7 | 137-140 | 12.0 |
| Rust, one state | 58.7 | 16.8 | 0 | 12.0 |
| C++, two state | 24.3 | 50.2 | 143-144 | 12.3 |
| Rust, two state | 59.3 | 16.8 | 0 | 11.7 |
| Rust, one dial | 60.0 | 16.9 | 0 | 12.0 |
| Rust, two dial | 59.3 | 16.8 | 0 | 12.0 |

Both state readers share a connection pool. With two readers on Rust,
the median p95 time to receive a full response was 20.3 ms for the
80 ms reader but 454 ms for the 240 ms reader. In a separate trial
with `--separate` on the dedicated dial endpoint, each login had its
own warm pool. The corresponding times were 15.4 and 20.5 ms. The two
readers saw 12 and 4 changes/s. Neither reconnected during any drag.
Both the endpoint and the pool changed. Do not attribute the full
difference to the payload. Even a timely HTTP response tells us nothing
about when the phone paints it.

### Motion during a stalled request

PERF-13. A partial request on a second socket interrupted updates on
a healthy viewer for about two guest seconds. The local Settings drag
continued throughout. The puck's [single HTTPS handler](network-recovery.md#a-phone-stops-halfway-through-a-request)
waits for more of the header while local input and drawing proceed.

Run the [motion test](benchmarks.md#equipment-and-contention) with
`--separate --stall` on the ordinary merged image. ESP-EMU 1.5.0,
SHA-256 prefix `51971cfa01f7d148`, three fresh boots, disposable
flash and no equipment service. Each boot used the following order.
The active reader polled the dial every 80 ms with at most one request
outstanding. The second healthy reader used its own login every 240 ms.

| Load | Median panel p95 gap (ms) | Longest panel silence (ms) | Active reader changes in 3 s | Longest active reader gap (ms) |
| --- | ---: | ---: | ---: | ---: |
| Local only | 16.70 | 17.02 | - | - |
| Partial request | 16.85 | 17.22 | - | - |
| Active plus partial request | 16.82 | 17.03 | 9-12 | 2,021-2,098 |
| Active only | 16.84 | 33.46 | 36 | 88-91 |
| Two healthy readers | 16.74 | 17.18 | 36 | 87-97 |

All 15 drags consumed all 241 reports including release. Fourteen
recorded 180 changed frames in three seconds. The third active-only
drag recorded 175 changes across 179 frame numbers. Four intervening
scans had no observed change, never two in succession. This outlier
did not recur with the partial request.

The middle three seconds count the first changed RGB565 band of each
DSI frame and distinct dial replies. The panel columns give the median
of three p95s and the maximum gap including the two window edges.
Reader columns give ranges across boots. A change anywhere in the
frame counts. This cannot establish that every pixel or intended
position was correct on the round panel.

The extra connection completed TLS, sent part of a GET header and
stopped sending. From 80 ms after that write to observed closure,
the six holds lasted 1,929-1,933 ms. Each included 115-116 changed
panel frames. The healthy reader's longest request took 1,949-1,989
ms. Its first changed reply at or after closure arrived within 5.3 ms
of observing the close, without a reconnect. Both events can land
in the same emulator time slice. The gap between changed replies
includes the poll interval and can exceed the duration of the request.

This exercises an unfinished request. A phone that simply stops
reading a delivered response is a [separate case](network-recovery.md#a-phone-stops-halfway-through-a-request).
Repeat on the board with the phone and panel visible together.
Time until receipt does not establish browser paint or touch-to-light
latency. Keep this fault case separate from normal LAN targets.

## Six sessions

The [viewer test](../tests/migration/viewers.mjs) signed in six times
and expanded from one to two, four and six concurrent requests. The
last of six warm full-state responses arrived in 55.9 ms on C++ and
55.6 ms on Rust. A separate timing build with the dial endpoint took
46.0 ms. These are single runs. Opening connections is more expensive
and variable. Growing from four to six dial readers took 1,404 ms.

In the dial trial, internal free space fell from 208,579 to 208,019
bytes as five more connections opened. PSRAM free fell from 31,568,264
to 31,440,068 bytes. Closing all six and opening one restored internal
space to 208,579 bytes and PSRAM to 31,566,848. Each run reused all
warm connections, opened one new connection after closing the pool
and showed a fresh page change to a different login.

The [subsequent stalled request trial](network-recovery.md#a-phone-stops-halfway-through-a-request)
tested two clients that stop sending mid-request. The original server
took over ten seconds to serve another viewer. NET-08 reduced that wait
to about two seconds in the same trial.

### Viewer reconnects with four peers

PERF-15. The [six-cycle replay](benchmarks.md#equipment-and-contention)
keeps Shield, Denon, LG and Home Assistant active while reusing six
Webmin logins. On each Settings swipe the main connection stays open
and five more negotiate TLS. A second read must reuse all six sockets
and show the same 153-unit scroll. After the extra five close, one
fresh LG Up must arrive exactly once. A control repeats the workload
with serial reads on one socket and a two-second allowance for the
first batch. The padding approximates the time spent opening sockets.

The Shield fixture normally sends just one heartbeat at setup. In an
initial trial the firmware dropped that silent peer after 30 guest
seconds. The fixture now sends one heartbeat per swipe and checks the
reply on the original connection. The production timeout is unchanged.

On ESP-EMU 1.5.0 with the ordinary image `51971cfa01f7d148`, all 66
touch reports including six releases reached the driver. The first
changed band appeared before the extra connections finished opening
in every cycle. Times below cover six cycles on one boot in guest ms.

| Observation | Median | Range |
| --- | ---: | ---: |
| First changed panel band | 36.2 | 29.9-46.3 |
| Changed center scanline | 81.9 | 76.6-87.5 |
| Last dial reply with five new connections | 2,327.5 | 1,918.5-2,429.6 |
| Last dial reply with all connections warm | 51.0 | 50.7-51.0 |
| Fresh LG Up at the peer after closing five | 26.0 | 20.5-30.1 |

Use the timing image `510b304bc784a575` for memory. The six logins
already exist in the baseline. Each cycle samples after the warm batch,
then again after the LG key with one socket left. The last sample
returns to the unscrolled Settings screen and allows another 1.2 guest
seconds to settle.

| Timing run | Initial free PSRAM | Settled free PSRAM | Difference (bytes) | Extra allocated PSRAM blocks |
| --- | ---: | ---: | ---: | ---: |
| Six sockets, first boot | 31,440,972 | 31,430,224 | -10,748 | 13 |
| One socket, control | 31,440,972 | 31,431,472 | -9,500 | 14 |
| Six sockets, repeat | 31,440,828 | 31,430,140 | -10,688 | 13 |

With six sockets, free internal RAM fell from 206,519 to 205,959
bytes and allocated blocks rose from 382 to 387. Both figures returned
to baseline on all twelve closes. The largest free internal block stayed
at 155,648 bytes. The smallest stack headroom reported was 18,872
bytes on LG.

Free PSRAM rose by 119,552 to 126,264 bytes between each six-socket
sample and its following one-socket sample. The settled shortfall
exceeded the control by 1,188 to 1,248 bytes. With slightly different
poll counts and transient TCP allocations, these short runs cannot
attribute the residual to a leak. The largest free PSRAM block never
fell below 30,932,992 bytes in the snapshots.

All runs checked that Denon and Home Assistant continued polling
without writes, the logged-out cookie failed, a different login still
worked and a final Shield key reached the peer once. These guest
samples cannot establish peak handshake memory, long-term retention,
physical touch latency or Wi-Fi performance. Repeat the combined
matrix on the board with the normal and instrumented builds.

## Editing and artwork

In one `--load --require-taps` run, all twelve 16 KiB draft previews
completed in 152-217 ms while another browser read the dial. Three
swipes, six simultaneous taps and three 20 ms taps started partway
through an upload consumed every report. First changed bands took
29-49 ms. A local save took 48 ms. A stale apply returned 409 and
logout blocked further edits. Repeat the flash test on the board.

In the [short artwork trial](../tests/migration/artwork.mjs) the
RC-1262 used 596,480 bytes of cache. From down to final flush, cold open
took 181 ms and a held key took 7 ms. Simulated pressure and a partial
allocation both fell back to direct drawing, taking 263-264 ms to open
and 23 ms to highlight. The six variants checked alignment and release
and closed the artwork once each. The timing build can force cache
failures. These numbers do not predict how often they happen.

## Memory and scheduling

Three diagnostic runs on each image used full state on both sessions.
The older trace has no separate PSRAM or room-task field. Each entry is the
median at login compared with the median at that stage, in bytes and outstanding
allocated blocks across all 8-bit heaps. Positive numbers mean more
memory in use. Each row includes the preceding clients, so cache and
session changes contribute as well. Snapshots cannot count temporary
allocations between reads.

| After adding | C++ bytes | Rust bytes | C++ blocks | Rust blocks |
| --- | ---: | ---: | ---: | ---: |
| Shield | 50,008 | 45,696 | 177 | 63 |
| Denon | 61,720 | 52,016 | 417 | 153 |
| LG | 131,248 | 117,024 | 709 | 256 |
| HA | 143,092 | 123,148 | 897 | 316 |
| Second viewer | 154,096 | 124,536 | 1,014 | 319 |
| Blocked read, key and swipe | 155,820 | 129,548 | 1,023 | 341 |
| After drops, closing and reopening | 151,624 | 129,940 | 964 | 340 |

Rust started with less free memory. The four connected services added
less to that starting cost. The 8-bit total already includes internal RAM.

| Free space in bytes | C++ | Rust |
| --- | ---: | ---: |
| All 8-bit heaps at login | 31,994,647 | 31,777,459 |
| Internal at login | 235,715 | 208,579 |
| Internal during contention | 234,775 | 207,555 |
| Lowest internal watermark since boot | 227,460 | 198,984 |
| Smallest observed largest internal block | 184,320 | 159,744 |
| PSRAM during contention | - | 31,440,496 |
| Lowest PSRAM watermark since boot | - | 31,182,236 |
| Smallest observed largest PSRAM block | - | 30,932,992 |

On the Rust image, internal free space stayed at 207,555 bytes and 375
blocks in use across all three drops and the final viewer reconnect.
The lowest reported stack headroom in bytes was 44,080 for the room task,
45,096 for Webmin, 22,796 for discovery, 20,176 for Denon, 19,836 for
Shield, 19,016 for LG and 20,244 for HA. On C++ the smallest value was
14,268 for Shield. Use the [endurance trial](endurance.md) to check slow
losses over many more cycles.

The Rust timing build measures owner queue wait separately from execution.
During the held HA read, maximum wait and maximum execution were 51 us
and 1,336 us for input, 181 us and 902 us for full state. In three
additional dial-reader runs the dial maxima were 163 us and 120 us.
The editor overlap trial saw a 6,232 us display wait. Record waits as
well as work. A fast operation can spend most of its time queued.

## Repeat conditions

Image identifiers below are SHA-256 prefixes of local merged images.
The [original manifest](benchmarks/qualification.json) gives the full
reference digest. Keep the ordinary comparison independent of tracing.

| Use | C++ | Rust |
| --- | --- | --- |
| Ordinary pairs and motion | `d7d08cff1b67ee8d` | `babe519d9043f939` |
| Current harness, six sessions and LG breakdown | `d7d08cff1b67ee8d` (sessions only) | `d3b82a7c3091a8ab` |
| Diagnostic memory and stack | `968092c532461510` | `bce5b40ad72b184c` |

The second Rust image includes the queue instrumentation change with
probes disabled. The runs precede the correction to missing page defaults.
The test profile supplied all factory pages. Host load and TLS handshakes
vary. Treat individual timings as observations. For [PERF-13 and PERF-15](backlog.md#display-and-viewer-trials),
repeat the [matrix](rust-migration.md#combined-load-matrix) on like board
builds. Measure CPU time per task, missed input and frame deadlines,
actual Wi-Fi delays and physical light output. Elapsed guest cycles include
idle time and cannot establish CPU utilization.
