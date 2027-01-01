//! Read-only monitors. The Shield stream also supports a single button
//! request, gated by the revision that reached the desktop window.
mod disc;
use super::*;
use denon_client::{Reading, Zone};
use puck_monitor::Poll;
use recording::Recording;
use views::{PlayerView, RoomWatch, ShieldRemote, TvView};

pub trait Pipe {
    // None is a closed stream. A count of zero just means no bytes yet.
    fn read(&mut self, out: &mut [u8]) -> Option<usize>;
    fn write(&mut self, line: &str) -> bool;
}

struct Reader {
    latest: Poll,
    worker: Worker<Option<Zone>, Option<Reading>>,
    recording: Option<Recording>,
}
impl Reader {
    fn new(doc: &Json) -> Result<Self> {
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
            recording: None,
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

// The receiver-backed variants own a reader. A standalone player never
// creates a receiver connection. A Shield can run in either mode.
enum Stream {
    Player(PlayerView),
    Disc(Box<disc::Monitor>),
    Shield {
        remote: ShieldRemote,
        reader: Option<Box<Reader>>,
    },
    Receiver {
        reader: Box<Reader>,
        view: ReceiverView,
    },
}

enum ReceiverView {
    Zone,
    Tv(TvView),
    Player { player: PlayerView, input: String },
    Follow(RoomWatch),
}

fn read_player(player: &mut PlayerView, pipe: &mut impl Pipe, now: u64) {
    let mut buffer = [0; 4096];
    match pipe.read(&mut buffer) {
        Some(n) => player.feed(&buffer[..n], now),
        None => player.finish(),
    }
}

impl ReceiverView {
    fn tick(
        &mut self,
        poll: &Poll,
        now: u64,
        settings: Settings,
        pipe: &mut impl Pipe,
    ) -> Dashboard {
        match self {
            Self::Zone => views::monitor(poll, now, settings),
            Self::Player { player, input } => {
                read_player(player, pipe, now);
                views::room_dashboard(poll, player, input, now, settings)
            }
            Self::Tv(tv) => {
                let mut buffer = [0; 4096];
                match pipe.read(&mut buffer) {
                    Some(n) => tv.feed(&buffer[..n], now),
                    None => tv.finish(),
                }
                tv.snapshot(poll, now, settings)
            }
            Self::Follow(watch) => {
                if let Some(line) = watch.update(poll, now)
                    && !pipe.write(&line)
                {
                    watch.player.finish();
                } else {
                    read_player(&mut watch.player, pipe, now);
                }
                watch.snapshot(poll, now, settings)
            }
        }
    }
}

pub struct Monitor(Stream);

impl Monitor {
    pub fn new(mode: &Mode, doc: &Json) -> Result<Self> {
        let linked = |view| -> Result<Self> {
            Ok(Self(Stream::Receiver {
                reader: Box::new(Reader::new(doc)?),
                view,
            }))
        };
        match mode {
            Mode::Panasonic { address, input } => Ok(Self(Stream::Disc(Box::new(
                disc::Monitor::new(*address, input.as_deref(), doc)?,
            )))),
            Mode::Player(kind) => Ok(Self(Stream::Player(PlayerView::new(*kind, 0)))),
            Mode::Watch { kind, input } => linked(ReceiverView::Player {
                player: PlayerView::new(*kind, 0),
                input: input.clone(),
            }),
            Mode::Follow { cast, disc } => {
                linked(ReceiverView::Follow(RoomWatch::new(cast, disc)?))
            }
            Mode::Tv => linked(ReceiverView::Tv(TvView::default())),
            Mode::ShieldDemo => Ok(Self(Stream::Shield {
                remote: ShieldRemote::new(true, ""),
                reader: None,
            })),
            Mode::Shield(input) => {
                let reader = if input.is_some() {
                    Some(Box::new(Reader::new(doc)?))
                } else {
                    None
                };
                Ok(Self(Stream::Shield {
                    remote: ShieldRemote::new(false, input.as_deref().unwrap_or_default()),
                    reader,
                }))
            }
            Mode::Denon(recording) => {
                let mut reader = Box::new(Reader::new(doc)?);
                if let Some(path) = recording {
                    reader.recording = Some(Recording::new(path)?);
                }
                Ok(Self(Stream::Receiver {
                    reader,
                    view: ReceiverView::Zone,
                }))
            }
            _ => Err("Expected a monitor.".into()),
        }
    }

    pub fn shield(&mut self) -> Option<&mut ShieldRemote> {
        match &mut self.0 {
            Stream::Shield { remote, .. } => Some(remote),
            _ => None,
        }
    }

    pub fn remote(&self) -> bool {
        matches!(self.0, Stream::Shield { .. })
    }

    pub fn tick(&mut self, now: u64, settings: Settings, pipe: &mut impl Pipe) -> Dashboard {
        match &mut self.0 {
            Stream::Disc(disc) => disc.tick(now, settings),
            Stream::Player(player) => {
                read_player(player, pipe, now);
                player.snapshot(now, settings)
            }
            Stream::Receiver { reader, view } => {
                reader.finish(now, true);
                let mut frame = view.tick(&reader.latest, now, settings, pipe);
                if let Some(recorder) = &reader.recording {
                    recorder.label(&mut frame);
                }
                reader.start(now, false);
                frame
            }
            Stream::Shield { remote, reader } => {
                if let Some(avr) = reader {
                    avr.finish(now, false);
                }
                if !remote.demo() {
                    let mut buffer = [0; 4096];
                    match pipe.read(&mut buffer) {
                        Some(n) => remote.feed(&buffer[..n], now),
                        None => remote.finish(),
                    }
                }
                if let Some(avr) = reader {
                    if let Some(request) = remote.update_input(&avr.latest, now)
                        && !pipe.write(&request)
                    {
                        remote.finish();
                    }
                    avr.start(now, remote.checking());
                }
                remote.snapshot(now)
            }
        }
    }
}
