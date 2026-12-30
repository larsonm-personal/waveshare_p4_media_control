# Touch regions

This package validates a bounded set of labelled polygons and selects
a region only for a point in its open interior. With default features it
uses only Rust core, borrows two slices and allocates no heap memory. There are no graphics,
file format, network or event loop dependencies.

Use `Layout::new` once with the source width and height (1 to 8192).
Supply 1 to 128 distinct nonzero IDs and the exclusive point offset of
each outline, in order. The last offset must equal the point count.
Each polygon has 3 to 64 integer points. An outline closes automatically.
Both winding orders are allowed. Invalid, folded and overlapping polygons
are rejected. Touching is allowed. An exact edge, a gap or a non-finite
query coordinate never selects a region.

For an owned map, enable the optional `alloc` feature. Construct
[`IndexedLayout`](src/indexed.rs) once with the same dimensions, the
region slice and a vector of points. It checks the map before accepting
it and adds eight bytes per region for integer bounds. No allocation is
needed for a query. Use `hit` for the original ID, or `hit_index` and
`polygon` for the zero-based position and its outline. Only a full
polygon test can accept a point.

`Projection` uses the rendered width and a signed offset. It rounds each
scaled distance to the nearest pixel before adding that offset. Conversion
checks prevent overflow. Use `original` for a tap. Rounding an outline and
then using those pixels for selection would change the boundary.

Use `Projection::outline` for one polygon when both screen points and
a damage rectangle are needed. The closure receives one complete slice
and its bounds. An invalid final vertex prevents the closure from
running. The closure can draw immediately or copy into caller storage.
The implementation checks up to 64 points using 512 bytes of local
point storage. Bounds include offscreen and negative coordinates.

Keep the validated slices immutable. `hit_prepared` supports callers which
cannot keep a Rust borrow between calls. It checks offsets and ambiguous
hits again. Use `Layout::new` to validate any replacement in full first.
The caller retains the selected ID's meaning and must check for a revision
change or a cancelled gesture before acting on it.

Run `cargo test --offline` and `cargo run --offline --example handset` or
`--example machine`. Copy this directory by itself. No workspace manifest
or build script is needed. This package is private pending release review.

## Round displays

`controls::Zone` tests centered rectangles, inclusive buttons, strict discs,
half-open rows and wrapping sectors with integer arithmetic. State the
priority by iterating in the same order as the controls overlap. A sector
starts at twelve o'clock and sweeps clockwise. `controls::midpoint` returns
its label center at the requested distance, including half-degree positions.

`viewport::Lens` uses the bounds from `Layout` and a circular aperture. Fit
at a chosen scale from 1 to 2. The returned `View` gives the destination
rectangle and legal origin limits. Use `place` for a drag, `zoom` for a
change of scale, and `center` / `restore` to share a focal point between
different displays. `projection` uses that same view for outlines and
inverse hit testing. The caller retains the artwork, manages contact
lifetimes and decides which targets are available.
