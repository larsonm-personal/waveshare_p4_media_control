use super::*;
use crate::{live::show_pages, prelude::*};
use avr_control::owned::Reading;
use puck_config::{Config, Installed, Pages};
use puck_dial::model::*;
use puck_policy::documents::preview::{Job, schedule};
use puck_room::{ButtonState, Buttons, Feedback, State};
use std::{collections::BTreeSet, sync::Arc};

pub fn vectors(f: &Face, fonts: &dyn Fonts) -> Result<Json> {
    let mut renderer = PreviewRenderer::new(fonts);
    let frame = renderer.render(f, || ()).map_err(|_| "Invalid frame")?;
    serde_json::to_value(commands::Commands(frame)).map_err(|_| "Missing frame".into())
}

pub struct Preview<'a> {
    pub actions: &'a Pages,
    pub state: ButtonState<'a>,
    pub feedback: Feedback<'a>,
    pub now: u64,
    pub live: bool,
}

impl Preview<'_> {
    /// An OTA editor can preview a whole candidate configuration without
    /// changing the original snapshot shared by subsequent requests.
    pub fn configuration<G>(
        &self,
        current: &Face,
        config: &Config,
        fonts: &dyn Fonts,
        lock: impl FnMut() -> G,
    ) -> Result<PreviewBody> {
        let mut face = Box::new(current.clone());
        face.close_choices();
        face.overlay = None;
        face.settings = config.policy;
        face.refresh_time();
        face.pages = config.pages.bindings.clone();
        let initial = &config.targets[config.initial];
        let confirmed = current.scene_tiles.iter().any(|v| v.selected);
        for (i, tile) in face.scene_tiles.iter_mut().enumerate() {
            *tile = config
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
        self.render(face, fonts, lock)
    }

    fn select(&self, face: &mut Face, job: Job<'_>, buttons: &mut Buttons) {
        match job {
            Job::Home(_) | Job::Favorites => {
                if let Job::Home(id) = job {
                    face.view = View::Home;
                    self.actions.install(face, id);
                } else {
                    face.view = View::Favorites;
                }
                buttons.show(
                    face,
                    self.state.ring(self.actions, self.now),
                    self.feedback,
                    self.live,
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
                face.pages = Arc::clone(&self.actions.bindings);
                let mut overlay = Overlay {
                    installed: face.handsets,
                    ..Default::default()
                };
                if job == Job::Viewer {
                    overlay.feedback = "Feedback".into();
                    overlay.title = "Remote".into();
                    overlay.scale = "1x".into();
                    overlay.bounds.1 = face.pages.layout.handset.window_height();
                    overlay.max_y = overlay.bounds.1;
                }
                face.overlay = Some(overlay);
            }
        }
    }

    fn render<G>(
        &self,
        mut face: Box<Face>,
        fonts: &dyn Fonts,
        mut lock: impl FnMut() -> G,
    ) -> Result<PreviewBody> {
        face.sync_settings();
        let jobs = schedule(
            self.actions.by_scene.keys().map(String::as_str),
            face.list.count,
            self.live,
        )
        .ok_or("Invalid preview")?;
        let mut renderer = PreviewRenderer::new(fonts);
        let mut buttons = Buttons::default();
        let mut result = response::PreviewPages::default();

        for job in jobs {
            self.select(&mut face, job, &mut buttons);
            let frame = renderer
                .render(&face, &mut lock)
                .map_err(|_| "Preview unavailable")?;
            result.add(job.title(), frame)?;
        }
        result.finish()
    }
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
    pub fn evaluate<G>(
        mut self,
        current: &Installed,
        text: &str,
        generation: u64,
        fonts: &dyn Fonts,
        lock: impl FnMut() -> G,
    ) -> Result<PreviewBody> {
        let draft = current.preview_pages(text, generation, generation)?;
        self.face.close_choices();
        show_pages(&mut self.face, &draft);
        self.face.notice.clear();
        self.draw(&current.model, Some(&draft), fonts, lock)
    }

    /// Use the same current feedback as the page editor while rendering
    /// every page and scene against the proposed display and bindings.
    pub fn configuration<G>(
        self,
        config: &Config,
        fonts: &dyn Fonts,
        lock: impl FnMut() -> G,
    ) -> Result<PreviewBody> {
        self.draw(config, None, fonts, lock)
    }

    fn draw<G>(
        self,
        config: &Config,
        pages: Option<&Pages>,
        fonts: &dyn Fonts,
        lock: impl FnMut() -> G,
    ) -> Result<PreviewBody> {
        let state = ButtonState {
            receiver: self.receiver.as_deref(),
            switches: config.switches(),
            seen: &self.outlets,
            can_switch: !self.outlets.switches.is_empty(),
            can_light: true,
        };
        let preview = Preview {
            actions: pages.unwrap_or(&config.pages),
            state,
            feedback: Feedback {
                links: &self.lights,
                sending: false,
                notice: "",
            },
            now: self.sampled,
            live: true,
        };
        if pages.is_some() {
            preview.render(self.face, fonts, lock)
        } else {
            preview.configuration(&self.face, config, fonts, lock)
        }
    }
}
