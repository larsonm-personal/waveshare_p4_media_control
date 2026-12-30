//! Geometry and public assignments for an editable or installed handset.
//! Never expose buttons until the complete geometry has passed validation.
use super::{Failure, Kind, ResultDoc, Value, Writer};
use crate::bindings::{Action, Device};
use bounded_json::{Options, parse, slot_capacity};
use puck_dial::regions::{
    Bounds, Error, IndexedLayout, MAX_EXTENT, MAX_REGIONS, MAX_VERTICES, Point, Region,
};
use std::sync::Arc;

pub const MAX_BYTES: usize = 64 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub width: i32,
    pub height: i32,
    pub sha256: String,
    pub source: String,
    pub reference: String,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Button {
    pub id: String,
    pub label: String,
    pub action: Action,
    pub value: String,
    pub tags: u32,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    pub id: String,
    pub revision: u32,
    pub device: Device,
    pub name: String,
    pub image: Image,
    pub buttons: Vec<Button>,
    geometry: Arc<IndexedLayout>,
}

impl Profile {
    pub fn bounds(&self) -> Bounds {
        self.geometry.bounds()
    }

    /// The viewer retains the checked layout for the lifetime of an open picture.
    pub fn geometry(&self) -> Arc<IndexedLayout> {
        self.geometry.clone()
    }

    pub fn polygon(&self, index: usize) -> &[Point] {
        self.geometry.polygon(index).expect("profile button index")
    }

    pub fn hit(&self, x: f64, y: f64) -> Option<usize> {
        self.geometry.hit_index(x, y)
    }
}

pub(super) fn lower_hex(s: &str, len: usize) -> bool {
    s.len() == len
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Installed,
    Source,
}

fn number(value: Option<Value<'_>>, min: i32, max: i32) -> ResultDoc<i32> {
    value
        .and_then(Value::integer)
        .and_then(|n| i32::try_from(n).ok())
        .filter(|n| (min..=max).contains(n))
        .ok_or(Failure::Shape)
}

impl Writer<'_> {
    fn artwork(&mut self, image: Value<'_>) -> ResultDoc<Image> {
        self.remote_fields(
            image,
            &["file", "source", "reference", "sha256", "width", "height"],
        )?;
        let digest = self.remote_text(image, "sha256")?;
        if self.remote_text(image, "file")? != "face.svg" {
            return Err(self.invalid(format_args!("Expected a local face.svg")));
        }
        if !lower_hex(digest, 64) {
            return Err(self.invalid(format_args!("Invalid image digest")));
        }
        Ok(Image {
            width: number(image.get("width"), 1, MAX_EXTENT)?,
            height: number(image.get("height"), 1, MAX_EXTENT)?,
            sha256: digest.into(),
            source: self.remote_text(image, "source")?.into(),
            reference: match image.get("reference") {
                Some(_) => self.remote_text(image, "reference")?.into(),
                None => String::new(),
            },
        })
    }

    fn polygon(
        &mut self,
        key: Value<'_>,
        id: &str,
        image: &Image,
        points: &mut Vec<Point>,
    ) -> ResultDoc {
        let polygon = key.get("polygon").ok_or(Failure::Shape)?;
        if polygon.kind() != Kind::Array || !(3..=MAX_VERTICES).contains(&polygon.count()) {
            return Err(self.invalid(format_args!("Expected 3 to 64 vertices for {id}")));
        }
        for pair in polygon.elements() {
            if pair.kind() != Kind::Array || pair.count() != 2 {
                return Err(self.invalid(format_args!("Expected an x,y pair for {id}")));
            }
            points.push(Point {
                x: number(pair.at(0), 0, image.width)?,
                y: number(pair.at(1), 0, image.height)?,
            });
        }
        Ok(())
    }

    fn read_button(
        &mut self,
        source: &Source<'_>,
        key: Value<'_>,
        previous: &[Button],
    ) -> ResultDoc<Button> {
        let fields = [
            "id",
            "label",
            "action",
            "unavailable",
            "polygon",
            "ip",
            "ir",
            "tags",
        ];
        let allowed = match source.format {
            Format::Installed => &fields[..5],
            Format::Source => &fields[..],
        };
        self.remote_fields(key, allowed)?;
        let id = self.remote_text(key, "id")?;
        self.remote_id(id)?;
        if previous.iter().any(|button| button.id == id) {
            return Err(self.invalid(format_args!("Duplicate button: {id}")));
        }
        let label = self.remote_text(key, "label")?;
        let (action, value, tags) = match source.format {
            Format::Source => self.source_key(source.root, key, source.device, id)?,
            Format::Installed => {
                let (action, value) = self.assignment(key, source.device, id)?;
                (action, value, 0)
            }
        };
        Ok(Button {
            id: id.into(),
            label: label.into(),
            action,
            value: value.into(),
            tags,
        })
    }

    fn buttons(
        &mut self,
        source: &Source<'_>,
        image: &Image,
    ) -> ResultDoc<(Vec<Button>, IndexedLayout)> {
        let entries = source.root.get("buttons").ok_or(Failure::Shape)?;
        let count = entries.count();
        if entries.kind() != Kind::Array || !(1..=MAX_REGIONS).contains(&count) {
            return Err(self.invalid(format_args!("Expected 1 to 128 remote buttons")));
        }
        // Size the one shared vertex array to the actual polygons. The cap
        // also applies before we have validated every declared polygon.
        let mut vertices = 0;
        for key in entries.elements() {
            if let Some(polygon) = key.get("polygon") {
                vertices += polygon.count().min(MAX_VERTICES);
            }
        }
        let mut points = Vec::with_capacity(vertices);
        let mut buttons = Vec::with_capacity(count);
        let mut regions = Vec::with_capacity(count);
        for key in entries.elements() {
            let button = self.read_button(source, key, &buttons)?;
            self.polygon(key, &button.id, image, &mut points)?;
            buttons.push(button);
            regions.push(Region {
                id: buttons.len() as u32,
                end: points.len() as u32,
            });
        }
        let name = |slot: u32| buttons[slot as usize - 1].id.as_str();
        let geometry =
            IndexedLayout::new(image.width, image.height, &regions, points).map_err(|problem| {
                match problem {
                    Error::Invalid(i) => {
                        self.invalid(format_args!("Invalid polygon for {}", name(i)))
                    }
                    Error::Overlap(i, j) => self.invalid(format_args!(
                        "Overlapping buttons: {} and {}",
                        name(j),
                        name(i)
                    )),
                    _ => Failure::Shape,
                }
            })?;
        Ok((buttons, geometry))
    }
}

struct Source<'a> {
    format: Format,
    root: Value<'a>,
    device: Device,
}

pub fn unpack(format: Format, writer: &mut Writer<'_>, text: &[u8]) -> ResultDoc<Profile> {
    writer.used = 0;
    if text.len() > MAX_BYTES {
        return Err(Failure::Length);
    }
    let mut decoded = vec![0; text.len()];
    let mut slots = vec![[0; 4]; slot_capacity(text)];
    let root = parse(
        text,
        &mut decoded,
        &mut slots,
        Options {
            comments: false,
            max_depth: 10,
        },
    )
    .map_err(|e| match e.problem {
        bounded_json::Problem::NeedSlots | bounded_json::Problem::NeedBytes => Failure::Capacity,
        _ => Failure::Shape,
    })?;
    let fields = [
        "version", "id", "revision", "name", "device", "image", "buttons", "ip", "ir",
    ];
    let allowed = match format {
        Format::Installed => &fields[..7],
        Format::Source => &fields[..],
    };
    writer.remote_fields(root, allowed)?;
    number(root.get("version"), 1, 1)?;
    let id = writer.remote_text(root, "id")?;
    writer.remote_id(id)?;
    let revision = number(root.get("revision"), 1, 65535)? as u32;
    let device = Device::from_role(writer.remote_text(root, "device")?).ok_or(Failure::Shape)?;
    if format == Format::Source {
        writer.protocols(root, device)?;
    }
    let name = writer.remote_text(root, "name")?;
    let image = writer.artwork(root.get("image").ok_or(Failure::Shape)?)?;
    let source = Source {
        format,
        root,
        device,
    };
    let (buttons, geometry) = writer.buttons(&source, &image)?;
    Ok(Profile {
        id: id.into(),
        name: name.into(),
        device,
        revision,
        image,
        buttons,
        geometry: Arc::new(geometry),
    })
}
