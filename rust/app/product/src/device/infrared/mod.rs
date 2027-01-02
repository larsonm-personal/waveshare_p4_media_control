//! One private guide per room. Both surfaces act on the same numbered
//! choices. One worker owns the history socket and the bounded search.
mod library;
mod results;
mod sample;
#[cfg(test)]
mod tests;
mod trial;
mod view;
mod worker;

use ir_match::{Error, Options, Query, Report, learning::Batch};
use puck_profiles::infrared::{Library, Observation, Pending, Reference, Target};
use sample::{BRANDS, KEYS, PROFILES};
use std::sync::{
    Arc, Weak,
    atomic::{AtomicU32, Ordering},
    mpsc::{self, Receiver, SyncSender, TryRecvError},
};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Sample {
    #[default]
    Shared,
    Demo,
    Unknown,
    Absent,
    Crowded,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Home,
    Samples,
    Receive(usize),
    Searching,
    Narrow,
    Missing(&'static str),
    Question(usize),
    Results(usize),
    Matched(usize, usize),
    Brands,
    Browse(usize),
    Preview(usize),
    Library(usize),
    Manage(usize),
    Appliance(usize),
    Test(usize, Target),
    Observe(usize, u64),
    Name(Option<usize>),
    Replace(usize),
    Review,
    Finished(&'static str),
}

#[derive(Clone, Copy)]
enum Action {
    Go(Page),
    Use(Sample),
    Listen(usize),
    Retry(usize),
    Answer(Answer),
    Show(Page),
    Review,
    Delete(usize),
    Replace(usize),
    Confirm,
    SendOnce,
    Record(Observation),
    Back,
    End,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Answer {
    Yes,
    Skip,
    Missing,
}

pub struct View {
    pub title: String,
    pub detail: String,
    pub hint: String,
    pub names: Option<[String; 2]>,
    choices: Vec<(std::borrow::Cow<'static, str>, Action)>,
}

impl View {
    pub fn labels(&self) -> impl Iterator<Item = &str> {
        self.choices.iter().map(|(label, _)| label.as_ref())
    }
}

pub use worker::Job;
use worker::Update;
type Mount = Weak<Option<Vec<u8>>>;

struct Session {
    page: Page,
    sample: Sample,
    batch: Arc<Batch>,
    deadline: u64,
    report: Report,
    worker: Option<Receiver<Update>>,
    mount: Mount,
    progress: usize,
    replacing: Option<usize>,
    answers: Vec<(usize, Answer)>,
    back: Vec<(Page, usize)>,
    library: Result<Library, &'static str>,
    review: Option<library::Review>,
    notice: Option<&'static str>,
    bindings: Vec<Reference>,
    route: String,
}

impl Session {
    fn home(&mut self) {
        self.page = Page::Home;
        self.review = None;
        self.notice = None;
        self.batch = Arc::default();
        self.worker = None;
        self.progress = 0;
        self.replacing = None;
        self.report = Report::default();
        self.back.clear();
        self.answers.clear();
    }

    fn go(&mut self, page: Page) {
        self.back.push((self.page, self.answers.len()));
        self.page = page;
    }

    fn wanted(&self) -> Vec<u8> {
        self.answers
            .iter()
            .filter_map(|&(key, answer)| (answer == Answer::Yes).then_some(key as u8))
            .collect()
    }

    fn candidates(&self) -> Vec<usize> {
        let wanted = self.wanted();
        // The picker omits sets without recognizable keys. Before any
        // affirmative answer every raw timing match is still a candidate.
        if wanted.is_empty() {
            return (0..self.report.matches.len()).collect();
        }
        self.report
            .filter(&wanted)
            .sets
            .into_iter()
            .map(|i| i as usize)
            .collect()
    }

    fn ask(&self) -> Page {
        // Score only profiles with recognized labels. The picker removes
        // keys shared by every remaining profile. Prefer the most even
        // split and use the vocabulary order to break ties.
        let remaining = self.report.filter(&self.wanted());
        let mut best = Page::Results(0);
        let mut smallest_gap = usize::MAX;
        for (id, count) in remaining.choices {
            let key = usize::from(id);
            if key < 2 || self.answers.iter().any(|&(asked, _)| asked == key) {
                continue;
            }
            let gap = count.abs_diff(remaining.sets.len() - count);
            if gap < smallest_gap {
                best = Page::Question(key);
                smallest_gap = gap;
            }
        }
        best
    }

    fn start(&mut self, guide: &Arc<AtomicU32>, goal: usize, filter: &'static str) -> Job {
        let (tx, rx) = mpsc::sync_channel(8);
        self.worker = Some(rx);
        self.progress = 0;
        self.page = if goal == 0 {
            Page::Searching
        } else {
            Page::Receive(goal)
        };
        Job {
            generation: guide.clone(),
            revision: guide.load(Ordering::Acquire),
            deadline: self.deadline,
            sample: self.sample,
            goal,
            mount: self.mount.clone(),
            filter,
            batch: self.batch.clone(),
            tx,
        }
    }
}

#[derive(Default)]
pub struct Guide {
    generation: Arc<AtomicU32>,
    session: Option<Session>,
    pub recorder: trial::Recorder,
}

impl Guide {
    pub fn revision(&self) -> u32 {
        // Ready counts change the text but keep the same two cancel
        // actions. Only a new layout needs a new request revision.
        self.generation.load(Ordering::Acquire)
    }
    pub fn active(&self) -> bool {
        self.session.is_some()
    }
    pub fn current_route(&self, route: &str) -> bool {
        self.session.as_ref().is_some_and(|s| s.route == route)
    }
    pub fn testing(&self) -> bool {
        self.session
            .as_ref()
            .is_some_and(|s| matches!(s.page, Page::Test(..)))
    }
    pub fn busy(&self) -> bool {
        self.session.as_ref().is_some_and(|s| s.worker.is_some())
    }
    pub fn expired(&self, now: u64) -> bool {
        self.session.as_ref().is_some_and(|s| now >= s.deadline)
    }
    pub fn open(
        &mut self,
        deadline: u64,
        library: Result<Library, &'static str>,
        route: String,
        bindings: Vec<Reference>,
        mount: Mount,
    ) {
        self.close();
        self.session = Some(Session {
            page: Page::Home,
            sample: Sample::default(),
            batch: Arc::default(),
            deadline,
            report: Report::default(),
            worker: None,
            mount,
            progress: 0,
            replacing: None,
            answers: Vec::new(),
            back: Vec::new(),
            library,
            review: None,
            notice: None,
            route,
            bindings,
        });
    }
    pub fn close(&mut self) {
        self.generation.fetch_add(1, Ordering::AcqRel);
        self.session = None;
    }
    pub fn view(&self) -> Option<View> {
        self.session.as_ref().map(Session::view)
    }
    pub fn choose(
        &mut self,
        revision: u32,
        index: usize,
        names: Option<(&str, &str)>,
        commit: impl FnOnce(Pending) -> Result<Library, &'static str>,
    ) -> Result<Option<Job>, &'static str> {
        if self.revision() != revision {
            return Err("IR choices changed. Check the current step.");
        }
        let session = self.session.as_mut().ok_or("IR guide closed.")?;
        let view = session.view();
        let &(_, action) = view.choices.get(index).ok_or("Unknown IR choice.")?;
        self.generation.fetch_add(1, Ordering::AcqRel);
        session.notice = None;
        match action {
            Action::End => self.session = None,
            Action::Back => {
                session.review = None;
                if let Some((page, n)) = session.back.pop() {
                    session.answers.truncate(n);
                    session.page = page;
                } else {
                    session.home();
                }
            }
            Action::Use(sample) => {
                session.home();
                session.sample = sample;
            }
            Action::Go(Page::Receive(goal)) => {
                session.home();
                return Ok(Some(session.start(&self.generation, goal, "")));
            }
            Action::Listen(i) => {
                session.home();
                session.replacing = Some(i);
                return Ok(Some(session.start(&self.generation, 1, "")));
            }
            Action::Go(page) => session.go(page),
            Action::Show(page) => session.page = page,
            Action::Review | Action::Delete(_) => match session.prepare(action, names) {
                Ok(review) => {
                    session.review = Some(review);
                    session.go(Page::Review);
                }
                Err(reason) => session.notice = Some(reason),
            },
            Action::SendOnce | Action::Record(_) => {
                session.trial(action, &mut self.recorder, commit);
            }
            Action::Confirm => {
                let review = session.review.take().expect("reviewed change");
                session.home();
                match commit(review.change) {
                    Ok(library) => {
                        session.library = Ok(library);
                        session.page = Page::Finished("Library updated");
                    }
                    Err(reason) => {
                        // Require a fresh read after an uncertain write.
                        session.library = Err(reason);
                        session.page = Page::Finished(reason);
                    }
                }
            }
            Action::Answer(answer) => {
                let Page::Question(key) = session.page else {
                    unreachable!()
                };
                session.back.push((session.page, session.answers.len()));
                session.answers.push((key, answer));
                session.page = session.ask();
            }
            Action::Retry(brand) => {
                return Ok(Some(session.start(&self.generation, 0, BRANDS[brand])));
            }
            Action::Replace(_) => unreachable!("only after reception"),
        }
        Ok(None)
    }

    pub fn poll(&mut self) -> bool {
        let Some(s) = self.session.as_mut() else {
            return false;
        };
        let Some(rx) = &s.worker else { return false };
        let mut changed = false;
        let (batch, result) = loop {
            match rx.try_recv() {
                Ok(Update::Ready(count)) => {
                    s.progress = count + 1;
                    changed = true;
                }
                Ok(Update::Searching) => {
                    s.page = Page::Searching;
                    s.progress = 5;
                    changed = true;
                }
                Ok(Update::Done(batch, result)) => break (batch, result),
                Err(TryRecvError::Empty) => return changed,
                Ok(Update::Failed) | Err(TryRecvError::Disconnected) => {
                    self.generation.fetch_add(1, Ordering::AcqRel);
                    s.home();
                    s.page = Page::Missing("Receiver stopped. Retry.");
                    return true;
                }
            }
        };
        s.worker = None;
        self.generation.fetch_add(1, Ordering::AcqRel);
        s.progress = 0;
        s.batch = batch;
        if let Some(i) = s.replacing.take() {
            match s.prepare(Action::Replace(i), None) {
                Ok(review) => {
                    s.review = Some(review);
                    s.page = Page::Review;
                }
                Err(reason) => s.page = Page::Finished(reason),
            }
            return true;
        }
        if s.batch.records().len() == 1 {
            s.page = Page::Missing("One press received");
            return true;
        }
        s.page = match result {
            Ok(report) if report.matches.is_empty() => Page::Missing("No shared profile"),
            Ok(report) => {
                s.report = report;
                s.ask()
            }
            Err(Error::Unavailable) => Page::Missing("No catalog installed"),
            Err(Error::TooBroad) => Page::Narrow,
            Err(_) => Page::Missing("Search unavailable"),
        };
        true
    }
}
