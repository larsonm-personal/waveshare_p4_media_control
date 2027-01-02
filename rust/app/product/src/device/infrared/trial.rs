//! There is no replay queue. Only the action that durably disarmed a
//! candidate can reach the recording emitter. Status and boot are reads.
use super::*;
use puck_profiles::infrared::{Edit, Evidence, Frame};

#[derive(Default)]
pub struct Recorder {
    pub count: u32,
    last: Option<(Target, Frame)>,
}

impl Recorder {
    fn receive(&mut self, target: Target, frame: &Frame) {
        self.last = Some((target, frame.clone()));
        self.count = self.count.saturating_add(1);
    }

    pub fn press(&mut self, library: &Library, role: &str, token: &str) -> bool {
        let Some(button) = library.approved(role, token) else {
            return false;
        };
        let Evidence::Tested { target, .. } = button.evidence else {
            return false;
        };
        self.receive(target, &button.frame);
        true
    }
}

impl Session {
    pub(super) fn trial(
        &mut self,
        action: Action,
        recorder: &mut Recorder,
        commit: impl FnOnce(Pending) -> Result<Library, &'static str>,
    ) {
        let (i, edit) = match (self.page, action) {
            (Page::Test(i, target), Action::SendOnce) => {
                (i, Edit::BeginTest(self.button(i).reference, target))
            }
            (Page::Observe(i, attempt), Action::Record(result)) => {
                (i, Edit::Observe(self.button(i).reference, attempt, result))
            }
            _ => unreachable!(),
        };
        let updated = self
            .library
            .as_ref()
            .map_err(|e| *e)
            .and_then(|library| library.prepare(edit, &self.bindings))
            .and_then(commit);
        // Never restore the send page on Back, even on a failed write.
        self.home();
        self.library = updated;
        let Ok(library) = &self.library else {
            self.page = Page::Finished("Check IR storage");
            return;
        };
        let button = &library.buttons()[i];
        if matches!(action, Action::SendOnce) {
            let Evidence::Tested {
                target,
                attempt,
                result: Observation::Unknown,
            } = button.evidence
            else {
                unreachable!()
            };
            // The selected button and any retired aliases have lost their
            // tokens. A later success cannot reactivate those bindings.
            self.bindings.retain(|&id| {
                library
                    .resolve(id)
                    .is_some_and(|b| b.evidence.approved_attempt().is_some())
            });
            recorder.receive(target, &button.frame);
            self.page = Page::Observe(i, attempt);
        } else {
            self.page = Page::Library(i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use puck_profiles::{Record, Secret, Store};
    use std::{cell::RefCell, collections::BTreeMap};

    // Only synthetic recordings. Fault injection for the real two-slot
    // protocol lives in puck-profiles.
    #[derive(Default)]
    struct Memory(RefCell<BTreeMap<&'static str, Vec<u8>>>);
    impl Store for Memory {
        fn read(&self, key: Record) -> Result<Option<Vec<u8>>, String> {
            Ok(self.0.borrow().get(key.name).cloned())
        }
        fn replace(&self, key: Record, value: Option<&[u8]>) -> Result<(), String> {
            self.0
                .borrow_mut()
                .insert(key.name, value.unwrap().to_vec());
            Ok(())
        }
        fn seal(&self, _: &str, _: &str, plain: &str) -> Result<String, String> {
            Ok(plain.into())
        }
        fn open(&self, _: &str, _: &str, record: &str, _: usize) -> Result<Secret<String>, String> {
            Ok(Secret::new(record.into()))
        }
    }

    fn choose(g: &mut Guide, store: &Memory, label: &str) {
        let index = g.view().unwrap().labels().position(|v| v == label).unwrap();
        if let Some(job) = g
            .choose(g.revision(), index, None, |p| p.commit(store))
            .unwrap()
        {
            job.run(|| 0, || {});
            assert!(g.poll());
        }
    }

    #[test]
    fn receipt_never_confirms_and_stale_work_never_repeats() {
        let store = Memory::default();
        let mut g = Guide::default();
        let volume = Arc::new(None);
        g.open(
            1000,
            Ok(Library::empty([1; 16])),
            "initial".into(),
            vec![],
            Arc::downgrade(&volume),
        );
        for label in [
            "Learn one",
            "Save Info",
            "Review",
            "Confirm",
            "Back",
            "Library",
            "Test",
            "TV",
        ] {
            choose(&mut g, &store, label);
        }
        assert!(g.testing());
        assert!(!g.current_route("changed"));
        assert!(g.current_route("initial"));
        let before = g.revision();
        choose(&mut g, &store, "Test once");
        let (target, frame) = g.recorder.last.as_ref().unwrap();
        assert!(*target == Target::PracticeTv);
        let capture = frame.capture().unwrap();
        assert_eq!(capture.waveform.timings_us(), [494, -706, 494]);
        assert_eq!(capture.waveform.terminal_idle_us(), Some(60000));
        assert!(g.choose(before, 2, None, |_| panic!()).is_err());
        let loaded = || Library::open(&store, || panic!()).unwrap();
        assert!(loaded().buttons()[0].approval().is_none());
        choose(&mut g, &store, "Worked");
        let (_, token) = loaded().buttons()[0].approval().unwrap();
        assert!(!g.recorder.press(&loaded(), "shield", &token));
        assert_eq!(g.recorder.count, 1);
        assert!(g.recorder.press(&loaded(), "tv", &token));
        assert_eq!(g.recorder.count, 2);
        for label in ["Test", "Shield"] {
            choose(&mut g, &store, label);
        }
        g.choose(g.revision(), 2, None, |_| Err("full")).unwrap();
        assert_eq!(g.recorder.count, 2);
        assert!(!g.testing());
    }
}
