//! Scene editor navigation. The draft survives returning to the switch
//! menu. Its review rows are only rebuilt when the user asks for them.
use super::{Draft, Picker, local, opened, window};
use crate::{
    config::{Config, SceneTarget, roles::Phase},
    prelude::Json,
};
use puck_policy::model::{Face, Key, Menu, Row};

pub type SaveDraft = Box<dyn FnMut(&Json) -> Saved>;
#[derive(Default, PartialEq, Eq, Copy, Clone)]
pub enum Saved {
    #[default]
    Ready,
    Saved,
    Exported,
    Failed,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Page {
    #[default]
    Closed,
    Sources,
    Edit,
    Groups(Phase),
    Review,
    Discard,
}
#[derive(Default)]
pub(super) struct Editor {
    page: Page,
    draft: Option<Draft>,
    pub(super) save: Option<SaveDraft>,
    saved: Saved,
    sources: Vec<usize>,
    summary: Vec<Row>,
    groups: usize,
    first: i32,
}
impl Editor {
    pub(super) fn new(cfg: &Config, save: Option<SaveDraft>) -> Self {
        let sources = cfg
            .targets
            .iter()
            .enumerate()
            .skip(1)
            .filter_map(|(i, _)| {
                (!cfg.plan.groups.is_empty() && cfg.draft_source(i).is_some()).then_some(i)
            })
            .collect();
        Self {
            save,
            sources,
            groups: cfg.plan.groups.len(),
            ..Default::default()
        }
    }
    pub(super) fn active(&self) -> bool {
        self.page != Page::Closed
    }
    pub(super) fn enabled(&self) -> bool {
        !self.sources.is_empty()
    }
    pub(super) fn open(&mut self, face: &mut Face) {
        let page = if self.draft.is_some() {
            Page::Edit
        } else {
            Page::Sources
        };
        self.go(face, page, 0);
    }
    pub(super) fn close(&mut self) {
        self.page = Page::Closed;
    }

    pub(super) fn shortcut(&self) -> Row {
        if let Some(draft) = &self.draft {
            Row::new("Resume draft", &draft.label, true)
        } else {
            Row::new("New scene", "Use a receiver preset", true)
        }
    }
    fn go(&mut self, f: &mut Face, page: Page, first: i32) {
        self.page = page;
        let n = match page {
            Page::Closed => return,
            Page::Sources => self.sources.len(),
            Page::Edit => 4,
            Page::Groups(_) => self.groups,
            Page::Review => self.summary.len() + 2 + usize::from(self.save.is_some()),
            Page::Discard => 2,
        };
        f.list = window(first, n);
    }
    fn review(&mut self, cfg: &Config, picker: &Picker) -> Option<()> {
        self.summary.clear();
        let t = self.draft.as_ref()?.target(cfg)?;
        for (phase, tasks) in [
            ("Before", t.switches.before),
            ("After route", t.switches.after_route),
        ] {
            for t in tasks {
                self.summary.push(Row::new(
                    format!(
                        "{}  /  {}",
                        cfg.switches()[t.slot].label,
                        picker.status(cfg, t.slot)
                    ),
                    format!(
                        "{phase}  /  {}  /  {}",
                        if t.on { "On" } else { "Off" },
                        if t.required { "Required" } else { "Optional" }
                    ),
                    false,
                ));
            }
        }
        if self.summary.is_empty() {
            self.summary.push(Row::new(
                "No switch actions",
                "Receiver guard still applies",
                false,
            ));
        }
        Some(())
    }
    pub(super) fn show(&self, f: &mut Face, cfg: &Config) {
        use Page::*;
        let m = &mut f.menu;
        *m = Menu::default();
        m.title = match self.page {
            Closed => return,
            Sources => "Choose source",
            Edit => "Scene draft",
            Groups(Phase::Before) => "Before",
            Groups(Phase::AfterRoute) => "After route",
            Review => "Review draft",
            Discard => "Discard draft?",
        }
        .into();
        if self.page == Sources {
            for (row, &index) in m
                .rows
                .iter_mut()
                .zip(self.sources.iter().skip(f.list.first as usize))
            {
                *row = Row::new(&cfg.targets[index].label, "Copy route and audio", true);
            }
            return;
        }
        let Some(d) = &self.draft else { return };
        let source = &cfg.targets[d.source].label;
        for (i, row) in m.rows.iter_mut().enumerate() {
            let n = f.list.first as usize + i;
            if n >= f.list.count as usize {
                break;
            }
            *row = match self.page {
                Edit => match n {
                    0 => Row::new("Source", source, true),
                    1 => Row::new("Before", d.selected(cfg, Phase::Before), true),
                    2 => Row::new("After route", d.selected(cfg, Phase::AfterRoute), true),
                    _ => Row::new("Review draft", "Check switches and try", true),
                },
                Groups(phase) => d.option(cfg, phase, n),
                Review if n == 0 => Row::new("Try draft", format!("Simulate {source}"), true),
                Review if n == 1 && self.save.is_some() => match self.saved {
                    Saved::Saved => Row::new("Draft saved", "scene-draft.local.json", false),
                    Saved::Exported => Row::new("Draft ready", "Download in monitor", false),
                    _ => local(
                        if self.saved == Saved::Failed {
                            "Save failed. Retry"
                        } else {
                            "Save draft JSON"
                        },
                        "Replace last export",
                    ),
                },
                Review if n + 1 == f.list.count as usize => {
                    Row::new("Discard draft", "Start over next time", true)
                }
                Review => self.summary[n - 1 - usize::from(self.save.is_some())].clone(),
                Discard if n == 0 => Row::new(&d.label, "Clear this session's edits", false),
                Discard => local("Confirm discard", "Saved files stay intact"),
                Closed | Sources => return,
            };
        }
    }
    pub(super) fn press(
        &mut self,
        f: &mut Face,
        cfg: &Config,
        picker: &Picker,
        key: Key,
    ) -> Option<SceneTarget> {
        use Page::*;
        if key == Key::Back {
            if self.page == Edit || self.draft.is_none() {
                self.page = Closed;
            } else if self.page == Discard {
                self.go(f, Review, self.first);
            } else {
                self.go(f, Edit, 0);
            }
            return None;
        }
        let row = opened(f, key)?;
        let index = f.list.first as usize + row;
        match self.page {
            Sources => {
                let source = *self.sources.get(index)?;
                if let Some(draft) = &mut self.draft {
                    if !draft.choose(cfg, source) {
                        return None;
                    }
                } else {
                    self.draft = Some(Draft::new(cfg, source)?);
                }
                self.saved = Saved::Ready;
                self.go(f, Edit, 0);
            }
            Edit => {
                let pages = [
                    Sources,
                    Groups(Phase::Before),
                    Groups(Phase::AfterRoute),
                    Review,
                ];
                let page = *pages.get(index)?;
                if page == Review {
                    self.review(cfg, picker)?;
                }
                self.go(f, page, 0);
            }
            Groups(phase) => {
                if self.draft.as_mut()?.toggle(cfg, phase, index) {
                    self.saved = Saved::Ready;
                }
            }
            Review if index == 0 => return self.draft.as_ref()?.target(cfg),
            Review if index == 1 && self.save.is_some() => {
                let save = self.save.as_mut()?;
                self.saved = match self.draft.as_ref()?.json(cfg) {
                    Some(scene) => save(&scene),
                    None => Saved::Failed,
                };
            }
            Review => {
                self.first = f.list.first;
                self.go(f, Discard, 0);
            }
            Discard => {
                self.draft = None;
                self.summary.clear();
                self.page = Closed;
            }
            Closed => {}
        }
        None
    }
}
