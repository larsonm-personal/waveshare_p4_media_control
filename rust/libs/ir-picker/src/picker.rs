use super::{
    Capture, Database,
    bridge::ffi::{self, QuestionKind, StartResult},
};
use std::collections::BTreeSet;

mod candidates;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Info,
    Power,
    Brands,
    Initial(char),
    StartBrand(u32),
    Refresh,
    Capture(usize),
    ChooseBrand(u32),
    ChooseGroup(u8),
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
enum Prompt {
    Power,
    Button(u8),
}
// An index is meaningful only on the currently displayed page. A saved
// answer owns its recording so Back can replay it after any refresh.
enum Answer {
    Choice(Action),
    Press(Capture),
}

pub struct Picker {
    db: Database,
    prompt: Prompt,
    wanted: Vec<u8>,
    title: String,
    rows: Vec<Row>,
    history: Vec<Answer>,
}
impl Picker {
    pub fn new(db: Database) -> Self {
        let mut picker = Self {
            db,
            prompt: Prompt::Power,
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
        self.prompt = Prompt::Power;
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
    fn captures(&mut self, prompt: Prompt) {
        self.prompt = prompt;
        let power = prompt == Prompt::Power;
        let key = match prompt {
            Prompt::Power => {
                self.page("Power press");
                ffi::Button::Power.repr
            }
            Prompt::Button(key) => {
                self.page(format!("Press {}", ffi::button_name(key)));
                key
            }
        };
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
            let used = self
                .history
                .iter()
                .any(|answer| matches!(answer, Answer::Press(press) if press.same_press(capture)));
            if !used && (!self.db.demo || capture.button == Some(key)) {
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
    fn ask(&mut self, note: Option<&str>) {
        let kind = self.db.engine.pin_mut().next();
        match kind {
            QuestionKind::PressButton => self.captures(Prompt::Button(self.db.engine.button())),
            QuestionKind::TestSend => {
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
            QuestionKind::Brand | QuestionKind::Category => {
                let brand = kind == QuestionKind::Brand;
                self.page(if brand { "Which brand?" } else { "Device type" });
                let e = &self.db.engine;
                let count = self.count();
                for i in 0..e.options() {
                    let id = e.value(i);
                    let action = if brand {
                        Action::ChooseBrand(id)
                    } else {
                        u8::try_from(id).map_or(Action::Info, Action::ChooseGroup)
                    };
                    self.rows.push(Row::new(e.option(i), &count, action));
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
            _ => self.shortlist(),
        }
        if let Some(title) = note {
            self.rows.insert(
                0,
                Row::new(title, "Review before using a profile", Action::Info),
            );
        }
    }
    fn apply(&mut self, answer: Answer) {
        self.history.push(answer);
        let timings = match self.history.last().unwrap() {
            Answer::Choice(action) => return self.navigate(*action),
            Answer::Press(press) => &press.timings,
        };
        if self.prompt == Prompt::Power {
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
    fn navigate(&mut self, action: Action) {
        match action {
            Action::Power => self.captures(Prompt::Power),
            Action::Brands => self.brands(None),
            Action::Initial(ch) => self.brands(Some(ch)),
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
            Action::StartBrand(id) => {
                self.db.engine.pin_mut().start_brand(id);
                self.ask(None);
            }
            Action::ChooseBrand(id) => {
                self.db.engine.pin_mut().choose_brand(id);
                self.ask(None);
            }
            Action::ChooseGroup(repr) => {
                self.db.engine.pin_mut().choose_group(ffi::Group { repr });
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
            Action::Info | Action::Refresh | Action::Restart | Action::Capture(_) => unreachable!(),
        }
    }
    fn refresh(&mut self) {
        let Some(read) = &mut self.db.reload else {
            return;
        };
        let note = match read() {
            Ok(saved) if saved == self.db.captures => "No new presses",
            Ok(saved) => {
                self.db.captures = saved;
                if self.db.captures.is_empty() {
                    "No recordings"
                } else {
                    "Newest press first"
                }
            }
            Err(_) => {
                self.db.captures.clear();
                "Cannot read the library"
            }
        };
        self.captures(self.prompt);
        self.rows[0].note = note.into();
    }
    pub fn choose(&mut self, index: usize) -> bool {
        let Some(row) = self.rows.get(index) else {
            return false;
        };
        match row.action {
            Action::Info => return false,
            Action::Refresh => {
                self.refresh();
                return false;
            }
            Action::Restart => {
                self.history.clear();
                self.home();
            }
            Action::Capture(i) => self.apply(Answer::Press(self.db.captures[i].clone())),
            action => self.apply(Answer::Choice(action)),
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
        for answer in std::mem::take(&mut self.history) {
            self.apply(answer);
        }
        true
    }
}
