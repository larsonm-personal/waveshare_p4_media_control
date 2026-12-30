# handset-artwork

Remove optional buttons from a local SVG remote. If a whole row is
empty the rows below move up. The result includes one placement for each
original button, so the drawing and hit map can move together.

The package runs with `no_std` and an allocator. It uses `roxmltree` and
has no firmware or application dependency. For a separate project take
this directory as a path dependency. The [compact example](examples/compact.rs)
uses a three-button drawing.

~~~sh
cargo test
cargo run --example compact
cargo test --features map
~~~

## Input and output

Use pixel dimensions from 1 through 8192. The SVG must have integer
width and height, a matching `0 0 width height` view box and the SVG
namespace. Give each button its ID without the `key-` prefix and the
smallest and largest y coordinates of its hit polygon. IDs must be unique.

- A fixed button can share the background.
- A visible or hidden button needs an element with its own `key-ID`.
- A hidden polygon can be followed by a text caption. A group can contain
  the whole button, including the label. Keyed elements cannot be nested.

`compact` validates the supported local drawing subset. On `Ok(None)`
keep the original bytes. On a change, take the returned SVG and height,
remove hidden polygons and subtract each retained shift from every vertex's
y coordinate. Rows that overlap a visible key stay in place. Simple text
in a `footer` group below a `case` can be fitted even if no keys are hidden.

The optional `map` feature depends on `serde_json`. Its adapter accepts
an image with `width` and `height` and an array of buttons with `id`,
optional `tags` and a `polygon` of `[x,y]` vertices. Use `prepare` to hide
tags or `selected_art` for a boolean mask in source order.
[Examples](tests/map.rs) check the result and an invalid last vertex.

The caller owns document size limits, hit-testing rules, image digests,
commands, file access and display. Use the same coordinate system for
all artwork and hit areas. The supported subset is for local remote
drawings. It does not implement a general SVG renderer or sanitizer.
