//! One room owner serializes edits. The selector is the only activation
//! point. Neither boot nor error recovery ever promotes an inactive slot.
use super::{Kind, Record, Secret, Store};
use ir_records::{Capture, CaptureId, Carrier, Repeat, Waveform};
use serde::{Deserialize, Serialize};

const LIMIT: usize = 6144;
pub const CAPACITY: usize = 12;
pub(crate) const SPACE: &str = "ir_key";
pub(crate) const HEAD: Record = Record {
    namespace: "puck",
    name: "ir_rev",
    limit: 8,
    kind: Kind::Number,
};
pub(crate) const SLOTS: [Record; 2] = [
    Record::blob("puck", "ir_0", 8250),
    Record::blob("puck", "ir_1", 8250),
];

type Result<T> = std::result::Result<T, &'static str>;
const DAMAGED: &str = "IR library unavailable";
const FULL: &str = "IR library full";
const STALE: &str = "Library changed. Reopen.";
const WRITE: &str = "Cannot save IR library";

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reference {
    library: [u8; 16],
    created: u64,
    frame: u64,
}

// Only synthetic short presses with unknown carrier are accepted today.
// Keep the original idle and source identity alongside the normalized view.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Frame {
    practice: String,
    capture: (u32, u32),
    raw: Vec<i32>,
}
impl Frame {
    pub fn practice(source: &str, press: Capture<'_>) -> Result<Self> {
        if press.carrier != Carrier::Unknown || press.repeat != Repeat::NotFlagged {
            return Err("Unexpected press evidence");
        }
        let mut raw = press.waveform.timings_us().to_vec();
        if let Some(idle) = press.waveform.terminal_idle_us() {
            raw.push(-(idle as i32));
        }
        Ok(Self {
            practice: source.into(),
            capture: press.id.ok_or("Missing press identity")?.parts(),
            raw,
        })
    }

    pub fn capture(&self) -> Result<Capture<'_>> {
        Ok(Capture {
            waveform: Waveform::new(&self.raw, self.raw.len()).map_err(|_| DAMAGED)?,
            id: Some(CaptureId::new(self.capture.0, self.capture.1).map_err(|_| DAMAGED)?),
            carrier: Carrier::Unknown,
            repeat: Repeat::NotFlagged,
        })
    }
}

// These routes have exactly one emitter (the practice recorder) and
// one expected effect (Info). A real route must identify its own peer.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Target {
    PracticeTv,
    PracticeShield,
}
impl Target {
    pub fn label(self) -> &'static str {
        match self {
            Self::PracticeTv => "TV",
            Self::PracticeShield => "Shield",
        }
    }
    pub fn role(self) -> &'static str {
        match self {
            Self::PracticeTv => "tv",
            Self::PracticeShield => "shield",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Observation {
    Worked,
    WrongEffect,
    NoEffect,
    Unknown,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Evidence {
    Candidate,
    // A later test of the same frame and route retired this success.
    Superseded {
        target: Target,
        attempt: u64,
    },
    Tested {
        target: Target,
        attempt: u64,
        result: Observation,
    },
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Button {
    pub remote: String,
    pub name: String,
    pub reference: Reference,
    pub frame: Frame,
    pub evidence: Evidence,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Library {
    epoch: [u8; 16],
    revision: u64,
    buttons: Vec<Button>,
}

pub enum Edit {
    Add(String, String, Frame),
    Rename(Reference, String, String),
    Replace(Reference, Frame),
    Delete(Reference),
    BeginTest(Reference, Target),
    Observe(Reference, u64, Observation),
}

pub struct Pending {
    base: u64,
    next: Library,
    pub affected: usize,
}

fn valid(name: &str) -> bool {
    (1..=14).contains(&name.len())
        && name == name.trim()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b" -_.".contains(&b))
}

fn head(store: &impl Store) -> Result<u64> {
    let Some(bytes) = store.read(HEAD).map_err(|_| DAMAGED)? else {
        return Ok(0);
    };
    let revision = u64::from_le_bytes(bytes.try_into().map_err(|_| DAMAGED)?);
    if revision == 0 {
        return Err(DAMAGED);
    }
    Ok(revision)
}

fn slot(revision: u64) -> (Record, String) {
    (
        SLOTS[(revision % 2) as usize],
        format!("ir-library-v1:{revision}"),
    )
}

impl Evidence {
    /// Only a current, observed success authorizes an assignment.
    pub fn approved_attempt(self) -> Option<(Target, u64)> {
        match self {
            Self::Tested {
                target,
                attempt,
                result: Observation::Worked,
            } => Some((target, attempt)),
            _ => None,
        }
    }

    fn attempt(self) -> Option<u64> {
        match self {
            Self::Candidate => None,
            Self::Tested { attempt, .. } | Self::Superseded { attempt, .. } => Some(attempt),
        }
    }
}

impl Button {
    // Practice has one recorder, unknown carrier and no repeat. Compare the
    // exact emitted sequence, including terminal idle, independently of the
    // capture identity, fixture name and user labels.
    fn approved_alias(&self, tested: &Button, target: Target) -> Option<u64> {
        let (old, attempt) = self.evidence.approved_attempt()?;
        (old == target && self.frame.raw == tested.frame.raw).then_some(attempt)
    }

    /// A successful observation selects this exact signal and route.
    /// The attempt number is unique across all buttons in this library.
    pub fn approval(&self) -> Option<(Target, String)> {
        let (target, attempt) = self.evidence.approved_attempt()?;
        let epoch = u128::from_be_bytes(self.reference.library);
        Some((target, format!("{epoch:032x}{attempt:016x}")))
    }
}

impl Library {
    pub fn approved(&self, role: &str, token: &str) -> Option<&Button> {
        self.buttons.iter().find(|b| {
            b.approval()
                .is_some_and(|(target, id)| target.role() == role && id == token)
        })
    }

    pub fn empty(epoch: [u8; 16]) -> Self {
        Self {
            epoch,
            revision: 0,
            buttons: Vec::new(),
        }
    }

    pub fn open(store: &impl Store, fresh: impl FnOnce() -> [u8; 16]) -> Result<Self> {
        let revision = head(store)?;
        if revision == 0 {
            return Ok(Self::empty(fresh()));
        }
        Self::read(store, revision)
    }

    fn read(store: &impl Store, revision: u64) -> Result<Self> {
        let (record, context) = slot(revision);
        let bytes = store.read(record).map_err(|_| DAMAGED)?.ok_or(DAMAGED)?;
        let sealed = std::str::from_utf8(&bytes).map_err(|_| DAMAGED)?;
        let plain = store
            .open(SPACE, &context, sealed, LIMIT)
            .map_err(|_| DAMAGED)?;
        let library: Self = serde_json::from_str(&plain).map_err(|_| DAMAGED)?;
        if library.revision != revision {
            return Err(DAMAGED);
        }
        library.check().map_err(|_| DAMAGED)?;
        Ok(library)
    }

    fn check(&self) -> Result<()> {
        if self.buttons.len() > CAPACITY {
            return Err(FULL);
        }
        for (i, b) in self.buttons.iter().enumerate() {
            if !valid(&b.remote) || !valid(&b.name) {
                return Err("Check both names (1-14)");
            }
            let id = b.reference;
            if id.library != self.epoch
                || id.created == 0
                || id.created > id.frame
                || id.frame > self.revision
                || !valid(&b.frame.practice)
                || self.buttons[..i]
                    .iter()
                    .any(|old| old.reference.created == id.created)
            {
                return Err(DAMAGED);
            }
            b.frame.capture()?;
            if let Some(attempt) = b.evidence.attempt()
                && (attempt <= id.frame
                    || attempt > self.revision
                    || self.buttons[..i]
                        .iter()
                        .any(|other| other.evidence.attempt() == Some(attempt)))
            {
                return Err(DAMAGED);
            }
            if self.buttons[..i].iter().any(|old| {
                old.remote.eq_ignore_ascii_case(&b.remote) && old.name.eq_ignore_ascii_case(&b.name)
            }) {
                return Err("Button already exists");
            }
        }
        Ok(())
    }

    pub fn buttons(&self) -> &[Button] {
        &self.buttons
    }

    pub fn resolve(&self, id: Reference) -> Option<&Button> {
        self.buttons.iter().find(|b| b.reference == id)
    }

    /// Count active handset bindings, including multiple keys for one button.
    pub fn test_impact(&self, tested: &Button, target: Target, bindings: &[Reference]) -> usize {
        bindings
            .iter()
            .filter(|&&id| {
                id == tested.reference
                    || self
                        .resolve(id)
                        .is_some_and(|b| b.approved_alias(tested, target).is_some())
            })
            .count()
    }

    pub fn prepare(&self, edit: Edit, bindings: &[Reference]) -> Result<Pending> {
        let mut next = self.clone();
        let revision = self.revision.checked_add(1).ok_or(FULL)?;
        next.revision = revision;
        let mut affected = 0;
        match edit {
            Edit::Add(remote, name, frame) => next.buttons.push(Button {
                remote,
                name,
                frame,
                evidence: Evidence::Candidate,
                reference: Reference {
                    library: self.epoch,
                    created: revision,
                    frame: revision,
                },
            }),
            Edit::Rename(id, remote, name) => {
                let b = next
                    .buttons
                    .iter_mut()
                    .find(|b| b.reference == id)
                    .ok_or(STALE)?;
                if remote == b.remote && name == b.name {
                    return Err("Edit names on the phone");
                }
                b.remote = remote;
                b.name = name;
            }
            Edit::Replace(id, frame) => {
                let b = next
                    .buttons
                    .iter_mut()
                    .find(|b| b.reference == id)
                    .ok_or(STALE)?;
                affected = bindings.iter().filter(|&&r| r == id).count();
                b.reference.frame = revision;
                b.frame = frame;
                b.evidence = Evidence::Candidate;
            }
            Edit::BeginTest(id, target) => {
                let tested = self.resolve(id).ok_or(STALE)?;
                affected = self.test_impact(tested, target, bindings);
                for button in &mut next.buttons {
                    if button.reference == id {
                        button.evidence = Evidence::Tested {
                            target,
                            attempt: revision,
                            result: Observation::Unknown,
                        };
                    } else if let Some(attempt) = button.approved_alias(tested, target) {
                        button.evidence = Evidence::Superseded { target, attempt };
                    }
                }
            }
            Edit::Observe(id, expected, outcome) => {
                let b = next
                    .buttons
                    .iter_mut()
                    .find(|b| b.reference == id)
                    .ok_or(STALE)?;
                let Evidence::Tested {
                    attempt, result, ..
                } = &mut b.evidence
                else {
                    return Err(STALE);
                };
                if *attempt != expected
                    || *attempt != self.revision
                    || *result != Observation::Unknown
                {
                    return Err(STALE);
                }
                *result = outcome;
            }
            Edit::Delete(id) => {
                let i = next
                    .buttons
                    .iter()
                    .position(|b| b.reference == id)
                    .ok_or(STALE)?;
                affected = bindings.iter().filter(|&&r| r == id).count();
                next.buttons.remove(i);
            }
        }
        next.check()?;
        Ok(Pending {
            base: self.revision,
            next,
            affected,
        })
    }
}

impl Pending {
    /// Recheck the reviewed base even across a reset and recreation with
    /// the same revision number. Only the room task may call this method.
    pub fn commit(self, store: &impl Store) -> Result<Library> {
        let current = Library::open(store, || self.next.epoch)?;
        if current.revision != self.base || current.epoch != self.next.epoch {
            return Err(STALE);
        }
        let revision = self.next.revision;
        let (record, context) = slot(revision);
        let plain = Secret::new(serde_json::to_string(&self.next).map_err(|_| WRITE)?);
        if plain.len() > LIMIT {
            return Err(FULL);
        }
        let sealed = store.seal(SPACE, &context, &plain).map_err(|_| WRITE)?;
        store
            .replace(record, Some(sealed.as_bytes()))
            .map_err(|_| WRITE)?;
        if Library::read(store, revision)? != self.next {
            return Err(WRITE);
        }
        // A failed commit acknowledgement can still leave a durable selector.
        if store.replace(HEAD, Some(&revision.to_le_bytes())).is_err() && head(store)? != revision {
            return Err(WRITE);
        }
        Ok(self.next)
    }
}
