//! Export the installed pages and build the editor choice lists.
use super::*;
use puck_policy::documents as doc;

impl Pages {
    pub fn write(&self) -> Json {
        let b = &self.bindings;
        let mut out = Json::object();
        for field in doc::FIELDS {
            let index = field.index;
            out[field.page][field.name] = if field.tile() && !self.tile_ids[index].is_empty() {
                scene_action(&self.tile_ids[index])
            } else if field.ring() && !matches!(self.buttons[index], Button::Key(_)) {
                self.buttons[index].write()
            } else {
                write_key(field.key(b))
            };
        }
        for (slot, name) in HOME_SLOTS.into_iter().enumerate() {
            out["favorites"][name] = self
                .favorites
                .get(&slot)
                .map_or_else(|| write_key(b.favorites.ring[slot]), Button::write);
        }
        for (name, keys) in [
            ("rows", b.settings.rows.as_slice()),
            ("sections", b.settings.sections.as_slice()),
        ] {
            out["settings"][name] = Json::Array(
                keys.iter()
                    .filter(|&&k| k != Key::None)
                    .copied()
                    .map(write_key)
                    .collect(),
            );
        }
        out["keypad"]["keyboard"] = keyboard_mode(b.follow_player).into();
        let mut menus = Vec::with_capacity(b.menus.len());
        for (i, menu) in b.menus.iter().enumerate() {
            let mut entry = json!({
                "source": MENU_NAMES[i],
                "row": if menu.select { "menu.select" } else { "none" },
                "back": if menu.back == Key::Back { "menu.back" } else { "menu.close" },
            });
            entry["list"] = write_list(&b.layout.menus[i]);
            menus.push(entry);
        }
        out["menus"] = Json::Array(menus);
        out["playback"]["buttons"] = Json::array();
        for (id, edits) in &self.by_scene {
            let mut row = Json::object();
            for (&slot, button) in &edits.ring {
                row[HOME_SLOTS[slot]] = button.write();
            }
            if let Some(key) = edits.center {
                row["center"] = write_key(key);
            }
            if let Some(key) = edits.full_remote {
                row["full_remote"] = write_key(key);
            }
            out["home"]["by_scene"][id] = row;
        }
        regions(&mut out, b);
        doc::visit(&b.layout, |page, group, name, field| {
            out[page][group][name] = match field {
                doc::ContentField::Readout(At(_, _, 0)) => false.into(),
                doc::ContentField::Readout(At(x, y, w)) => json!([x, y, w]),
                doc::ContentField::Caption(s) => s.into(),
            };
        });
        for (i, name) in HANDSET_ROLES.into_iter().enumerate() {
            let role = &b.layout.handsets.roles[i];
            out["handsets"]["roles"][name] = json!({"label":role.label,"icon":role.icon});
        }
        let settings = &b.layout.settings;
        out["settings"]["list"] = write_list(&settings.list);
        out["settings"]["screen_seconds"] = json!(settings.screen_seconds);
        out["settings"]["sleep_minutes"] = json!(settings.sleep_minutes);
        out["shortcuts"] = shortcuts(&self.shortcuts);
        out
    }
}
pub fn keyboard_mode(follow: bool) -> &'static str {
    if follow { "follow player" } else { "off" }
}
pub fn choices(ids: &[&str], home_actions: &[Json]) -> Json {
    let mut out = Json::object();
    for field in doc::FIELDS {
        let mut choices = field
            .choices
            .iter()
            .copied()
            .map(write_key)
            .collect::<Vec<_>>();
        if field.ring() || field.tile() {
            choices.extend(ids.iter().map(|id| scene_action(id)));
        }
        if field.ring() {
            choices.extend(
                avr_control::Compression::ALL
                    .iter()
                    .map(|&level| Equipment::Compression(level).write()),
            );
            choices.push(Equipment::Choose.write());
            if field.page == "home" {
                choices.extend_from_slice(home_actions);
            }
        }
        out[field.page][field.name] = Json::Array(choices);
    }
    for (name, keys) in [("rows", doc::ROWS), ("sections", doc::SECTIONS)] {
        out["settings"][name] = Json::Array(keys.iter().copied().map(write_key).collect());
    }
    out["keypad"]["keyboard"] = json!(["follow player", "off"]);
    out["menus"] =
        json!({"source":MENU_NAMES,"row":["menu.select","none"],"back":["menu.back","menu.close"]});
    out["playback"]["buttons"] = Json::array();
    out
}
fn write_bar(Rect(x, y, w, h): Rect) -> Json {
    json!({"center":[x,y],"size":[w,h]})
}
fn write_list(layout: &ListLayout) -> Json {
    let g = layout.geometry;
    let mut list = json!({
        "y": g.y, "width": g.width, "height": g.height,
        "title": layout.title, "exit_label": layout.exit_label,
    });
    list["exit"] = write_bar(g.exit);
    list
}
fn regions(out: &mut Json, b: &Bindings) {
    let mut ring = |page: &str, r: RingRegions, names: [&str; 4]| {
        let mut regions = json!({"center":{"radius":r.center}});
        for (name, Sector(i, o, a, b)) in names.into_iter().zip(r.sectors) {
            if !name.is_empty() {
                regions[name] = json!({"radius":[i,o],"angle":[a,b]});
            }
        }
        out[page]["regions"] = regions;
    };
    ring("home", b.home.regions, HOME_SLOTS);
    ring("favorites", b.favorites.regions, HOME_SLOTS);
    ring("scenes", b.scenes.regions, TILE_SLOTS);
    ring("handsets", b.handsets.regions, TILE_SLOTS);
    ring("receiver", b.receiver.regions, HOME_SLOTS);
    ring("remote", b.remote.regions, HOME_SLOTS);
    ring("step", b.step.regions, ["top", "", "bottom", ""]);
    let v = &b.layout.handset;
    for (page, name, bar) in [
        ("home", "full_remote", b.remote_button),
        ("scenes", "top", b.scenes.top_bar),
        ("scenes", "bottom", b.scenes.bottom_bar),
        ("observer", "bottom", b.observer.bar),
        ("network", "back", b.network.bar),
        ("keypad", "done", b.keypad.regions.done),
        ("keypad", "transport", b.keypad.regions.transport),
        ("handset", "left", v.left),
        ("handset", "right", v.right),
        ("handset", "feedback", v.feedback),
        ("handset", "track", v.track),
    ] {
        out[page]["regions"][name] = write_bar(bar);
    }
    out["handset"]["regions"]["header_height"] = v.header_height.into();
    for (name, Circle(x, y, r)) in KEYPAD_SLOTS.into_iter().zip(b.keypad.regions.circles) {
        out["keypad"]["regions"][name] = json!({"center":[x,y],"radius":r});
    }
}
