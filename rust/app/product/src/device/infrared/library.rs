//! Only a confirmed change crosses the storage boundary. Positions are
//! local to a numbered view. Persistent references never use a list index.
use super::*;
use puck_profiles::infrared::{Button, Edit, Evidence, Frame};

pub(super) struct Review {
    pub title: &'static str,
    pub path: String,
    pub change: Pending,
}

impl Session {
    pub(super) fn source(&self) -> &'static str {
        match self.sample {
            Sample::Shared => "Practice",
            Sample::Demo => "Luma",
            Sample::Unknown => "Unknown",
            Sample::Absent => "No catalog",
            Sample::Crowded => "Many ties",
        }
    }

    pub(super) fn button(&self, i: usize) -> &Button {
        &self.library.as_ref().expect("loaded library").buttons()[i]
    }

    pub(super) fn path(&self, i: usize) -> String {
        let b = self.button(i);
        format!("{} / {}", b.remote, b.name)
    }

    pub(super) fn test_impact(&self, i: usize, target: Target) -> usize {
        let library = self.library.as_ref().expect("loaded library");
        library.test_impact(self.button(i), target, &self.bindings)
    }

    pub(super) fn library_view(&self, i: usize) -> View {
        let library = match &self.library {
            Ok(library) => library,
            Err(reason) => return View::new("Private buttons", *reason, "End and reopen to check"),
        };
        let n = library.buttons().len();
        if n == 0 {
            return View::new(
                "Private buttons",
                "No saved buttons",
                "Start with Learn one",
            );
        }
        let state = match self.button(i).evidence {
            Evidence::Candidate => "Practice / Candidate".to_owned(),
            Evidence::Superseded { target, .. } => {
                format!("{} Info / Retest required", target.label())
            }
            Evidence::Tested { target, result, .. } => {
                let result = match result {
                    Observation::Worked => "Worked",
                    Observation::WrongEffect => "Wrong effect",
                    Observation::NoEffect => "No effect",
                    Observation::Unknown => "Unknown",
                };
                format!("{} Info / {result}", target.label())
            }
        };
        let mut view = View::new(format!("Button {} of {n}", i + 1), self.path(i), state);
        view.add("Test", Action::Go(Page::Appliance(i)));
        view.add("Edit", Action::Go(Page::Manage(i)));
        if n > 1 {
            view.add("Next", Action::Show(Page::Library((i + 1) % n)));
        }
        view
    }

    fn names(&self, index: Option<usize>) -> (&str, &str) {
        if let Some(i) = index {
            let b = self.button(i);
            (&b.remote, &b.name)
        } else {
            (self.source(), "Info")
        }
    }

    pub(super) fn name_view(&self, index: Option<usize>) -> View {
        let (remote, button) = self.names(index);
        let title = if index.is_some() {
            "Rename button"
        } else {
            "Save candidate"
        };
        let mut view = View::new(
            title,
            format!("{remote} / {button}"),
            "Use Webmin to edit names",
        );
        view.names = Some([remote.into(), button.into()]);
        view.add("Review", Action::Review);
        view
    }

    pub(super) fn prepare(
        &self,
        action: Action,
        names: Option<(&str, &str)>,
    ) -> Result<Review, &'static str> {
        let (title, path, edit) = match action {
            Action::Review => {
                let Page::Name(index) = self.page else {
                    unreachable!()
                };
                let (remote, name) = names.unwrap_or_else(|| self.names(index));
                let edit = if let Some(i) = index {
                    Edit::Rename(self.button(i).reference, remote.into(), name.into())
                } else {
                    let press = self.batch.records()[0].capture();
                    Edit::Add(
                        remote.into(),
                        name.into(),
                        Frame::practice(self.source(), press)?,
                    )
                };
                let title = if index.is_some() {
                    "Rename to?"
                } else {
                    "Save candidate?"
                };
                (title, format!("{remote} / {name}"), edit)
            }
            Action::Delete(i) => (
                "Delete button?",
                self.path(i),
                Edit::Delete(self.button(i).reference),
            ),
            Action::Replace(i) => {
                let frame = Frame::practice(self.source(), self.batch.records()[0].capture())?;
                (
                    "Replace frame?",
                    self.path(i),
                    Edit::Replace(self.button(i).reference, frame),
                )
            }
            _ => unreachable!(),
        };
        let change = self
            .library
            .as_ref()
            .map_err(|e| *e)?
            .prepare(edit, &self.bindings)?;
        Ok(Review {
            title,
            path,
            change,
        })
    }
}
