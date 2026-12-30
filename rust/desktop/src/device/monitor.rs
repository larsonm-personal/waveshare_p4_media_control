//! Read-only monitors. The Shield stream also supports a single button
//! request, gated by the revision that reached the desktop window.
use super::*;
use media_clients::denon::{Reading, Zone};
use puck_product::receiver::Poll;
use recording::Recording;
use views::{PlayerView, RoomWatch, ShieldRemote, TvView};

pub trait Pipe {
    // None is a closed stream. A count of zero just means no bytes yet.
    fn read(&mut self, out: &mut [u8]) -> Option<usize>;
    fn write(&mut self, line: &str) -> bool;
}
fn stream(pipe: &mut impl Pipe, command: Option<String>, data: &mut [u8]) -> Option<usize> {
    if let Some(line) = command
        && !pipe.write(&line)
    {
        return None;
    }
    pipe.read(data)
}

struct Reader {
    latest: Poll,
    worker: Worker<Option<Zone>, Option<Reading>>,
    recording: Option<Recording>,
}
impl Reader {
    fn new(doc: &Json, recording: Option<Recording>) -> Result<Self> {
        let connection = Connection::read(doc)?;
        let worker = Worker::new(move || {
            let mut avr = connection.open();
            move |details: Option<Zone>| match details {
                Some(previous) => avr.details(&previous),
                None => avr.read_zone().map(|zone| Reading { zone, signal: None }),
            }
        })?;
        Ok(Self {
            latest: Poll::default(),
            worker,
            recording,
        })
    }
    fn finish(&mut self, now: u64, details: bool) {
        if let Some((start, answer)) = self.worker.take() {
            let sample = answer.flatten();
            if let Some(recorder) = &mut self.recording {
                recorder.append(sample.as_ref(), start, now);
            }
            if let Some(r) = sample {
                self.latest.record(r, start, now, details);
            } else {
                self.latest.failed("Receiver unavailable", now);
            }
        }
    }
    fn start(&mut self, now: u64, verify: bool) {
        if !self.worker.busy() && (verify || self.latest.due(now)) {
            self.worker.launch(self.latest.details().cloned(), now);
        }
    }
}
enum Stream {
    Receiver,
    Player(PlayerView, String),
    Room(RoomWatch),
    Tv(TvView),
    Shield(ShieldRemote),
}
pub struct Monitor {
    reader: Option<Reader>,
    stream: Stream,
}
impl Monitor {
    pub fn new(mode: &Mode, doc: &Json) -> Result<Self> {
        use Stream::*;
        let (stream, linked) = match mode {
            Mode::Player(kind) => (Player(PlayerView::new(*kind, 0), String::new()), false),
            Mode::Watch {
                input,
                disc: Some(disc),
                ..
            } => (Room(RoomWatch::new(input, disc)?), true),
            Mode::Watch { kind, input, .. } => {
                (Player(PlayerView::new(*kind, 0), input.clone()), true)
            }
            Mode::Tv => (Tv(TvView::default()), true),
            Mode::ShieldDemo => (Shield(ShieldRemote::new(true, "")), false),
            Mode::Shield(input) => (
                Shield(ShieldRemote::new(false, input.as_deref().unwrap_or(""))),
                input.is_some(),
            ),
            Mode::Denon(_) => (Receiver, true),
            _ => return Err("Expected a monitor.".into()),
        };
        let reader = if linked {
            let mut reader = Reader::new(doc, None)?;
            if let Mode::Denon(Some(file)) = mode {
                reader.recording = Some(Recording::new(file)?);
            }
            Some(reader)
        } else {
            None
        };
        Ok(Self { stream, reader })
    }
    pub fn shield(&mut self) -> Option<&mut ShieldRemote> {
        if let Stream::Shield(s) = &mut self.stream {
            Some(s)
        } else {
            None
        }
    }
    pub fn remote(&self) -> bool {
        matches!(self.stream, Stream::Shield(_))
    }
    pub fn tick(&mut self, now: u64, settings: Settings, pipe: &mut impl Pipe) -> Dashboard {
        let details = !self.remote();
        if let Some(receiver) = &mut self.reader {
            receiver.finish(now, details);
        }
        let poll = self.reader.as_ref().map(|reader| &reader.latest);
        let mut buffer = [0; 4096];
        let mut verify = false;
        let mut d = match &mut self.stream {
            Stream::Receiver => views::monitor(poll.unwrap(), now, settings),
            Stream::Shield(remote) => {
                if !remote.demo() {
                    if let Some(n) = pipe.read(&mut buffer) {
                        remote.feed(&buffer[..n], now);
                    } else {
                        remote.finish();
                    }
                }
                if let Some(p) = poll
                    && let Some(request) = remote.update_input(p, now)
                    && !pipe.write(&request)
                {
                    remote.finish();
                }
                verify = remote.checking();
                remote.snapshot(now)
            }
            Stream::Room(watch) => {
                let poll = poll.unwrap();
                if let Some(n) = stream(pipe, watch.update(poll, now), &mut buffer) {
                    watch.player.feed(&buffer[..n], now);
                } else {
                    watch.player.finish();
                }
                watch.snapshot(poll, now, settings)
            }
            Stream::Tv(tv) => {
                if let Some(n) = pipe.read(&mut buffer) {
                    tv.feed(&buffer[..n], now);
                } else {
                    tv.finish();
                }
                tv.snapshot(poll.unwrap(), now, settings)
            }
            Stream::Player(player, input) => {
                if let Some(n) = pipe.read(&mut buffer) {
                    player.feed(&buffer[..n], now);
                } else {
                    player.finish();
                }
                if let Some(p) = poll {
                    views::room_dashboard(p, player, input, now, settings)
                } else {
                    player.snapshot(now, settings)
                }
            }
        };
        if let Some(reader) = &mut self.reader {
            if let Some(recorder) = &reader.recording {
                recorder.label(&mut d);
            }
            reader.start(now, verify);
        }
        d
    }
}
