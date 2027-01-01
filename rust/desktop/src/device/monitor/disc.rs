//! Read-only network monitor. The optional receiver and player have
//! independent workers. A slow disc reply must not hold the dial.
use super::{Dashboard, Json, PlayerView, Reader, Result, Settings, Worker, views};
use crate::PlayerKind;
use disc_client::{Observer, Reading};
use std::net::Ipv4Addr;

pub(super) struct Monitor {
    receiver: Option<(Reader, String)>,
    player: PlayerView,
    worker: Worker<(), Option<Reading>>,
    cadence: Cadence,
}

#[derive(Default)]
struct Cadence {
    selected_since: Option<u64>,
    due: u64,
    failures: u8,
}

impl Cadence {
    fn select(&mut self, selected: Option<u64>) -> bool {
        if self.selected_since == selected {
            return false;
        }
        self.selected_since = selected;
        self.due = selected.map_or(0, |t| t.saturating_add(1));
        self.failures = 0;
        true
    }
    fn accept(&mut self, started: u64, now: u64, available: bool) -> bool {
        // The current input must predate the whole read. This also
        // handles a change away and back during one slow request.
        if self.selected_since.is_none_or(|since| started <= since) {
            return false;
        }
        self.failures = if available {
            0
        } else {
            self.failures.saturating_add(1)
        };
        self.due = now.saturating_add(if self.failures >= 3 { 10_000 } else { 2_000 });
        true
    }
}

impl Monitor {
    pub(super) fn new(address: Ipv4Addr, input: Option<&str>, doc: &Json) -> Result<Self> {
        let receiver = match input {
            Some(input) => Some((Reader::new(doc)?, input.to_owned())),
            None => None,
        };
        let worker = Worker::new(move || {
            let mut observer = Observer::new(address);
            move |()| observer.read()
        })?;
        Ok(Self {
            receiver,
            player: PlayerView::new(PlayerKind::Disc, 0),
            worker,
            cadence: Default::default(),
        })
    }

    pub(super) fn tick(&mut self, now: u64, settings: Settings) -> Dashboard {
        let selected = if let Some((reader, input)) = &mut self.receiver {
            reader.finish(now, true);
            reader.start(now, false);
            let poll = &reader.latest;
            poll.current(now)
                .filter(|z| z.view().can_read_signal() && z.input == *input)
                .map(|_| poll.input_since())
        } else {
            Some(0)
        };
        if self.cadence.select(selected) {
            self.player = PlayerView::new(PlayerKind::Disc, 0);
        }
        if let Some((start, answer)) = self.worker.take() {
            let reading = answer.flatten();
            if self.cadence.accept(start, now, reading.is_some()) {
                self.player.disc_reading(reading, start, now);
            }
        }
        if selected.is_some() && now >= self.cadence.due && !self.worker.busy() {
            self.worker.launch((), now);
        }
        if let Some((reader, input)) = &self.receiver {
            views::room_dashboard(&reader.latest, &self.player, input, now, settings)
        } else {
            self.player.snapshot(now, settings)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use disc_client::State;

    #[test]
    fn route_outlives_each_read_and_recovery_restarts_the_normal_period() {
        let mut c = Cadence::default();
        assert!(!c.accept(1, 2, true));
        assert!(c.select(Some(10)));
        assert!(!c.accept(10, 20, true));
        assert!(!c.select(Some(10)));
        assert!(c.select(None));
        assert!(c.select(Some(40)));
        assert!(!c.accept(11, 41, true));
        for (start, next) in [(42, 2050), (2050, 4060), (4060, 14070)] {
            let now = if start == 42 { 50 } else { start + 10 };
            assert!(c.accept(start, now, false));
            assert_eq!(c.due, next);
        }
        assert!(c.accept(14070, 14080, true));
        assert_eq!(c.due, 16080);
    }

    fn finish(view: &mut Monitor, now: u64) -> Dashboard {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        loop {
            let page = view.tick(now, Settings::default());
            if !view.worker.busy() {
                return page;
            }
            assert!(std::time::Instant::now() < deadline, "disc worker stalled");
            std::thread::yield_now();
        }
    }

    #[test]
    fn linked_view_discards_in_flight_answers_across_a_change_away_and_back() {
        use denon_client::{Power, Zone};
        use std::sync::mpsc;

        fn select(view: &mut Monitor, input: &str, now: u64) -> Dashboard {
            let receiver = &mut view.receiver.as_mut().unwrap().0;
            receiver.latest.record(
                denon_client::Reading {
                    zone: Zone {
                        power: Power::On,
                        db: Some(-45.0),
                        input: input.into(),
                        muted: Some(false),
                        mode: "Direct".into(),
                    },
                    signal: None,
                },
                now - 1,
                now,
                false,
            );
            view.tick(now, Settings::default())
        }

        let (tx, rx) = mpsc::channel();
        let mut view = Monitor {
            receiver: Some((
                Reader {
                    latest: Default::default(),
                    worker: Worker::new(|| |_| None).unwrap(),
                    recording: None,
                },
                "BD".into(),
            )),
            player: PlayerView::new(PlayerKind::Disc, 0),
            worker: Worker::new(move || move |()| rx.recv().unwrap()).unwrap(),
            cadence: Default::default(),
        };
        select(&mut view, "MPLAY", 10);
        view.tick(11, Settings::default());
        assert!(!view.worker.busy());
        select(&mut view, "BD", 20);
        view.tick(21, Settings::default());
        assert!(view.worker.busy());
        assert_eq!(select(&mut view, "MPLAY", 30).status, "Receiver only");
        select(&mut view, "BD", 40);
        // Deliver the old position and the fresh one. Only the new
        // request should be attached to the second visit to BD.
        for pos in [90000, 7000] {
            tx.send(Some(Reading {
                state: State::Playing,
                position_ms: Some(pos),
                duration_ms: Some(120000),
            }))
            .unwrap();
        }
        let page = finish(&mut view, 41);
        assert_eq!(page.status, "Disc  /  Playing");
        assert_eq!(page.extra_rows[1].1, "0:07");
        assert_eq!(page.face.volume, "-45.0");
        view.receiver.as_mut().unwrap().0.latest.failed("lost", 42);
        let lost = view.tick(43, Settings::default());
        assert!(!lost.connected && lost.face.progress.is_none());
        assert!(!view.worker.busy());
    }

    #[test]
    fn native_view_recovers_on_its_own_after_repeated_misses() {
        let mut view = Monitor {
            receiver: None,
            player: PlayerView::new(PlayerKind::Disc, 0),
            worker: Worker::new(|| {
                let mut failures = 0;
                move |()| {
                    failures += 1;
                    (failures > 3).then_some(Reading {
                        state: State::Paused,
                        position_ms: Some(35000),
                        duration_ms: None,
                    })
                }
            })
            .unwrap(),
            cadence: Default::default(),
        };
        for now in [1, 2001, 4001] {
            assert_eq!(finish(&mut view, now).status, "Disc unavailable");
        }
        view.tick(14000, Settings::default());
        assert!(!view.worker.busy());
        let back = finish(&mut view, 14001);
        assert_eq!(back.status, "Paused");
        assert_eq!(back.rows[1].1, "0:35");
        assert_eq!(view.cadence.due, 16001);
    }

    #[test]
    fn direct_view_forgets_title_on_failed_stopped_and_expired_reads() {
        let mut view = PlayerView::new(PlayerKind::Disc, 0);
        let mut reading = Reading {
            state: State::Playing,
            position_ms: Some(94_000),
            duration_ms: Some(3_600_000),
        };
        view.disc_reading(Some(reading), 100, 200);
        let d = view.snapshot(200, Settings::default());
        assert!(d.connected && d.face.playing && d.face.read_only());
        assert_eq!(d.rows[1].1, "1:34");
        assert_eq!(d.rows[3].1, "58:26");
        assert!(!view.snapshot(6100, Settings::default()).connected);
        reading.state = State::Paused;
        reading.duration_ms = None;
        view.disc_reading(Some(reading), 6500, 6510);
        let p = view.snapshot(6510, Settings::default());
        assert_eq!(p.status, "Paused");
        assert!(!p.face.playing && p.face.progress.is_none());
        assert_eq!(p.rows[3].1, "--");
        view.disc_reading(None, 6700, 6800);
        let lost = view.snapshot(6810, Settings::default());
        assert!(!lost.connected);
        assert_eq!(lost.status, "Disc unavailable");
        reading.state = State::Stopped;
        reading.position_ms = None;
        view.disc_reading(Some(reading), 7010, 7015);
        let menu = view.snapshot(7015, Settings::default());
        assert_eq!(menu.status, "Stopped");
        assert_eq!(menu.rows[1].1, "--");
    }
}
