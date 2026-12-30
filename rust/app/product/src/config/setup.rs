//! Setup actions and captions are fixed by the factory definitions.
//! Imports can move a button only within its original safe area.
use super::{validation::with_value, wheel::remove};
use crate::prelude::*;
use puck_policy::documents::setup as rules;
pub use rules::Rect;
use std::sync::OnceLock;

mod kinds;
pub use kinds::{Action, Id};
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Button {
    pub action: Action,
    pub label: &'static str,
    pub rect: Rect,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    pub id: Id,
    pub name: &'static str,
    pub live: &'static str,
    pub example: &'static str,
    pub top: i32,
    pub bottom: i32,
    pub buttons: Vec<Button>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout(pub Vec<Page>);
impl std::ops::Index<Id> for Layout {
    type Output = Page;
    fn index(&self, id: Id) -> &Page {
        &self.0[id as usize]
    }
}
impl std::ops::IndexMut<Id> for Layout {
    fn index_mut(&mut self, id: Id) -> &mut Page {
        &mut self.0[id as usize]
    }
}
pub fn factory() -> &'static Layout {
    static LAYOUT: OnceLock<Layout> = OnceLock::new();
    LAYOUT.get_or_init(|| include!(concat!(env!("OUT_DIR"), "/setup.rs")))
}

impl Page {
    fn approved(&self) -> impl Iterator<Item = rules::Button<'_>> {
        self.buttons.iter().map(|b| rules::Button {
            key: b.action.key(),
            caption: b.label,
            bounds: b.rect,
            page: self.id as u32,
            top: self.top,
            bottom: self.bottom,
            guard: self.id.guard(b.action),
        })
    }
    pub fn document(&self) -> Json {
        Json::Array(self.buttons.iter().map(|b|json!({"action":b.action,"label":b.label,"center":[b.rect.x,b.rect.y],"size":[b.rect.width,b.rect.height]})).collect())
    }
    pub fn render(&self, locked: bool) -> String {
        let intro = if locked {
            format!("// Factory settings. Copy to {} to edit.", self.live)
        } else {
            "// Local setup. Save, eject, then review on the puck.".into()
        };
        format!(
            "{intro}\n// Edit center [x, y] and size [width, height] in pixels. Keep actions and labels.\n// From dial center, right and down are positive. Keep buttons between y = {} and {}.\n{:#}\n",
            self.top,
            self.bottom,
            self.document()
        )
    }
    pub fn read(&mut self, text: &str) -> Result<()> {
        if text.len() > puck_policy::documents::MAX_FILE {
            return Err(self.live.into());
        }
        let r = with_value(text.as_bytes(), true, |input| {
            rules::project(input, &self.approved().collect::<Vec<_>>())
                .ok_or_else(|| self.live.into())
        })
        .map_err(|_| self.live.to_owned())?;
        for (button, bounds) in self.buttons.iter_mut().zip(r) {
            button.rect = bounds;
        }
        Ok(())
    }
}
impl Layout {
    pub fn validate(&self) -> Result<()> {
        let mut layout = rules::Layout::default();
        let failure = |page: u32| self.0[page as usize].live.to_owned();
        for p in &self.0 {
            for b in p.approved() {
                layout.add(b).map_err(failure)?;
            }
        }
        layout.finish().map_err(failure)
    }
    pub fn store(&self, wheel: &mut Json) -> Result<()> {
        self.validate()?;
        remove(wheel, "setup");
        for p in &self.0 {
            if *p != factory()[p.id] {
                wheel["setup"][p.name] = p.document();
            }
        }
        Ok(())
    }
    pub fn restore(wheel: &Json) -> Result<Self> {
        let mut pages = factory().clone();
        if let Some(saved) = wheel.get("setup") {
            if !saved.is_object() {
                return Err("Unknown setup page".into());
            }
            for (key, value) in saved.fields() {
                let p = pages
                    .0
                    .iter_mut()
                    .find(|p| p.name == key)
                    .ok_or("Unknown setup page")?;
                p.read(&value.to_string())?;
            }
            pages.validate()?;
        }
        Ok(pages)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_actions_and_recovery() {
        let mut pages = factory().clone();
        for p in &mut pages.0 {
            p.read(&p.render(false)).unwrap();
        }
        pages.validate().unwrap();
        assert_eq!(&pages, factory());
        let mut settings = Json::object();
        pages.store(&mut settings).unwrap();
        assert!(!settings.contains("setup"));
        let page = &mut pages[Id::Review];
        let mut doc = page.document();
        doc[0]["action"] = "lan".into();
        assert!(page.read(&doc.to_string()).is_err());
        let install = page
            .buttons
            .iter()
            .find(|b| b.action == Action::Approve)
            .unwrap()
            .rect;
        let details = &mut pages[Id::Details];
        details.buttons[0].rect = install;
        assert!(pages.validate().is_err());
    }
}
