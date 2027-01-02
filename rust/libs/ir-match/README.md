# Four-press infrared matching

This safe `no_std` crate compares signed raw timings from [ir-records](../ir-records/README.md).
It needs an allocator for the shortlist. It never opens a file, identifies
a decoded protocol, sends a frame or accesses a private button library.
The [separate P4 test](../../../modules/closet_ir/tests/direct/README.md#measure-raw-matching)
uses it without a PC service.

## Stage independent presses

The [recording batch](src/learning.rs) takes ownership of validated signed
buffers from one receiver boot. It accepts at most four increasing IDs and
7,168 total timings. The caller checks peer, scope, age, paging and repeat
flags first. Use the reported original length at admission. A failed push
leaves earlier recordings intact. Borrow captures for search or keep an
individual recording after an explicit manual save. The [encrypted
trial](../../../modules/closet_ir/tests/direct/README.md#receive-private-captures)
and [practice guide](../../../desktop/firmware/README.md#ir-practice)
use the same batch.

## Search

1. Pass four independent captures from the selected receiver in A1, A2,
   B1, B2 order to `Query::new`. Anonymous presses, reused boot/sequence
   pairs and possible repeats fail. The session owner checks peer and boot
   changes. Start with `Options::default()`. An explicit gap threshold
   compares only the first segment and leaves all four recordings intact.
2. Each pair needs matching frame lengths. Its measured spread is the
   largest absolute difference at any position. That is the default
   tolerance. An explicit limit also bounds the measured spread. If any
   equal-length cross-button pair is separated by at most the sum of the
   limits, ask for more distinct keys.
3. Call `query.search(bytes, read_exact, contains, vocabulary)`. The reader
   fills each supplied slice in sequence or returns `Error::Unavailable`.
   Pass the actual length from the same open file. An empty filter searches
   all profiles. ASCII case is ignored in the path substring. The scan reads
   all bytes for integrity even with a brand filter. Use a smaller pack to
   reduce I/O. An empty vocabulary needs no picker.
4. Within each profile, one reference waveform has to fit both presses of
   a button. Score the largest error across both presses and every position.
   Keep all equally close reference frames with their exact alias groups.
   Both buttons must match the same profile. Rank by the worse of the two
   errors, retaining catalog order on ties. No carrier is inferred.
5. `searched == 0` means the filter found no profiles. `profiles` gives
   one-button counts. An empty shortlist after a search means no shared
   family. `best_count() > 1` is a tie. Even a single result is provisional.
   Missing, malformed, truncated and oversize packs yield no report.
   Leave manual learning and existing controls available on every error.

With feature `picker`, supply up to 32 distinct whole labels. Their zero-based
positions are button IDs. Label lookup ignores ASCII case, so `GUIDE`
and `Guide` count as one key. Use one spelling per key. The first
matching position wins. `Guide / Help` remains a separate label.
Matched frames retain the original alias spellings. `report.filter(&[id])` reuses the [picker](../ir-picker/README.md)
to count distinguishing names and keep the ranked indices. Profiles with
no recognized label stay in the original report. A missing catalog name
cannot prove that the handset lacks a button. No Beamhound or C++ code
is required.

## Pack version 1

Generate locally from the [pinned archive](../../../third_party/python/openinfrared.py).
The builder verifies the source SHA-256 and saves the original GPLv2
notice beside the pack. Keep the [source and licensing notes](../../../docs/ir-catalog.md)
with it. No catalog data is committed. CRC-32 detects accidental damage.
Only load packs from a trusted build.

All integer fields are unsigned little-endian. The 64-byte header contains
`OIRRAW01`, the 40 ASCII revision digits, `GPL-2.0` followed by NUL, the
four-byte payload size and a four-byte CRC-32 of the payload. The reader
requires the exact pinned revision, byte count, checksum and end of stream.

- The payload starts with a four-byte profile count (1 to 8,192).
  Each family has a path string, a two-byte frame count and those frames.
  Profiles with no convertible frames still count as searched.
- Each frame starts with a two-byte odd timing count, then alternating
  mark and space magnitudes in microseconds starting with a mark. Each
  magnitude is two bytes. Zero escapes to a four-byte value above 65,535.
  Apply the [waveform limits](../ir-records/README.md#bounds). Terminal
  idle has already been removed.
- Each frame ends with a two-byte positive alias count and its strings.
  The builder groups identical carrier/timing entries before dropping the
  carrier. UTF-8 strings have two-byte byte lengths. Paths occupy 1 to
  512 bytes and labels up to 256. A zero-length label preserves an unnamed
  observation when upstream uses blanks or control characters. Never use
  it as a saved key.
- The reader caps the pack at 32 MiB and refills a 4 KiB buffer. The
  shortlist allows 24 families, 16 labels per button per family including
  tied frames, and 8 KiB of retained names plus bounded collection overhead.
  If a working set exceeds a limit, `TooBroad` requests a narrower search.
  No partial ranking is returned.

## Replay

Run these commands from the repository root with the pinned archive cached.
The pack builder requires a new output directory. Use `--archive PATH` on
both Python tools to select a local ZIP. Adjust the example executable
path if Cargo uses a custom target directory.

~~~powershell
cargo +1.99.1 test --locked --manifest-path rust/Cargo.toml -p ir-match --features picker
cargo +1.99.1 build --locked --manifest-path rust/Cargo.toml -p ir-match --release --example compare
python -B -m tools.ir_raw_index build/ir/all --sample all
python -B -m tools.ir_raw_replay rust/target/release/examples/compare.exe build/ir/all/index.bin
python -B -m tools.ir_raw_index build/ir/lg --contains TV/LG/
~~~

The [replay](../../../tools/ir_raw_replay.py) compares public profiles,
both button scores, alias groups, measured spreads, one-button counts,
ranking and ties against the [offline reference](../../../modules/closet_ir/ir_match.py).
The full 5,368-profile pack was 17,710,293 bytes. Denon Info and Back
found DNK-04-01. LG Info and Menu retained two tied families. Panasonic
Play and Stop needed the explicit separator when one observation included
a second frame. All nine cases agreed, including the unknown brand,
mixed families, overlapping buttons and too-tight tolerance. These are
synthetic signals. Physical handset compatibility remains unverified.
