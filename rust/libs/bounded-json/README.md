# bounded-json

A read-only JSON and JSONC decoder for small systems. It uses safe Rust
and `core` only. It has no allocator, product dependencies, build script
or generated source. The [example](examples/read.rs) lends fixed storage.

Supply bytes for decoded keys, strings and numeric spellings and one
16-byte `Slot` for every container, key and scalar. Input length in bytes
bounds both capacities. A smaller pool returns an error with a byte
offset. The input can go away immediately after decoding. The value and
all iterators borrow the pools until their last use.

Objects preserve input order and reject duplicate decoded keys. Lookup
and array indexing scan siblings. Duplicate checks can take quadratic
time in the width of one object. Limit the input size before decoding.
Traversal skips each nested value in one step. The reader uses a fixed
stack for up to 32 levels and rejects a request above that bound.

The default depth is 16 with the root at depth zero. An initial UTF-8
BOM is allowed. Opt in to line and block comments. Files must be UTF-8
including the comments and must contain one complete value. Raw NULs,
unpaired surrogates, non-finite numbers and trailing commas fail.
`integer()` requires an i64 token with no fraction or exponent. Call
`number()` for exact spelling or `real()` for finite f64 conversion.

To extract, copy this directory, then run `cargo test --offline`,
`cargo run --offline --example read` and `cargo build --offline --release
--target riscv32imafc-unknown-none-elf` with that target installed.

To compare two complete inputs, create `Scratch { data, slots }`. Its
`parse` method returns the value and the unused suffix of both buffers.
Pass that suffix to the next parse. Earlier values stay readable even
if a later input fails. No capacity split must be guessed in advance.

Use `value.write_json(&mut writer, pretty)` to serialize a complete value
or a subtree to any `core::fmt::Write` sink. This preserves numeric spellings
and member order, with standard escaping and optional two-space indentation.
Use `value.write_object(&mut writer, pretty, keep)` to select the immediate
members of an object by name. Nested values keep all their members.
Comments and the BOM are discarded. `quoted` writes a single escaped string.
On a sink error discard the partial document. The writer also uses bounded
stack space, including at the nesting limit.
