# Infrared records

A safe `no_std` library for a single receiver's observations and exact button
sources. It borrows pulse buffers and catalog strings. It needs no allocator,
operating system, device driver, database, build script or other crate.
Copy this directory as a unit. Run `cargo test` and
`cargo run --example capture` for a synthetic press with a second burst.

## Read a press

1. Limit the receive buffer to `MAX_TIMINGS` before collecting any chunks.
   Pass the sender's original count to `Waveform::new` along with the
   complete slice. A count derived from the slice cannot detect lost chunks.
   The caller must also check that the receiver, boot, sequence and offsets
   stayed consistent during assembly.
2. Keep the validated signed timings. The first mark is positive. Spaces
   are negative. The optional terminal space is validated and retained as
   idle evidence, outside the returned timing slice and duration.
3. Start with `segments(None)`. For an explicit repeat threshold, supply
   `Some(microseconds)`. A space equal to or longer than the threshold
   ends a segment. The boundary belongs to the preceding segment as
   `gap_after_us`. The first segment must contain at least three timings.
   Later fragments, including a lone mark, survive inspection. They do
   not count as separate presses.
4. Record the actual carrier evidence. A demodulating receiver leaves it
   unknown. An operator's choice is assumed, an instrument can supply
   measured Hz, and a catalog declares a value. No default is inferred.
5. Keep the receiver's repeat hint separate from gap analysis. To collect
   distinct observations from one receiver, call `Capture::distinct_id`
   with previously accepted IDs. It rejects anonymous, reused and flagged
   presses. A missing hint stays unknown. A new boot creates a different
   identity even if the sequence restarts.

## Bounds

| Field | Inclusive constraint |
| --- | --- |
| Raw signed microseconds | 3 to 7,168 values, including optional idle. At most 28,672 bytes of caller-owned i32 storage. |
| Each mark or space | Magnitude 1 to 100,000 us, including idle |
| Whole waveform | At most 1,000,000 us including internal gaps, excluding terminal idle |
| Known carrier | 20,000 to 60,000 Hz |
| Boot and sequence | 0 to 2,147,483,647 and 1 to 2,147,483,647 respectively |
| OpenInfrared reference | 40 lowercase hex revision digits, nonblank profile up to 512 bytes and exact key up to 256 bytes, no ASCII controls |

## Keep the evidence separate

`Button::Learned` retains the press even when there is no catalog or no
match. `Button::Catalog` keeps the exact revision, profile and key beside
the waveform and declared frequency. Keep alternative references in
caller storage. Equal timings can have several aliases and several
candidate profiles. A raw comparison must never change the original
source or qualify an effect.

The records are borrowed views. Their memory layout is not a file or
wire format. Keep backing buffers private. Debug output for a waveform
omits the pulses. Do not log or export timing slices. The caller owns
device identity, transport, display labels, matching, trial observations,
approval policy, private persistence and erasure.
