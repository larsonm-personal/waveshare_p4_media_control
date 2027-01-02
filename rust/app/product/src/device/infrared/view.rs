//! The physical display and the phone share every question and action.
use super::*;

impl View {
    pub(super) fn new(
        title: impl Into<String>,
        detail: impl Into<String>,
        hint: impl Into<String>,
    ) -> Self {
        Self {
            title: title.into(),
            detail: detail.into(),
            hint: hint.into(),
            choices: Vec::new(),
            names: None,
        }
    }
    pub(super) fn add(&mut self, label: impl Into<std::borrow::Cow<'static, str>>, action: Action) {
        self.choices.push((label.into(), action));
    }
}

impl Session {
    pub(super) fn clue(&self) -> String {
        match self.answers.last() {
            Some((key, Answer::Missing)) => format!("No {} key. Kept all matches.", KEYS[*key]),
            Some((key, Answer::Skip)) => format!("Skipped {}. No new evidence.", KEYS[*key]),
            Some((key, Answer::Yes)) => format!(
                "{} left after {}. Unverified.",
                self.candidates().len(),
                KEYS[*key]
            ),
            None if self.report.best_count() == 1 => format!(
                "One best score at {} us.",
                self.report.matches[0].worst_us()
            ),
            None => format!(
                "{} tied at {} us. Preview only.",
                self.report.best_count(),
                self.report.matches[0].worst_us()
            ),
        }
    }

    pub(super) fn view(&self) -> View {
        use Action::{Back, End, Go, Retry, Use};
        use Page::*;
        let mut view = match self.page {
            Home => {
                let sample = match self.sample {
                    Sample::Shared if self.mount.upgrade().is_some_and(|m| m.is_some()) => {
                        "Receiver / USB index"
                    }
                    Sample::Shared => "Receiver / no USB index",
                    Sample::Demo => "Receiver / demo index",
                    Sample::Unknown => "Sample: unknown remote",
                    Sample::Absent => "Sample: no catalog",
                    Sample::Crowded => "Sample: many matches",
                };
                let mut v = View::new("IR practice", sample, "Fictional remote. No IR sent.");
                v.add("Learn one", Go(Receive(1)));
                v.add("Identify", Go(Receive(4)));
                v.add("By brand", Go(Brands));
                v.add("Samples", Go(Samples));
                v.add("Library", Go(Library(0)));
                v
            }
            Samples => {
                let mut v = View::new(
                    "Practice cases",
                    "Choose a fictional receiver",
                    "Saved buttons stay unchanged",
                );
                v.add("Demo pack", Use(Sample::Demo));
                v.add("Unknown", Use(Sample::Unknown));
                v.add("No catalog", Use(Sample::Absent));
                v.add("Many ties", Use(Sample::Crowded));
                v
            }
            Receive(goal) => {
                let n = self.progress.saturating_sub(1);
                let key = if n < 2 { "Info" } else { "Menu" };
                View::new(
                    if goal == 1 {
                        "Learn one button"
                    } else {
                        "Identify remote"
                    },
                    if self.progress == 0 {
                        "Connecting to receiver".into()
                    } else {
                        format!("{n} of {goal} received. Next: {key}")
                    },
                    "Encrypted history / 4 s per key",
                )
            }
            Searching => View::new(
                "Identify remote",
                "Comparing Info and Menu",
                "Encrypted history / 4 s per key",
            ),
            Narrow => {
                let mut v = View::new(
                    "Too many matches",
                    "Narrow the search by brand",
                    "Your four presses are still here",
                );
                for (i, name) in BRANDS.iter().enumerate() {
                    v.add(*name, Retry(i));
                }
                v
            }
            Missing(reason) => {
                let mut v = View::new("Manual learning", reason, "Try another short press.");
                if !self.batch.records().is_empty() {
                    match &self.library {
                        Ok(_) => {
                            v.hint = "Keep Info as a candidate?".into();
                            v.add("Save Info", Go(Name(None)));
                        }
                        Err(reason) => v.hint = (*reason).into(),
                    }
                }
                v
            }
            Library(i) => self.library_view(i),
            Manage(i) => {
                let mut v = View::new("Edit button", self.path(i), "Review before saving");
                v.add("Rename", Go(Name(Some(i))));
                v.add("Replace", Go(Replace(i)));
                v.add("Delete", Action::Delete(i));
                v
            }
            Appliance(i) => {
                let tv = self.test_impact(i, Target::PracticeTv);
                let shield = self.test_impact(i, Target::PracticeShield);
                let hint = if tv == shield {
                    format!("Retest disables {tv} bindings")
                } else {
                    format!("Bindings lost: TV {tv}, Shield {shield}")
                };
                let mut v = View::new("Test Info on...", self.path(i), hint);
                v.add("TV", Go(Test(i, Target::PracticeTv)));
                v.add("Shield", Go(Test(i, Target::PracticeShield)));
                v
            }
            Test(i, target) => {
                let hint = match self.test_impact(i, target) {
                    0 => "May change input or power".into(),
                    1 => "Input/power risk. Drops 1 binding".into(),
                    n => format!("Input/power risk. Drops {n} bindings"),
                };
                let mut v = View::new(
                    format!("{} Info / Recorder", target.label()),
                    self.path(i),
                    hint,
                );
                v.add("Cancel", Back);
                v.add("End", End);
                v.add("Test once", Action::SendOnce);
                v
            }
            Observe(i, _) => {
                let mut v = View::new(
                    "Did Info open?",
                    self.path(i),
                    "Effect unknown until reviewed",
                );
                v.add("Worked", Action::Record(Observation::Worked));
                v.add("Wrong effect", Action::Record(Observation::WrongEffect));
                v.add("No effect", Action::Record(Observation::NoEffect));
                v.add("Unknown", Action::Record(Observation::Unknown));
                v
            }
            Name(id) => self.name_view(id),
            Replace(i) => {
                let mut v = View::new(
                    "New recording",
                    self.path(i),
                    format!("Practice with {}", self.source()),
                );
                v.add("Listen", Action::Listen(i));
                v
            }
            Review => {
                let review = self.review.as_ref().expect("reviewed change");
                let mut v = View::new(
                    review.title,
                    &review.path,
                    format!("Bindings disabled: {}", review.change.affected),
                );
                // A second tap on Review or Press must never confirm.
                v.add("Cancel", Back);
                v.add("Confirm", Action::Confirm);
                v
            }
            Finished(title) => View::new(
                title,
                if self.library.is_ok() {
                    "Saved privately"
                } else {
                    "End and reopen to check"
                },
                "",
            ),
            Question(i) => {
                let mut v = View::new(
                    "Which remote?",
                    format!("Is there a {} key?", KEYS[i]),
                    self.clue(),
                );
                v.add("Yes", Action::Answer(super::Answer::Yes));
                v.add("No such key", Action::Answer(super::Answer::Missing));
                v.add("Skip", Action::Answer(super::Answer::Skip));
                v.add("See profiles", Go(Results(0)));
                v
            }
            Results(first) => self.results(first),
            Matched(index, page) => self.matched(index, page),
            Brands
                if self.sample == Sample::Absent
                    || (self.sample == Sample::Shared
                        && !self.mount.upgrade().is_some_and(|m| m.is_some())) =>
            {
                let mut v = View::new(
                    "Catalog missing",
                    "Brand search unavailable",
                    "Learn a button without a pack",
                );
                v.add("Learn one", Go(Receive(1)));
                v
            }
            Brands => {
                let mut v = View::new(
                    "Browse brands",
                    "Fictional catalog",
                    "Choose the brand on the remote",
                );
                for (i, name) in BRANDS.iter().enumerate() {
                    v.add(*name, Go(Browse(i)));
                }
                v
            }
            Browse(brand) => {
                let mut v = View::new(
                    BRANDS[brand],
                    "Choose a database profile",
                    "Turn to change brand",
                );
                for (i, p) in PROFILES
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| p.brand == brand)
                {
                    v.add(p.name, Go(Preview(i)));
                }
                v
            }
            Preview(i) => {
                let profile = &PROFILES[i];
                let keys = profile
                    .keys
                    .iter()
                    .map(|&k| KEYS[k])
                    .collect::<Vec<_>>()
                    .join(" / ");
                let hint = if PROFILES.iter().filter(|p| p.brand == profile.brand).count() > 1 {
                    "Turn to browse. No press evidence."
                } else {
                    "Profile only. No press evidence."
                };
                View::new(profile.name, keys, hint)
            }
        };
        if let Some(reason) = self.notice {
            view.hint = reason.into();
        }
        if !matches!(self.page, Home | Review | Test(..) | Observe(..)) {
            view.add("Back", Back);
        }
        if !matches!(self.page, Test(..)) {
            view.add("End", End);
        }
        debug_assert!(view.choices.len() <= 6);
        view
    }
}
