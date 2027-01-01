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
