# Round dial model and input

This crate owns the [visible state](src/model/mod.rs), action keys, layout,
navigation, keyboard cursor and [contact handling](src/gestures.rs). The only
dependency is [touch-regions](../../libs/touch-regions/) with allocation
enabled. The current implementation uses Rust `std` and assumes a 466-pixel
circular display. The labels and available actions reflect a media remote.

## Use it separately

Copy this directory and `rust/libs/touch-regions`, keeping their relative
paths or editing the dependency in `Cargo.toml`. The model has no display
library, document parser, equipment policy or network calls. Run
`cargo test --manifest-path rust/app/dial/Cargo.toml` from this checkout.
An extracted copy can use `cargo test` in the crate directory.

1. Create a `model::Face` and set the current data and available controls.
   A clone shares the page layout. Edit a private copy with `pages_mut()`.
2. Use [the menu](src/menu.rs) for navigation, settings and history.
   Keep one session per dial. Use a monotonic clock for timeouts.
3. Supply [the four dial methods](src/lib.rs) to expose a face, accept
   presses and turns and optionally handle scrolling. Keep equipment
   identity and permission checks with the code that acts on a key.

## Use the existing pages

Add [puck-panel](../panel/) for page layout and touch targets. See
[the input example](../panel/examples/input.rs) for an application without
graphics. If the meaning of a control changes during a touch, call
`TouchSurface::bindings_changed` even when its pixels are unchanged.
A page change is detected when you publish the new targets.

The [LVGL example](../panel/examples/press_release.rs) adds a display.
See the [embedding guide](../../../src/README.md) for build requirements
and [the standalone check](../../../tests/module_reuse/export.py) for
the exact set of files used in the separate project.
