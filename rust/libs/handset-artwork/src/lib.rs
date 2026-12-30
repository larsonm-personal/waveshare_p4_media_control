//! Compact a remote-control drawing and report each key's movement.
//! The caller owns the hit map. Optional JSON support applies the same
//! edits to the button polygons. No rendering or file access is needed.
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;
use alloc::{string::String, vec::Vec};
use core::fmt;

mod layout;
#[cfg(feature = "map")]
pub mod map;
mod svg;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visibility {
    /// A permanent key. Its artwork may be part of the background.
    Fixed,
    /// An individually drawn key that should remain visible.
    Visible,
    /// Remove the keyed artwork and do not keep its hit area.
    Hidden,
}

#[derive(Clone, Copy, Debug)]
pub struct Button<'a> {
    /// The part after `key-` in the SVG element ID.
    pub id: &'a str,
    /// Extreme y coordinates of the original hit area, in drawing units.
    pub top: i32,
    pub bottom: i32,
    pub visibility: Visibility,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    Hidden,
    /// Subtract this nonnegative distance from each vertex's y coordinate.
    Keep {
        shift: i32,
    },
}

#[derive(Debug)]
pub struct Artwork {
    pub svg: String,
    pub height: i32,
    /// One entry per input button, in the original order.
    pub buttons: Vec<Placement>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    InvalidSvg,
    Element,
    Attribute,
    Key,
    Gradient,
    Paint,
    Style,
    Dimensions,
    ButtonId,
    MissingKey(String),
    Span,
    Empty,
}

impl fmt::Display for Error {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::InvalidSvg => "Invalid SVG",
            Self::Element => "Unsupported SVG element",
            Self::Attribute => "Unexpected SVG attribute",
            Self::Key => "Duplicate or nested SVG key",
            Self::Gradient => "Bad gradient reference",
            Self::Paint => "Expected local paint",
            Self::Style => "Expected CSS text",
            Self::Dimensions => "SVG dimensions do not match",
            Self::ButtonId => "Duplicate or empty button ID",
            Self::MissingKey(id) => return write!(out, "Missing SVG artwork for key-{id}"),
            Self::Span => "Invalid drawing span",
            Self::Empty => "Keep at least one button visible",
        };
        out.write_str(message)
    }
}
impl core::error::Error for Error {}

const MAX_DIMENSION: i32 = 8192;

/// Validate the drawing and calculate replacements before touching the map.
/// Returns `Ok(None)` if neither the keys nor the footer need to change.
pub fn compact(
    svg: &str,
    width: i32,
    height: i32,
    buttons: &[Button<'_>],
) -> Result<Option<Artwork>, Error> {
    let document = svg::parse(svg, width, height)?;
    let root = document.root_element();
    svg::check_keys(root, buttons)?;
    layout::arrange(root, width, height, buttons, svg.len())
}
