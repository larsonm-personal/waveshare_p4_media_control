use super::*;
use crate::{
    config::{Config, Installed, Pages},
    live::show_pages,
    prelude::*,
    room::{ButtonState, Buttons, Feedback, State},
};
use media_clients::denon::Reading;
use puck_policy::{
    documents::preview::{Job, schedule},
    model::*,
};
use std::sync::Arc;

pub fn vectors(f: &Face, fonts: &dyn Fonts) -> Result<Json> {
    let mut view = Box::<Presenter>::default();
    view.record(f, None, fonts).map_err(|_| "Invalid frame")?;
    view.prepare_viewer(fonts);
    commands(&view).map_err(|_| "Missing frame".into())
}
pub struct Preview<'a> {
    pub actions: &'a Pages,
    pub state: ButtonState<'a>,
    pub feedback: Feedback<'a>,
    pub now: u64,
    pub live: bool,
}
pub fn preview_commands(
    current: &Face,
    preview: &Preview<'_>,
    draft: Option<&Config>,
    mut measure: impl FnMut(&mut dyn FnMut(&dyn Fonts)),
) -> Result<Json> {
    let mut face = Box::new(current.clone());
    face.close_choices();
    face.overlay = None;
    if let Some(c) = draft {
        face.settings = c.policy;
        face.refresh_time();
        face.pages = c.pages.bindings.clone();
        let initial = &c.targets[c.initial];
        let confirmed = current.scene_tiles.iter().any(|v| v.selected);
        for (i, tile) in face.scene_tiles.iter_mut().enumerate() {
            *tile = c
                .targets
                .get(i + 1)
                .map_or_else(SceneTile::default, |t| SceneTile {
                    label: t.label.clone(),
                    icon: t.playback,
                    selected: confirmed && initial.id == t.id,
                });
        }
        if !face.preset.is_empty() {
            face.preset.clone_from(&initial.label);
        }
    }
    face.sync_settings();
    let jobs = schedule(
        preview.actions.by_scene.keys().map(String::as_str),
        face.list.count,
        preview.live,
    )
    .ok_or("Invalid preview")?;
    let mut view = Box::<Presenter>::default();
    let mut buttons = Buttons::default();
    let mut result = Json::object();
    for job in jobs {
        match job {
            Job::Home(_) | Job::Favorites => {
                if let Job::Home(id) = job {
                    face.view = View::Home;
                    preview.actions.install(&mut face, id);
                } else {
                    face.view = View::Favorites;
                }
                buttons.show(
                    &mut face,
                    preview.state.ring(preview.actions, preview.now),
                    preview.feedback,
                    preview.live,
                );
            }
            Job::Scenes => face.view = View::Scenes,
            Job::Keypad => face.view = View::Keypad,
            Job::Settings(row) => {
                face.view = View::Settings;
                face.list.first = row;
                face.list.offset = 0;
            }
            Job::Network => {
                face.network.get_or_insert_with(Default::default);
                face.view = View::Network;
            }
            Job::Handsets | Job::Viewer => {
                let mut overlay = Overlay {
                    installed: current.handsets,
                    ..Default::default()
                };
                if job == Job::Viewer {
                    overlay.feedback = "Feedback".into();
                    overlay.title = "Remote".into();
                    overlay.scale = "1x".into();
                    overlay.bounds.1 = current.pages.layout.handset.window_height();
                    overlay.max_y = overlay.bounds.1;
                }
                let (f, old) = (&mut face, current);
                **f = old.clone();
                f.overlay = Some(overlay);
            }
        }
        let mut ok = false;
        measure(&mut |fonts| {
            if view.record(&face, None, fonts).is_ok() {
                view.prepare_viewer(fonts);
                ok = true;
            }
        });
        if !ok {
            return Err("Preview unavailable".into());
        }
        let group = &mut result[job.title()];
        if group.is_null() {
            *group = Json::array();
        }
        group
            .as_array_mut()
            .unwrap()
            .push(commands(&view).map_err(|_| "Missing preview frame")?);
    }
    Ok(result)
}
/// An isolated copy of display and public feedback. Never borrow the
/// transport, contact queue or a mutable asset through the preview.
pub struct PageDraft {
    face: Box<Face>,
    receiver: Option<Arc<Reading>>,
    outlets: State,
    sampled: u64,
    lights: BTreeSet<String>,
}
impl PageDraft {
    pub fn new(dial: &crate::live::Dial) -> Self {
        let mut face = dial.face.clone();
        face.overlay = None;
        Self {
            face,
            receiver: dial.players.receiver.clone(),
            outlets: dial.outlets.clone(),
            sampled: dial.sampled,
            lights: dial.direct.linked.clone(),
        }
    }
    pub fn evaluate(
        &self,
        current: &Installed,
        text: &str,
        generation: u64,
        measure: impl FnMut(&mut dyn FnMut(&dyn Fonts)),
    ) -> Result<Json> {
        let draft = current.preview_pages(text, generation, generation)?;
        let mut f = self.face.clone();
        f.close_choices();
        show_pages(&mut f, &draft);
        f.notice.clear();
        let state = ButtonState {
            receiver: self.receiver.as_deref(),
            switches: current.model.switches(),
            seen: &self.outlets,
            can_switch: !self.outlets.switches.is_empty(),
            can_light: true,
        };
        let preview = Preview {
            actions: &draft,
            state,
            feedback: Feedback {
                links: &self.lights,
                sending: false,
                notice: "",
            },
            now: self.sampled,
            live: true,
        };
        preview_commands(&f, &preview, None, measure)
    }
}
