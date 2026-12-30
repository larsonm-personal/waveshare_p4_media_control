use super::{
    Database,
    bridge::ffi::{self, QuestionKind, StartResult},
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Info,
    Power,
    Brands,
    Initial(char),
    Brand(u32),
    Refresh,
    Capture(usize),
    Option(u32),
    Other,
    Skip,
    Missing,
    Shortlist,
    Inspect(u32),
    Restart,
    Buttons,
    Filter(u8),
    ClearFilters,
}
#[derive(Debug)]
pub struct Row {
    pub title: String,
    pub note: String,
    pub action: Action,
}
impl Row {
    fn new(title: impl Into<String>, note: impl Into<String>, action: Action) -> Self {
        Self {
            title: title.into(),
            note: note.into(),
            action,
        }
    }
    pub fn enabled(&self) -> bool {
        self.action != Action::Info
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Question {
    Power,
    Press,
    Category,
    Brand,
    Test,
    Pick,
}
pub struct Picker {
    db: Database,
    question: Question,
    wanted: Vec<u8>,
    title: String,
    rows: Vec<Row>,
    history: Vec<Action>,
}
fn label(n: usize, kind: &str) -> String {
    format!("{n} {kind}{}", if n == 1 { "" } else { "s" })
}
fn model(name: String) -> String {
    // Some catalogs join the identical Flipper folder and file names.
    let middle = name.len() / 2;
    if middle > 0 && name.as_bytes()[middle] == b' ' && name[..middle] == name[middle + 1..] {
        return name[..middle].to_owned();
    }
    name
}
impl Picker {
    pub fn new(db: Database) -> Self {
        let mut picker = Self {
            db,
            question: Question::Power,
            wanted: Vec::new(),
            title: String::new(),
            rows: Vec::new(),
            history: Vec::new(),
        };
        picker.home();
        picker
    }
    pub fn title(&self) -> &str {
        &self.title
    }
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }
    fn page(&mut self, title: impl Into<String>) {
        self.title = title.into();
        self.rows.clear();
    }
    fn home(&mut self) {
        self.question = Question::Power;
        self.wanted.clear();
        self.page(if self.db.demo {
            "Picker demo"
        } else {
            "Identify remote"
        });
        if self.db.captures.is_empty() && self.db.reload.is_none() {
            self.rows.push(Row::new(
                "No captures",
                "Supply a saved IR library",
                Action::Info,
            ));
        } else {
            self.rows.push(Row::new(
                "Start with Power",
                if self.db.demo {
                    "Simulated remote"
                } else {
                    "Use a saved press"
                },
                Action::Power,
            ));
        }
        self.rows.push(Row::new(
            "Choose by brand",
            "Without a remote",
            Action::Brands,
        ));
        self.rows.push(Row::new(
            format!("{} profiles", self.db.profiles()),
            "Beamhound  /  Receive only",
            Action::Info,
        ));
    }
    fn brands(&mut self, initial: Option<char>) {
        // Copy each distinct display name just once, even for large indexes.
        let brands = self.db.brands();
        if initial.is_none() && brands.len() > 24 {
            self.page("Brand initials");
            let mut letters = BTreeMap::new();
            for name in brands.keys() {
                *letters
                    .entry(name.chars().next().unwrap_or('?'))
                    .or_default() += 1usize;
            }
            for (ch, count) in letters {
                self.rows.push(Row::new(
                    ch.to_string(),
                    label(count, "brand"),
                    Action::Initial(ch),
                ));
            }
        } else {
            self.page("Which brand?");
            for (name, id) in brands {
                if initial.is_none() || initial == Some(name.chars().next().unwrap_or('?')) {
                    self.rows
                        .push(Row::new(name, "Browse candidates", Action::Brand(id)));
                }
            }
        }
    }
    fn captures(&mut self) {
        let power = self.question == Question::Power;
        let key = if power {
            ffi::Button::Power.repr
        } else {
            self.db.engine.button()
        };
        self.page(if power {
            "Power press".into()
        } else {
            format!("Press {}", ffi::button_name(key))
        });
        if self.db.reload.is_some() {
            self.rows.push(Row::new(
                "Refresh presses",
                "Load new recordings",
                Action::Refresh,
            ));
        }
        let remaining = if power {
            "Select the Power press".into()
        } else {
            self.count()
        };
        for (i, capture) in self.db.captures.iter().enumerate().rev() {
            if !self.db.demo || capture.button == Some(key) {
                self.rows
                    .push(Row::new(&capture.name, &remaining, Action::Capture(i)));
            }
        }
        if !power {
            self.rows.push(Row::new(
                "No such button",
                "Keep the current candidates",
                Action::Missing,
            ));
            self.rows
                .push(Row::new("Skip question", "Try another clue", Action::Skip));
            self.rows
                .push(Row::new("See candidates", remaining, Action::Shortlist));
        }
    }
    fn has_raw(&self) -> bool {
        self.db
            .candidates()
            .iter()
            .any(|&id| self.db.engine.raw_only(id))
    }
    fn count(&self) -> String {
        let profiles = label(self.db.candidates().len(), "profile");
        if self.has_raw() {
            profiles
        } else {
            format!(
                "{profiles}  /  {}",
                label(self.db.engine.set_count(), "set")
            )
        }
    }
    fn ask(&mut self, note: Option<&str>) {
        self.question = match self.db.engine.pin_mut().next() {
            QuestionKind::PressButton => Question::Press,
            QuestionKind::Category => Question::Category,
            QuestionKind::Brand => Question::Brand,
            QuestionKind::TestSend => Question::Test,
            _ => Question::Pick,
        };
        match self.question {
            Question::Pick => self.shortlist(),
            Question::Press => self.captures(),
            Question::Test => {
                // No transmitter. Never submit a negative reply on behalf of the user.
                self.page("Test suggested");
                self.rows.push(Row::new(
                    ffi::button_name(self.db.engine.button()),
                    "Preview only  /  No IR sent",
                    Action::Info,
                ));
                self.rows
                    .push(Row::new("Skip test", "Ask another question", Action::Skip));
                self.rows
                    .push(Row::new("See candidates", self.count(), Action::Shortlist));
            }
            Question::Brand | Question::Category => {
                let brand = self.question == Question::Brand;
                self.page(if brand { "Which brand?" } else { "Device type" });
                let e = &self.db.engine;
                let count = self.count();
                for i in 0..e.options() {
                    self.rows
                        .push(Row::new(e.option(i), &count, Action::Option(e.value(i))));
                }
                if brand {
                    let ids: BTreeSet<_> =
                        self.db.candidates().iter().map(|&id| e.brand(id)).collect();
                    if ids.len() > e.options() {
                        self.rows.push(Row::new(
                            "Another brand",
                            "Exclude the listed brands",
                            Action::Other,
                        ));
                    }
                }
                self.rows
                    .push(Row::new("Not sure", "Skip this question", Action::Skip));
                self.rows
                    .push(Row::new("See candidates", count, Action::Shortlist));
            }
            Question::Power => unreachable!(),
        }
        if let Some(title) = note {
            self.rows.insert(
                0,
                Row::new(title, "Review before using a profile", Action::Info),
            );
        }
    }
    fn buttons(&mut self) {
        let list = self.db.filter(&self.wanted);
        self.page(if self.wanted.is_empty() {
            "Which button?"
        } else {
            "Second button"
        });
        for (button, n) in list.choices {
            let note = format!("Listed in {n} of {} sets", list.sets.len());
            self.rows.push(Row::new(
                ffi::button_name(button),
                note,
                Action::Filter(button),
            ));
        }
    }
    fn shortlist(&mut self) {
        let list = self.db.filter(&self.wanted);
        if self.wanted.is_empty() {
            let raw = self.has_raw();
            self.page(if !raw && self.db.engine.done() {
                "Possible match"
            } else {
                "Candidates"
            });
            let note = if self.db.engine.fuzzy() {
                "Raw timing similarity"
            } else {
                "Unverified  /  No IR sent"
            };
            self.rows.push(Row::new(self.count(), note, Action::Info));
            if !list.choices.is_empty() {
                self.rows.push(Row::new(
                    "Filter by button",
                    if raw {
                        "Excludes raw-only profiles"
                    } else {
                        "Choose up to two listed keys"
                    },
                    Action::Buttons,
                ));
            }
        } else {
            self.page("Filtered sets");
            let keys = self
                .wanted
                .iter()
                .copied()
                .map(ffi::button_name)
                .collect::<Vec<_>>()
                .join(" and ");
            self.rows.push(Row::new(
                keys,
                format!("{} of {} sets  /  Unverified", list.sets.len(), list.total),
                Action::Info,
            ));
            if self.wanted.len() == 1 && !list.choices.is_empty() {
                self.rows.push(Row::new(
                    "Add a button",
                    "Require both keys",
                    Action::Buttons,
                ));
            }
        }
        let e = &self.db.engine;
        for id in list.sets {
            self.rows.push(Row::new(
                model(e.model(id)),
                format!("{}  /  {}", e.label(id), e.category(id)),
                Action::Inspect(id),
            ));
        }
        if self.wanted.is_empty() {
            for &id in self.db.candidates() {
                if e.raw_only(id) {
                    self.rows.push(Row::new(
                        model(e.model(id)),
                        format!("{}  /  Raw Power only", e.label(id)),
                        Action::Inspect(id),
                    ));
                }
            }
        } else {
            self.rows.push(Row::new(
                "Clear filters",
                "Keep all previous answers",
                Action::ClearFilters,
            ));
        }
        self.rows
            .push(Row::new("Start again", "Clear answers", Action::Restart));
    }
    fn inspect(&mut self, id: u32) {
        self.page("Profile preview");
        let e = &self.db.engine;
        self.rows.push(Row::new(
            model(e.model(id)),
            format!("{}  /  {}", e.label(id), e.category(id)),
            Action::Info,
        ));
        self.rows.push(Row::new(
            "Candidate only",
            "No assignment or transmission",
            Action::Info,
        ));
        let keys = BTreeSet::from_iter(e.keys(id));
        if keys.is_empty() {
            self.rows.push(Row::new(
                "Raw Power only",
                "Compare another learned key",
                Action::Info,
            ));
            return;
        }
        for &other in self.db.candidates() {
            if id != other && e.set(id) == e.set(other) {
                self.rows.push(Row::new(
                    model(e.model(other)),
                    format!("Same set  /  {}", e.label(other)),
                    Action::Info,
                ));
            }
        }
        for key in keys {
            self.rows.push(Row::new(
                ffi::button_name(key),
                "Indexed button",
                Action::Info,
            ));
        }
    }
    fn capture(&mut self, index: usize) {
        let timings = &self.db.captures[index].timings;
        if self.question == Question::Power {
            match self.db.engine.pin_mut().start(timings) {
                StartResult::Matched => self.ask(None),
                other => {
                    self.page("No match");
                    self.rows.push(Row::new(
                        if other == StartResult::NotDecoded {
                            "Unreadable press"
                        } else {
                            "Power not indexed"
                        },
                        "Back to choose another press",
                        Action::Info,
                    ));
                    self.rows.push(Row::new(
                        "Choose by brand",
                        "Without a remote",
                        Action::Brands,
                    ));
                }
            }
        } else {
            let mut message = String::new();
            let matched = self.db.engine.pin_mut().press(timings, &mut message);
            let note = if message.is_empty() {
                None
            } else if matched {
                Some("Missing button data")
            } else {
                Some("Press not matched")
            };
            self.ask(note);
        }
    }
    fn answer(&mut self, action: Action) {
        match action {
            Action::Power => {
                self.question = Question::Power;
                self.captures();
            }
            Action::Brands => self.brands(None),
            Action::Initial(ch) => self.brands(Some(ch)),
            Action::Capture(i) => self.capture(i),
            Action::Shortlist => self.shortlist(),
            Action::Buttons => self.buttons(),
            Action::Filter(key) => {
                self.wanted.push(key);
                self.shortlist();
            }
            Action::ClearFilters => {
                self.wanted.clear();
                self.shortlist();
            }
            Action::Inspect(id) => self.inspect(id),
            Action::Brand(id) => {
                self.db.engine.pin_mut().start_brand(id);
                self.ask(None);
            }
            Action::Option(id) => {
                if self.question == Question::Brand {
                    self.db.engine.pin_mut().choose_brand(id);
                } else {
                    self.db.engine.pin_mut().choose_group(id as u8);
                }
                self.ask(None);
            }
            Action::Other => {
                self.db.engine.pin_mut().other();
                self.ask(None);
            }
            Action::Skip => {
                self.db.engine.pin_mut().skip();
                self.ask(None);
            }
            Action::Missing => {
                self.db.engine.pin_mut().missing_key();
                self.ask(None);
            }
            Action::Info | Action::Refresh | Action::Restart => unreachable!(),
        }
    }
    fn refresh(&mut self, index: usize) {
        let Some(read) = &mut self.db.reload else {
            return;
        };
        let Ok(saved) = read() else {
            self.rows[index].note = "Cannot read the library".into();
            return;
        };
        let before = self.db.captures.len();
        // Preserve indices referenced by earlier answers, even when the
        // saved library was reordered or a name disappeared.
        for press in saved {
            if !self.db.captures.iter().any(|p| p.name == press.name) {
                self.db.captures.push(press);
            }
        }
        self.captures();
        self.rows[0].note = if before == self.db.captures.len() {
            "No new presses"
        } else {
            "Newest press first"
        }
        .into();
    }
    pub fn choose(&mut self, index: usize) -> bool {
        let Some(row) = self.rows.get(index) else {
            return false;
        };
        match row.action {
            Action::Info => return false,
            Action::Refresh => {
                self.refresh(index);
                return false;
            }
            Action::Restart => {
                self.history.clear();
                self.home();
            }
            action => {
                self.answer(action);
                self.history.push(action);
            }
        }
        true
    }
    pub fn back(&mut self) -> bool {
        if self.history.pop().is_none() {
            return false;
        }
        // Replay includes skipped questions and browsing, which are not
        // represented in the matcher's narrowing history.
        self.home();
        let history = std::mem::take(&mut self.history);
        for &action in &history {
            self.answer(action);
        }
        self.history = history;
        true
    }
}
