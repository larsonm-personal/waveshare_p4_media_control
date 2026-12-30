//! Saved zoom and pan belong to an exact handset image. Readers retain
//! immutable public data while the room switches profiles or moves an image.
use crate::prelude::*;
use puck_policy::bindings::Device;
use std::sync::Arc;

#[derive(Clone, Serialize)]
pub struct HandsetViews {
    roles: Vec<&'static str>,
    revision: String,
    views: Json,
}

impl Default for HandsetViews {
    fn default() -> Self {
        Self {
            roles: Vec::new(),
            revision: String::new(),
            views: Json::object(),
        }
    }
}

struct Image {
    key: String,
    digest: String,
}

#[derive(Default)]
pub struct Positions {
    images: [Option<Image>; Device::ALL.len()],
    published: Arc<HandsetViews>,
    history: Json,
    dirty: bool,
}

impl Positions {
    pub fn revision(&self) -> &str {
        &self.published.revision
    }

    pub fn revise(&mut self, revision: String) {
        Arc::make_mut(&mut self.published).revision = revision;
    }

    pub fn views(&self) -> &Json {
        &self.published.views
    }

    pub fn snapshot(&self) -> Arc<HandsetViews> {
        Arc::clone(&self.published)
    }

    pub fn load(&mut self, history: Json) {
        if !self.dirty {
            self.history = history;
        }
    }

    pub fn pending(&self) -> Option<&Json> {
        self.dirty.then_some(&self.history)
    }

    pub fn saved(&mut self) {
        self.dirty = false;
    }

    /// The storage key predates the Rust port. It uses the JSON spelling of
    /// the revision, including quotes for a string revision.
    pub fn install<'a>(&mut self, remotes: &Json, mut image: impl FnMut(&str) -> Option<&'a str>) {
        self.images = Default::default();
        let mut current = HandsetViews {
            revision: self.revision().to_owned(),
            ..Default::default()
        };
        for (role, profile) in remotes.fields() {
            let Some(device) = Device::from_role(role) else {
                continue;
            };
            let Some(digest) = image(role) else { continue };
            let key = format!(
                "{role}/{}@{}",
                profile["profile"].text(),
                profile["revision"]
            );
            let previous = &self.history[&key];
            if previous.as_object().is_some_and(|row| row.len() == 4)
                && previous["image"] == digest
                && valid_position(previous)
            {
                current.views[role] = json!({
                    "x":previous["x"],
                    "y":previous["y"],
                    "scale":previous["scale"]
                });
            }
            current.roles.push(device.role());
            self.images[device.index()] = Some(Image {
                key,
                digest: digest.to_owned(),
            });
        }
        self.published = Arc::new(current);
    }

    pub fn remember(&mut self, role: &str, view: &Json) -> Result<()> {
        const INVALID: &str = "Invalid remote, zoom or position";
        let device = Device::from_role(role).ok_or(INVALID)?;
        let image = self.images[device.index()].as_ref().ok_or(INVALID)?;
        if view.as_object().is_none_or(|row| row.len() != 3) || !valid_position(view) {
            return Err(INVALID.into());
        }
        if self.views()[role] != *view {
            Arc::make_mut(&mut self.published).views[role] = view.clone();
            let mut record = view.clone();
            record.set("image", image.digest.as_str());
            self.history.set(&image.key, record);
            self.dirty = true;
        }
        Ok(())
    }
}

fn valid_position(view: &Json) -> bool {
    let in_range = |name: &str, min: f64| {
        view[name]
            .as_f64()
            .is_some_and(|value| (min..=min + 1.0).contains(&value))
    };
    in_range("x", 0.) && in_range("y", 0.) && in_range("scale", 1.)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn viewers_share_unchanged_positions_and_keep_their_revision() {
        let mut positions = Positions::default();
        positions.revise("a".into());
        let remotes = json!({"tv":{"profile":"living","revision":"v1"},"absent":{}});
        positions.install(&remotes, |_| Some("image-a"));
        let empty = positions.snapshot();
        assert_eq!(
            json!(&*empty),
            json!({"revision":"a","views":{},"roles":["tv"]})
        );
        let moved = json!({"x":0,"y":1,"scale":1.5});
        positions.remember("tv", &moved).unwrap();
        let first = positions.snapshot();
        assert!(!Arc::ptr_eq(&first, &empty));
        assert_eq!(empty.views, json!({}));
        assert_eq!(first.views["tv"], moved);
        let key = r#"tv/living@"v1""#;
        assert_eq!(positions.pending().unwrap()[key]["image"], "image-a");
        positions.saved();
        positions.remember("tv", &moved).unwrap();
        assert!(positions.pending().is_none());
        assert!(Arc::ptr_eq(&first, &positions.snapshot()));
        positions.revise("b".into());
        assert_eq!(first.revision, "a");
        assert_eq!(positions.revision(), "b");
        assert_eq!(positions.views()["tv"], moved);
        positions.install(&json!({"shield":{}}), |_| Some("image-a"));
        assert!(positions.remember("tv", &moved).is_err());
        assert_eq!(first.views["tv"], moved);
        assert_eq!(positions.views(), &json!({}));
    }

    #[test]
    fn invalid_moves_and_unrelated_images_never_surface_in_the_viewer() {
        let mut positions = Positions::default();
        let remotes = json!({"tv":{"profile":"living","revision":3}});
        positions.install(&remotes, |_| Some("one"));
        let moved = json!({"x":0.5,"y":0,"scale":2});
        for bad in [
            json!({"x":0,"y":-1,"scale":1}),
            json!({"x":0,"y":0,"scale":2.01}),
            json!({"x":0,"y":0,"scale":1,"extra":true}),
            json!({"x":"0","y":0,"scale":1}),
        ] {
            assert!(positions.remember("tv", &bad).is_err());
        }
        assert!(positions.remember("unknown", &moved).is_err());
        assert!(positions.pending().is_none());
        positions.remember("tv", &moved).unwrap();
        positions.load(Json::object());
        positions.install(&remotes, |_| Some("two"));
        assert_eq!(positions.views(), &json!({}));
        positions.install(&remotes, |_| Some("one"));
        assert_eq!(positions.views()["tv"], moved);
        positions.saved();
        positions.load(json!({"tv/living@3":{"x":0,"y":1,"scale":1,"image":"one","extra":0}}));
        positions.install(&remotes, |_| Some("one"));
        assert_eq!(positions.views(), &json!({}));
    }
}
