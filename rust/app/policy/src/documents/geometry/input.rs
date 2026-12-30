//! Apply page edits to a private copy of the logical layout.
use super::{CIRCLES, DIRECTIONS, TILES};
use crate::{
    documents::{Kind, MENUS, PageActions, ResultDoc, Value, Writer},
    gestures::RADIUS,
    model::{Bindings, Rect, RingRegions},
};
use core::fmt::Arguments;

#[derive(Default)]
pub(in crate::documents) struct Layout {
    pub bindings: Box<Bindings>,
    pub menus: [Option<usize>; MENUS.len()],
    pub actions: PageActions,
}
fn ring<'a>(
    b: &'a mut Bindings,
    page: &str,
) -> Option<(&'a mut RingRegions, &'static [&'static str; 4])> {
    Some(match page {
        "home" => (&mut b.home.regions, &DIRECTIONS),
        "favorites" => (&mut b.favorites.regions, &DIRECTIONS),
        "scenes" => (&mut b.scenes.regions, &TILES),
        "handsets" => (&mut b.handsets.regions, &TILES),
        "receiver" => (&mut b.receiver.regions, &DIRECTIONS),
        "remote" => (&mut b.remote.regions, &DIRECTIONS),
        "step" => (&mut b.step.regions, &["top", "", "bottom", ""]),
        _ => return None,
    })
}
fn rectangle<'a>(b: &'a mut Bindings, page: &str, name: &str) -> Option<&'a mut Rect> {
    Some(match (page, name) {
        ("home", "full_remote") => &mut b.remote_button,
        ("scenes", "top") => &mut b.scenes.top_bar,
        ("scenes", "bottom") => &mut b.scenes.bottom_bar,
        ("network", "back") => &mut b.network.bar,
        ("observer", "bottom") => &mut b.observer.bar,
        ("keypad", "done") => &mut b.keypad.regions.done,
        ("keypad", "transport") => &mut b.keypad.regions.transport,
        ("handset", "left") => &mut b.layout.handset.left,
        ("handset", "right") => &mut b.layout.handset.right,
        ("handset", "feedback") => &mut b.layout.handset.feedback,
        ("handset", "track") => &mut b.layout.handset.track,
        _ => return None,
    })
}
impl Writer<'_> {
    fn number(&mut self, v: Value<'_>, low: i32, high: i32, path: Arguments<'_>) -> ResultDoc<i32> {
        v.integer()
            .and_then(|n| i32::try_from(n).ok())
            .filter(|n| (low..=high).contains(n))
            .ok_or_else(|| {
                self.invalid(format_args!(
                    "Expected an integer from {low} to {high} at {path}"
                ))
            })
    }
    fn pair(
        &mut self,
        out: [&mut i32; 2],
        v: Value<'_>,
        low: i32,
        high: i32,
        path: Arguments<'_>,
    ) -> ResultDoc {
        if v.kind() != Kind::Array || v.count() != 2 {
            return Err(self.invalid(format_args!("Expected a pair at {path}")));
        }
        for (n, raw) in out.into_iter().zip(v.elements()) {
            *n = self.number(raw, low, high, path)?;
        }
        Ok(())
    }
    fn rectangle(&mut self, out: &mut Rect, shape: Value<'_>, path: Arguments<'_>) -> ResultDoc {
        if shape.kind() != Kind::Object {
            return Err(self.invalid(format_args!("Expected a rectangle at {path}")));
        }
        for (name, field) in shape.members() {
            match name {
                "center" => self.pair(
                    [&mut out.0, &mut out.1],
                    field,
                    -RADIUS,
                    RADIUS,
                    format_args!("{path}.center"),
                )?,
                "size" => self.pair(
                    [&mut out.2, &mut out.3],
                    field,
                    0,
                    RADIUS * 2,
                    format_args!("{path}.size"),
                )?,
                _ => return Err(self.invalid(format_args!("Unknown rectangle property at {path}"))),
            }
        }
        Ok(())
    }
    pub(in crate::documents) fn regions(
        &mut self,
        layout: &mut Layout,
        page: &str,
        raw: Value<'_>,
    ) -> ResultDoc {
        if raw.kind() != Kind::Object {
            return Err(self.invalid(format_args!("Expected an object at pages.{page}.regions")));
        }
        let w = &mut *layout.bindings;
        for (name, shape) in raw.members() {
            let path = format_args!("pages.{page}.regions.{name}");
            if let Some(rect) = rectangle(w, page, name) {
                self.rectangle(rect, shape, path)?;
            } else if page == "handset" && name == "header_height" {
                w.layout.handset.header_height = self.number(shape, 44, RADIUS, path)?;
            } else if page == "keypad" {
                if shape.kind() != Kind::Object {
                    return Err(self.invalid(format_args!("Expected a shape at {path}")));
                }
                let i = CIRCLES
                    .iter()
                    .position(|&s| s == name)
                    .ok_or_else(|| self.invalid(format_args!("Unknown circle at {path}")))?;
                let c = &mut w.keypad.regions.circles[i];
                for (key, v) in shape.members() {
                    match key {
                        "center" => self.pair(
                            [&mut c.0, &mut c.1],
                            v,
                            -RADIUS,
                            RADIUS,
                            format_args!("{path}.center"),
                        )?,
                        "radius" => {
                            c.2 = self.number(v, 30, RADIUS, format_args!("{path}.radius"))?
                        }
                        _ => {
                            return Err(
                                self.invalid(format_args!("Unknown circle property at {path}"))
                            );
                        }
                    }
                }
            } else if let Some((region, slots)) = ring(w, page) {
                if name == "center"
                    && shape.count() == 1
                    && let Some(radius) = shape.get("radius")
                {
                    region.center =
                        self.number(radius, 0, RADIUS, format_args!("{path}.radius"))?;
                    continue;
                }
                let index = slots
                    .iter()
                    .position(|&s| s == name)
                    .filter(|_| !name.is_empty() && shape.kind() == Kind::Object)
                    .ok_or_else(|| {
                        self.invalid(format_args!("Unknown region or invalid object at {path}"))
                    })?;
                let sector = &mut region.sectors[index];
                for (key, pair) in shape.members() {
                    match key {
                        "radius" => self.pair(
                            [&mut sector.0, &mut sector.1],
                            pair,
                            0,
                            RADIUS,
                            format_args!("{path}.radius"),
                        )?,
                        "angle" => self.pair(
                            [&mut sector.2, &mut sector.3],
                            pair,
                            0,
                            359,
                            format_args!("{path}.angle"),
                        )?,
                        _ => {
                            return Err(
                                self.invalid(format_args!("Unknown region property at {path}"))
                            );
                        }
                    }
                }
            } else {
                return Err(self.invalid(format_args!("Unknown region at {path}")));
            }
        }
        Ok(())
    }
    pub(in crate::documents) fn list_edits(
        &mut self,
        layout: &mut Layout,
        menu: Option<usize>,
        values: Value<'_>,
        path: Arguments<'_>,
    ) -> ResultDoc {
        self.list_labels(values, path)?;
        let list = match menu {
            Some(n) => &mut layout.bindings.layout.menus[n],
            None => &mut layout.bindings.layout.settings.list,
        };
        let out = &mut list.geometry;
        for (k, v) in values.members() {
            let field = format_args!("{path}.list.{k}");
            match k {
                "y" => out.y = self.number(v, -16, 16, field)?,
                "width" => out.width = self.number(v, 316, 344, field)?,
                "height" => out.height = self.number(v, 54, 66, field)?,
                "exit" => self.rectangle(&mut out.exit, v, field)?,
                "title" => list.title = v.text().unwrap_or_default().into(),
                "exit_label" => list.exit_label = v.text().unwrap_or_default().into(),
                _ => return Err(self.invalid(format_args!("Unknown setting at {field}"))),
            }
        }
        Ok(())
    }
}
