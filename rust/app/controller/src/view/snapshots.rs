//! Snapshot the current controls and picture on the dial owner. Projection
//! and destruction of replaced pictures happen on the web task. A cached
//! picture never owns a session, controls, permission or handset positions.
use super::{DialBody, EncodedCommands, History, PreviewBody};
use crate::{live, prelude::*};
use puck_panel::ViewerFrame;
use puck_policy::room::View;
use std::sync::{Arc, OnceLock};

pub enum Payload {
    Unchanged,
    Data(Json),
    Pages(PreviewBody),
    Dial(DialBody),
}

struct Picture {
    revision: u64,
    frame: Arc<ViewerFrame>,
    encoded: OnceLock<EncodedCommands>,
}

enum Page {
    Dashboard(Json),
    Dial {
        view: View,
        controls: Arc<Json>,
        handsets: Arc<live::HandsetViews>,
        pairing: bool,
    },
}

enum Pending {
    Unchanged,
    Data(Json),
    Deferred(Box<dyn FnOnce() -> Json + Send>),
    Frame {
        data: Page,
        picture: Arc<Picture>,
        previous: Option<Arc<Picture>>,
    },
}

/// An immutable reply, ready to leave the controller's task.
pub struct Reply(Pending);

impl Reply {
    pub(super) fn history(records: History) -> Self {
        Self::deferred(move || records.project())
    }

    pub fn deferred(project: impl FnOnce() -> Json + Send + 'static) -> Self {
        Self(Pending::Deferred(Box::new(project)))
    }

    pub fn finish(self) -> Result<Payload> {
        self.finish_with(EncodedCommands::new)
    }

    /// The optional instrumentation around encoding should count only
    /// the first reader, even if two requests refer to the same picture.
    pub fn finish_with(
        self,
        encode: impl FnOnce(&ViewerFrame) -> EncodedCommands,
    ) -> Result<Payload> {
        match self.0 {
            Pending::Unchanged => Ok(Payload::Unchanged),
            Pending::Data(data) => Ok(Payload::Data(data)),
            Pending::Deferred(project) => Ok(Payload::Data(project())),
            Pending::Frame {
                data,
                picture,
                previous,
            } => {
                drop(previous);
                let commands = picture.encoded.get_or_init(|| encode(&picture.frame));
                let body = match data {
                    Page::Dashboard(data) => commands.response(data)?,
                    Page::Dial {
                        view,
                        controls,
                        handsets,
                        pairing,
                    } => commands.dial(&controls, view, handsets.as_ref(), pairing)?,
                };
                Ok(Payload::Dial(body))
            }
        }
    }
}

#[derive(Default)]
pub struct Snapshots {
    prepared: Option<Arc<Picture>>,
    controls: Option<Arc<Json>>,
}

impl Snapshots {
    /// Controls, the scene clock and key receipts can change without repainting.
    pub fn invalidate_controls(&mut self) {
        self.controls = None;
    }

    fn controls(&mut self, frame: &live::Publication) -> &Arc<Json> {
        self.controls.get_or_insert_with(|| {
            let mut header = Json::object();
            frame.write(&mut header, true);
            Arc::new(header)
        })
    }

    pub fn public_frame(&mut self, frame: &live::Publication, view: View) -> Json {
        let mut header = self.controls(frame).as_ref().clone();
        header.set("version", view.controls.to_string());
        header.set("serial", view.serial);
        header
    }

    pub fn dial(
        &mut self,
        frame: &live::Publication,
        view: View,
        seen: Option<u64>,
        pairing: bool,
        handsets: impl FnOnce() -> Arc<live::HandsetViews>,
        capture: impl FnOnce() -> Option<Arc<ViewerFrame>>,
    ) -> Result<Reply> {
        if seen == Some(view.serial) {
            return Ok(Reply(Pending::Unchanged));
        }
        let page = Page::Dial {
            view,
            controls: Arc::clone(self.controls(frame)),
            handsets: handsets(),
            pairing,
        };
        self.picture(view.picture, page, capture)
    }

    /// Only a full dashboard needs a picture. Input acknowledgements
    /// include control versions but do not include a paint revision.
    pub fn response(
        &mut self,
        data: Json,
        view: View,
        capture: impl FnOnce() -> Option<Arc<ViewerFrame>>,
    ) -> Result<Reply> {
        let dial = &data["dial"];
        if !dial.contains("paint") {
            return Ok(Reply(Pending::Data(data)));
        }
        if dial["paint"].as_u64() != Some(view.picture)
            || dial["serial"].as_u64() != Some(view.serial)
        {
            return Err("No current dial".into());
        }
        self.picture(view.picture, Page::Dashboard(data), capture)
    }

    fn picture(
        &mut self,
        revision: u64,
        data: Page,
        capture: impl FnOnce() -> Option<Arc<ViewerFrame>>,
    ) -> Result<Reply> {
        if let Some(cached) = &self.prepared
            && cached.revision == revision
        {
            return Ok(Reply(Pending::Frame {
                data,
                picture: Arc::clone(cached),
                previous: None,
            }));
        }
        let frame = capture().ok_or("No current picture.")?;
        let picture = Arc::new(Picture {
            revision,
            frame,
            encoded: OnceLock::new(),
        });
        let previous = self.prepared.replace(Arc::clone(&picture));
        Ok(Reply(Pending::Frame {
            data,
            picture,
            previous,
        }))
    }
}
