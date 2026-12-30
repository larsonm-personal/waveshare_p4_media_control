use super::{Log, Manual, Power, ReceiverSource, State};
use crate::config::{Button, Equipment, IrSource, Pages, roles::Switch};
use media_clients::denon::{Compression, Reading as Receiver};
use puck_policy::{
    dial::equipment::{self, Availability, Binding, Event},
    model::*,
    routing::Scope,
};
use std::collections::BTreeSet;

pub fn shortcut<'a>(
    face: &Face,
    button: Option<&'a Button>,
    now: u64,
    log: &mut Log,
) -> (Key, Option<&'a Button>) {
    match button {
        Some(Button::Scene { key, .. } | Button::Key(key)) => {
            let k = face.enabled_key(*key);
            if k == Key::None {
                log.line(now, "Shortcut unavailable. Check the active device.");
            }
            (k, None)
        }
        Some(Button::Ir { source, .. }) => {
            log.line(
                now,
                format!(
                    "IR preview (shortcut)  {}  /  No signal sent",
                    reference(source)
                ),
            );
            (Key::None, None)
        }
        _ => (Key::None, button),
    }
}

fn reference(source: &IrSource) -> String {
    match source {
        IrSource::Catalog {
            revision,
            profile,
            button,
        } => format!(
            "OpenInfrared {}  /  {profile}  /  {button}",
            revision.get(..8).unwrap_or(revision)
        ),
        IrSource::Signal { .. } => String::new(),
    }
}

#[derive(Default)]
pub struct IrPreview {
    pub selected: Option<usize>,
    pub origin: View,
    pub until: u64,
}
impl IrPreview {
    pub fn dismiss(&mut self) {
        self.selected = None;
    }
    pub fn active(&self, now: u64) -> bool {
        self.selected.is_some() && now < self.until
    }
    pub fn press(&mut self, f: &Face, pages: &Pages, k: Key, now: u64, log: &mut Log) {
        let Some(i) = k.ir_slot() else { return };
        if !f.on_ring() || f.active_ring().ring[i] != k || f.active_ring().labels[i].is_empty() {
            return;
        }
        self.selected = Some(i);
        self.origin = f.view;
        self.until = now.saturating_add(3500);
        let catalog = match ring_button(f, pages, i) {
            Some(Button::Ir { source, .. }) => reference(source),
            _ => String::new(),
        };
        log.line(
            now,
            format!(
                "IR preview ({})  {}  /  No signal sent",
                HOME_SLOTS[i],
                if catalog.is_empty() {
                    "Private frame"
                } else {
                    &catalog
                }
            ),
        );
    }
    pub fn show(&self, f: &mut Face, now: u64) -> Option<usize> {
        let i = self.selected?;
        if !self.active(now) || f.view != self.origin || !f.notice.is_empty() {
            return None;
        }
        f.notice = format!("IR preview  /  {}", f.active_ring().labels[i]);
        Some(i)
    }
}
fn ring_button<'a>(f: &Face, pages: &'a Pages, i: usize) -> Option<&'a Button> {
    if f.view == View::Favorites {
        pages.favorites.get(&i)
    } else {
        Some(pages.button(i, f.home_scene.as_deref().unwrap_or("")))
    }
}
pub fn visible_buttons(f: &Face, pages: &Pages) -> (u32, u32) {
    if !f.on_ring() {
        return (0, 0);
    }
    let mut visible = 0;
    let mut overrides = 0;
    let row = f.home_scene.as_ref().and_then(|id| pages.by_scene.get(id));
    for i in 0..4 {
        if f.active_ring().ring[i].equipment_slot() == Some(i) {
            visible |= 1 << i;
        }
        if row.is_some_and(|r| r.ring.contains_key(&i)) {
            overrides |= 1 << i;
        }
    }
    (visible, overrides)
}
/// Resolve precisely the page and slot accepted by the dial controller.
pub fn selected_button<'a>(
    f: &Face,
    pages: &'a Pages,
    key: Key,
    scope: Scope,
) -> Option<&'a Button> {
    let i = key.equipment_slot()?;
    match scope {
        Scope::Home => pages.buttons.get(i),
        Scope::Favorite => pages.favorites.get(&i),
        Scope::Scene => pages.by_scene.get(f.home_scene.as_ref()?)?.ring.get(&i),
        Scope::Hidden => None,
    }
}

pub struct ButtonState<'a> {
    pub receiver: Option<&'a Receiver>,
    pub switches: &'a [Switch],
    pub seen: &'a State,
    pub can_switch: bool,
    pub can_light: bool,
}
/// The bindings and observations used for a single turn. Feedback is
/// sampled separately because dispatch can change it before redraw.
#[derive(Clone, Copy)]
pub struct RingState<'a> {
    state: &'a ButtonState<'a>,
    pages: &'a Pages,
    now: u64,
}

impl ButtonState<'_> {
    pub fn ring<'a>(&'a self, pages: &'a Pages, now: u64) -> RingState<'a> {
        RingState {
            state: self,
            pages,
            now,
        }
    }
}

#[derive(Clone, Copy)]
pub struct Feedback<'a> {
    pub links: &'a BTreeSet<String>,
    pub sending: bool,
    pub notice: &'a str,
}
impl<'a> Feedback<'a> {
    pub fn from_goals(g: &'a Manual, now: u64) -> Self {
        Self {
            links: &g.lights.linked,
            sending: g.lights.pending(),
            notice: if let Some(notice) = g.lights.notice(now) {
                notice
            } else if g.compression.until > now {
                &g.compression.notice
            } else {
                ""
            },
        }
    }
}
pub struct Selected {
    pub action: Equipment,
    pub slot: usize,
}
#[derive(Default)]
pub struct Buttons {
    picker: equipment::Compression,
    source: Option<ReceiverSource>,
}
impl Buttons {
    fn decide(&mut self, r: Option<&Receiver>, event: Event) -> equipment::List {
        let same = self
            .source
            .as_ref()
            .is_some_and(|s| r.is_some_and(|z| s.matches(z)));
        let (mut options, mut current) = (0, None);
        if let Some(r) = r.filter(|r| r.compression_block(None).is_none()) {
            for (i, &v) in Compression::ALL.iter().enumerate() {
                if r.compression_block(Some(v)).is_none() {
                    options |= 1 << i;
                }
                if r.signal.as_ref().is_some_and(|s| s.compression == Some(v)) {
                    current = Some(i as u8);
                }
            }
        }
        self.picker.update(event, same, options, current)
    }
    fn open(&mut self, f: &mut Face, r: &Receiver) {
        let list = self.decide(Some(r), Event::Open);
        if list.options == 0 {
            return;
        }
        self.source = Some(ReceiverSource::new(r));
        f.list_revision = f.list_revision.wrapping_add(1);
        let mut choices = Choices {
            title: "Compression".into(),
            current: list.current.map_or(-1, i32::from),
            previous: f.list,
            origin: if f.view == View::Favorites {
                View::Favorites
            } else {
                View::Home
            },
            ..Default::default()
        };
        for (i, &v) in Compression::ALL.iter().enumerate() {
            if list.options & (1 << i) == 0 {
                continue;
            }
            let name = v.label();
            choices.rows.push(Row {
                title: name.into(),
                id: name.into(),
                opens: true,
                ..Default::default()
            });
        }
        f.view = View::Choices;
        f.list = ListWindow {
            first: list.scroll.into(),
            ..ListWindow::new(choices.rows.len())
        };
        f.choices = choices;
    }
    fn selection(&mut self, f: &mut Face, k: Key, r: Option<&Receiver>) -> Option<Compression> {
        if k == Key::None {
            return None;
        }
        let event = if matches!(k, Key::Back | Key::CloseMenu) {
            Event::Close
        } else if let Some(row) = f.selected_row(k) {
            Event::Pick(row as u8)
        } else {
            Event::Refresh
        };
        let result = self.decide(r, event);
        if result.options == 0 {
            f.close_choices();
        }
        result.chosen.and_then(Compression::from_index)
    }
    fn blocked(
        command: &Equipment,
        state: &ButtonState<'_>,
        feedback: &Feedback<'_>,
        now: u64,
    ) -> (Option<&'static str>, usize) {
        let mut reason = None;
        let mut slot = 0;
        let facts = match command {
            Equipment::Lighting(target) => Binding::Lighting {
                linked: feedback.links.contains(target),
                online: state.can_light,
                busy: feedback.sending,
            },
            Equipment::Accessory { target, .. } => {
                let Some(i) = state.switches.iter().position(|s| &s.id == target) else {
                    return (Some("No link"), 0);
                };
                slot = i;
                Binding::Outlet {
                    assigned: state.can_switch,
                    guarded: state.switches[i].guarded,
                    known: state.seen.outlet(i).at(now) != Power::Unknown,
                }
            }
            cmd => {
                let level = if let Equipment::Compression(v) = cmd {
                    Some(*v)
                } else {
                    None
                };
                reason = state.receiver.and_then(|r| r.compression_block(level));
                Binding::Receiver {
                    present: state.receiver.is_some(),
                    blocked: reason.is_some(),
                }
            }
        };
        (
            match facts.availability() {
                Availability::Available => None,
                Availability::Sending => Some("Sending"),
                Availability::Offline => Some("Offline"),
                Availability::Missing => Some("No data"),
                Availability::Receiver => reason,
                Availability::Unlinked => Some("No link"),
            },
            slot,
        )
    }
    pub fn show(&mut self, f: &mut Face, ring: RingState<'_>, feedback: Feedback<'_>, live: bool) {
        let RingState { state, pages, now } = ring;
        if f.view == View::Choices {
            let list = self.decide(state.receiver, Event::Refresh);
            if list.options == 0 {
                f.close_choices();
            } else {
                f.choices.current = list.current.map_or(-1, i32::from);
            }
        }
        for i in 0..4 {
            f.equipment_block[i] = match ring_button(f, pages, i) {
                Some(Button::Device { command, .. }) => {
                    Self::blocked(command, state, &feedback, now).0
                }
                Some(Button::Handset { .. }) if !live => Some("No remote"),
                _ => None,
            };
        }
        if f.on_ring() && f.notice.is_empty() {
            f.notice.push_str(feedback.notice);
        }
    }
    pub fn resolve(
        &mut self,
        f: &mut Face,
        ring: RingState<'_>,
        k: Key,
        shortcut: Option<&Button>,
        feedback: Feedback<'_>,
        log: &mut Log,
    ) -> Option<Selected> {
        let RingState { state, pages, now } = ring;
        if f.view == View::Choices {
            return self.selection(f, k, state.receiver).map(|level| Selected {
                action: Equipment::Compression(level),
                slot: 0,
            });
        }
        let b = if let Some(b) = shortcut {
            b
        } else {
            let slot = k.equipment_slot()?;
            if !f.on_ring() || f.active_ring().ring[slot] != k {
                return None;
            }
            ring_button(f, pages, slot)?
        };
        let Button::Device { command, .. } = b else {
            return None;
        };
        let (reason, slot) = Self::blocked(command, state, &feedback, now);
        if let Some(reason) = reason {
            if shortcut.is_some() {
                log.line(
                    now,
                    format!("Shortcut unavailable. {} / {reason}", b.caption()),
                );
            }
            return None;
        }
        if *command == Equipment::Choose {
            self.open(f, state.receiver?);
            return None;
        }
        Some(Selected {
            action: command.clone(),
            slot,
        })
    }
}
