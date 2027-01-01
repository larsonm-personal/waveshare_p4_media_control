use super::*;
use crate::receiver::fixture;
use denon_client::Power;
#[cfg(not(target_os = "espidf"))]
use denon_client::{Reading, reply, sample};
use puck_monitor::Monitor;

#[cfg(not(target_os = "espidf"))]
pub fn receiver() {
    capture(|runtime, frames, commands| {
        let mut d = Monitor::new(0, puck_config::files::factory_face());
        d.power.allow_sleep = false;
        let mut trace = Trace::start(runtime, d, frames);
        trace.input("");
        if commands.is_empty() {
            trace.exercise();
        } else {
            for line in commands {
                trace.input(line);
            }
        }
        trace.finish();
    })
}
impl Trace<'_, Monitor> {
    fn input(&mut self, line: &str) {
        let d = &mut self.dial;
        let dirty = match line {
            #[cfg(not(target_os = "espidf"))]
            "hold" => {
                d.begin(self.time);
                false
            }
            #[cfg(not(target_os = "espidf"))]
            "" | "disc" | "zone" | "large" | "player" | "release" | "standby" | "lost"
            | "timeout" => {
                if !d.pending() {
                    d.begin(self.time);
                }
                let reading = if matches!(line, "lost" | "timeout") {
                    None
                } else {
                    let data = match line {
                        "player" | "release" => sample::PLAYER,
                        "standby" => sample::STANDBY,
                        _ => sample::DISC,
                    };
                    let signal = match line {
                        "large" => reply::signal(&fixture::large()),
                        "" | "disc" => reply::signal(sample::INFO),
                        _ => None,
                    };
                    Some(Reading {
                        zone: reply::zone(data).unwrap(),
                        signal,
                    })
                };
                d.finish(reading, self.time, false);
                true
            }
            "b" => {
                d.power.screen = Mode::Dark;
                d.tick(self.time);
                true
            }
            "expire" => {
                self.time += 6000;
                d.tick(self.time);
                true
            }
            _ if line.starts_with("wait ") => {
                self.time += line[5..].parse::<u64>().unwrap_or_default().min(86_400_000);
                d.tick(self.time);
                true
            }
            _ if line.starts_with('k') => {
                self.view.turn(d, amount(line), self.time);
                true
            }
            _ => {
                if let Some((input, _, p)) = fixture::player(line, self.time + 1) {
                    self.time += 1;
                    d.observe(input, p, self.time);
                    true
                } else {
                    self.touch(line)
                }
            }
        };
        if dirty {
            self.draw();
        }
        self.report_monitor(line);
    }
    fn report_monitor(&mut self, _line: &str) {
        let f = &self.dial.face;
        let page = if f.screen == Mode::Dark {
            "Dark"
        } else if f.scrolling() {
            "Settings"
        } else {
            "Home"
        };
        let zone = self.dial.poll.current(self.time);
        let on = zone.is_some_and(|z| z.power == Power::On);
        let status = if on {
            "On"
        } else if zone.is_some() {
            "Standby"
        } else if f.warning {
            "Expired"
        } else {
            "Offline"
        };
        let mute = if !on || zone.and_then(|z| z.muted).is_none() {
            "--"
        } else if f.muted {
            "Muted"
        } else {
            "Unmuted"
        };
        let state = format!(
            "{} {page} {} {} {status} {mute} {} {}",
            self.revision,
            if on { &f.source } else { "--" },
            f.volume,
            f.list.first,
            if self.dial.pending() {
                "Pending"
            } else {
                "Idle"
            }
        );
        #[cfg(not(target_os = "espidf"))]
        {
            println!("{_line}|{state}");
            self.save();
        }
        #[cfg(target_os = "espidf")]
        self.report(&state);
    }
}

#[cfg(not(target_os = "espidf"))]
impl Trace<'_, Monitor> {
    fn exercise(&mut self) {
        self.read_only_while_polling();
        self.expire_and_recover();
        self.keep_display_preferences();
        self.large_status_reply();
        self.playback_clock();
    }

    fn read_only_while_polling(&mut self) {
        assert!(
            self.dial.face.source == "BD"
                && self.dial.face.volume == "-42.5"
                && !self.dial.face.muted
        );
        assert!(
            self.dial.face.detail == "PCM  2.0  48 kHz"
                && self.dial.face.video == "2160p HDR10 > 1080p"
        );
        assert!(
            self.dial.face.read_only()
                && !self.dial.face.controls.volume
                && !self.dial.face.controls.playback
                && self.dial.face.progress.is_none()
        );
        self.input("t 233 233");
        self.input("k 3");
        assert!(self.dial.face.volume == "-42.5" && !self.dial.face.playing);
        self.input("hold");
        self.input("t 233 411");
        assert!(self.dial.face.scrolling() && self.dial.pending());
        self.input("d 233 320");
        self.input("d 233 220");
        self.input("u 233 220");
        assert!(self.dial.face.list.position() == 100 && self.dial.face.settings.show_audio);
        self.input("k 1");
        self.input("t 233 411");
        assert!(
            !self.dial.face.scrolling() && self.dial.face.source == "BD" && self.dial.pending()
        );
        self.input("release");
        assert!(
            !self.dial.pending()
                && self.dial.face.source == "MPLAY"
                && self.dial.face.volume == "-43.0"
                && self.dial.face.muted
        );
        assert!(
            self.dial.face.detail.is_empty()
                && self.dial.face.video.is_empty()
                && self.dial.face.progress.is_none()
        );
    }

    fn expire_and_recover(&mut self) {
        self.input("lost");
        assert!(
            self.dial.face.source == "Main zone"
                && self.dial.face.volume == "--"
                && !self.dial.face.muted
                && self.dial.face.audio == "No data"
        );
        self.input("disc");
        self.input("hold");
        self.input("expire");
        assert!(self.dial.pending() && self.dial.face.warning && self.dial.face.volume == "--");
        self.input("release");
        assert!(
            !self.dial.pending()
                && self.dial.face.warning
                && self.dial.face.detail.is_empty()
                && self.dial.face.volume == "--"
        );
        self.input("player");
        assert!(
            !self.dial.face.warning && self.dial.face.muted && self.dial.face.volume == "-43.0"
        );
        self.input("standby");
        assert!(
            self.dial.face.audio == "Standby"
                && self.dial.face.volume == "--"
                && self.dial.face.source == "Main zone"
                && !self.dial.face.muted
        );
    }

    fn keep_display_preferences(&mut self) {
        self.input("disc");
        self.input("hold");
        self.input("t 233 411");
        self.input("release");
        assert!(
            self.dial.face.scrolling()
                && self.dial.face.list.position() == 80
                && self.dial.face.muted
        );
        self.input("k -1");
        self.input("t 233 263");
        self.input("t 233 411");
        self.input("disc");
        assert!(
            !self.dial.face.settings.show_audio
                && self.dial.face.audio.is_empty()
                && self.dial.face.detail.is_empty()
                && !self.dial.face.video.is_empty()
        );
        self.input("b");
        self.input("t 233 411");
        assert!(self.dial.face.screen == Mode::Awake && !self.dial.face.scrolling());
        self.input("timeout");
        assert!(
            self.dial.face.audio == "No data"
                && self.dial.face.volume == "--"
                && self.dial.face.video.is_empty()
        );
        self.input("disc");
        assert!(self.dial.face.volume == "-42.5" && !self.dial.face.settings.show_audio);
    }

    fn large_status_reply(&mut self) {
        // Clear the previous signal first, so a cached value can't mask a failed parse.
        assert_eq!(fixture::large().len(), 32 * 1024);
        self.input("player");
        assert!(self.dial.face.video.is_empty());
        self.input("large");
        assert!(self.dial.face.volume == "-42.5" && self.dial.face.video == "2160p HDR10 > 1080p");
        self.input("standby");
        assert!(self.dial.face.audio == "Standby" && self.dial.face.video.is_empty());
        self.input("large");
        assert!(
            self.dial.face.source == "BD"
                && !self.dial.face.muted
                && !self.dial.face.video.is_empty()
        );
    }

    fn playback_clock(&mut self) {
        self.input("movie");
        assert!(self.dial.face.percentage() == Some(40) && self.dial.face.time() == "-66:00");
        self.input("wait 1000");
        assert_eq!(self.dial.face.time(), "-66:00");
        self.input("player");
        assert!(self.dial.face.time().is_empty() && self.dial.face.muted);
        self.input("cast");
        assert!(
            self.dial.face.percentage() == Some(45)
                && self.dial.face.time() == "-1:28"
                && self.dial.face.media_format == "Cast  avc1, mp4a"
        );
        self.input("wait 1000");
        assert_eq!(self.dial.face.time(), "-1:27");
        self.input("paused");
        self.input("wait 1500");
        assert!(!self.dial.face.playing && self.dial.face.time() == "-1:28");
        self.input("live");
        assert!(
            self.dial.face.progress.is_none()
                && self.dial.face.time().is_empty()
                && self.dial.face.audio == "Playing  /  Live"
        );
        self.input("inactive");
        assert!(
            self.dial.face.media_format.is_empty()
                && self.dial.face.muted
                && !self.dial.face.playing
        );
    }
}

#[cfg(target_os = "espidf")]
pub(super) fn run(runtime: &Runtime) -> ! {
    use crate::{
        platform::{console::Console, task},
        receiver::loopback::{
            Loopback,
            monitor::{self, HELD, Scene},
        },
    };
    use std::sync::atomic::Ordering;

    let mut dial = Monitor::new(0, puck_config::files::factory_face());
    dial.power.allow_sleep = false;
    let mut trace = Trace::on_device(runtime, dial);
    let worker = Loopback::open(monitor::serve, |client, ()| client.read(), || {}).unwrap();
    let mut console = Console::default();
    let mut awaiting = true;
    trace.dial.begin(0);
    worker.send.send(()).unwrap();
    loop {
        let held = HELD.swap(false, Ordering::AcqRel);
        let reading = worker.receive.try_recv();
        let ready = reading.is_ok();
        if let Ok(result) = reading {
            trace.dial.finish(result, trace.time, false);
            trace.draw();
        }
        // Report a request blocked inside the HTTP server once. Continue
        // processing touch commands while its response is withheld.
        if awaiting && (held || ready) {
            trace.report_monitor("");
            awaiting = false;
        }
        if let Some(line) = console.poll() {
            if let Some(scene) = Scene::parse(&line)
                && !trace.dial.pending()
            {
                *worker.server.lock().unwrap() = scene;
                trace.dial.begin(trace.time);
                worker.send.send(()).unwrap();
                awaiting = true;
            } else if line == "release" && trace.dial.pending() {
                monitor::release();
                awaiting = true;
            } else {
                trace.input(&line);
            }
        }
        task::pause(1);
    }
}
