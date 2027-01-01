//! Classify the request before opening any files or equipment.
use super::*;
use puck_sim::TvLink;
use puck_tools::settings;
use std::path::{Path, PathBuf};
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PlayerKind {
    #[default]
    Cast,
    Disc,
    Heos,
}
impl PlayerKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Cast => "Cast",
            Self::Disc => "Disc",
            Self::Heos => "HEOS",
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub enum Mode {
    Room(TvLink),
    Hid,
    Observe,
    Player(PlayerKind),
    Panasonic {
        address: std::net::Ipv4Addr,
        input: Option<String>,
    },
    Watch {
        kind: PlayerKind,
        input: String,
    },
    Follow {
        cast: String,
        disc: String,
    },
    RoomDemo,
    Tv,
    TvDemo,
    ShieldDemo,
    Shield(Option<String>),
    Denon(Option<PathBuf>),
    Replay(PathBuf),
    DenonDemo,
    StepDemo,
    Step(f64),
    Catalog(PathBuf),
    Picker {
        database: Option<PathBuf>,
        library: Option<PathBuf>,
    },
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    None,
    Factory,
    Wheel,
    Connection,
    File(PathBuf),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Launch {
    pub mode: Mode,
    pub source: Source,
    pub title: &'static str,
    pub interval: u32,
}
impl Launch {
    fn new(mode: Mode, source: Source, title: &'static str) -> Self {
        let interval = match mode {
            Mode::DenonDemo => 25,
            Mode::Shield(Some(_)) => 40,
            Mode::Observe => 500,
            _ => 125,
        };
        Self {
            mode,
            source,
            title,
            interval,
        }
    }
    fn viewer(mode: Mode, title: &'static str, extra: &[&str]) -> Result<Self> {
        let source = match extra {
            [] => Source::None,
            ["--display", path] if !path.is_empty() => Source::File((*path).into()),
            _ => return Err("Expected an optional --display FILE.".into()),
        };
        Ok(Self::new(mode, source, title))
    }

    fn picker(args: &[&str]) -> Result<Self> {
        if !cfg!(feature = "beamhound") {
            return Err(
                "Reconfigure the simulator with PUCK_BEAMHOUND=ON for guided IR matching.".into(),
            );
        }
        let (database, library) = match args {
            ["--ir-picker-demo"] => (None, None),
            ["--ir-picker", db, extra @ ..] if !db.is_empty() && extra.len() <= 1 => (
                Some((*db).into()),
                extra.first().filter(|p| !p.is_empty()).map(PathBuf::from),
            ),
            _ => {
                return Err(
                    "Use --ir-picker-demo or --ir-picker FOLDER_OR_INDEX [LIBRARY].".into(),
                );
            }
        };
        Ok(Self::new(
            Mode::Picker { database, library },
            Source::Wheel,
            "Guided IR picker",
        ))
    }

    fn step(value: &str) -> Result<Self> {
        let db = value
            .parse::<f64>()
            .ok()
            .filter(|db| {
                *db < 0.0
                    && db.is_finite()
                    && value
                        .bytes()
                        .all(|b| b.is_ascii_digit() || matches!(b, b'-' | b'.'))
            })
            .ok_or("Use --denon-step with the current negative dB level.")?;
        Ok(Self::new(
            Mode::Step(db),
            Source::Connection,
            "Live Denon step trial",
        ))
    }

    pub fn parse(args: &[&str]) -> Result<Self> {
        use Mode::*;
        use Source::{Connection, Factory, File, Wheel};
        let room = Room(TvLink::Independent);
        let choice = match args {
            [] => Self::new(room, Wheel, "Media puck"),
            ["--observe"] => Self::new(Observe, Connection, "Home Assistant"),
            ["--denon"] => Self::new(Denon(None), Connection, "Denon"),
            ["--panasonic", host, extra @ ..] => {
                let address = host
                    .parse::<std::net::Ipv4Addr>()
                    .ok()
                    .filter(|ip| ip.is_private() || ip.is_link_local() || ip.is_loopback())
                    .ok_or("Use the local IPv4 address of one player.")?;
                if let ["--denon-input", input] = extra {
                    if input.trim().is_empty() {
                        return Err("Specify the exact receiver input.".into());
                    }
                    Self::new(
                        Panasonic {
                            address,
                            input: Some((*input).into()),
                        },
                        Connection,
                        "Denon and Panasonic",
                    )
                } else {
                    return Self::viewer(
                        Panasonic {
                            address,
                            input: None,
                        },
                        "Panasonic playback",
                        extra,
                    );
                }
            }
            ["--tv-feed"] => Self::new(Tv, Connection, "LG and Denon"),
            ["--shield-feed"] => Self::new(Shield(None), Source::None, "Paired Android TV remote"),
            ["--hid-demo"] => Self::new(Hid, Factory, "Offline Bluetooth media keys"),
            ["--ir-picker" | "--ir-picker-demo", ..] => return Self::picker(args),
            ["--config", file] if !file.is_empty() => {
                Self::new(room, File((*file).into()), "Offline settings preview")
            }
            ["--tv-link", value] => Self::new(
                Room(TvLink::parse(value)?),
                Factory,
                "Offline HDMI-CEC rehearsal",
            ),
            ["--ir-catalog", path] if !path.is_empty() => {
                Self::new(Catalog((*path).into()), Wheel, "Offline IR catalog")
            }
            ["--denon-record", path] if !path.is_empty() => {
                Self::new(Denon(Some((*path).into())), Connection, "Record Denon")
            }
            ["--denon-step", value] => return Self::step(value),
            ["--room-watch", cast, disc] if !cast.is_empty() && !disc.is_empty() => Self::new(
                Follow {
                    cast: cast.to_string(),
                    disc: disc.to_string(),
                },
                Connection,
                "Follow Denon input",
            ),
            ["--shield-feed", input] if !input.is_empty() && *input != "--display" => Self::new(
                Shield(Some(input.to_string())),
                Connection,
                "Paired Android TV remote",
            ),
            [opt @ ("--room-feed" | "--disc-feed" | "--heos-feed"), input]
                if !input.is_empty() && *input != "--display" =>
            {
                let (kind, title) = match *opt {
                    "--room-feed" => (PlayerKind::Cast, "Denon and Cast"),
                    "--disc-feed" => (PlayerKind::Disc, "Denon and disc"),
                    _ => (PlayerKind::Heos, "Denon and HEOS"),
                };
                Self::new(
                    Watch {
                        kind,
                        input: input.to_string(),
                    },
                    Connection,
                    title,
                )
            }
            ["--denon-replay", path, extra @ ..] if !path.is_empty() => {
                return Self::viewer(Replay((*path).into()), "Offline Denon replay", extra);
            }
            ["--denon-step-demo", extra @ ..] => {
                return Self::viewer(StepDemo, "Offline Denon step trial", extra);
            }
            ["--shield-demo", extra @ ..] => {
                return Self::viewer(ShieldDemo, "Offline Shield remote", extra);
            }
            ["--denon-demo", extra @ ..] => {
                return Self::viewer(DenonDemo, "Offline Denon demo", extra);
            }
            ["--room-demo", extra @ ..] => {
                return Self::viewer(RoomDemo, "Offline room monitor", extra);
            }
            ["--tv-demo", extra @ ..] => {
                return Self::viewer(TvDemo, "Offline TV and receiver", extra);
            }
            ["--cast-feed", extra @ ..] => {
                return Self::viewer(Player(PlayerKind::Cast), "Cast playback", extra);
            }
            ["--disc-feed", extra @ ..] => {
                return Self::viewer(Player(PlayerKind::Disc), "Disc playback", extra);
            }
            ["--heos-feed", extra @ ..] => {
                return Self::viewer(Player(PlayerKind::Heos), "HEOS playback", extra);
            }
            _ => {
                return Err(
                    "Invalid launch arguments. See README.md for simulator and viewer options."
                        .into(),
                );
            }
        };
        Ok(choice)
    }

    pub fn read(&self, path: &Path) -> Result<Json> {
        match &self.source {
            Source::None => Ok(Json::object()),
            Source::Factory => Ok((*puck_config::files::factory().wheel).clone()),
            Source::Wheel => settings::wheel(path),
            Source::File(file) => settings::read(file),
            Source::Connection if path.exists() => settings::read(path),
            Source::Connection => Err(
                "Copy config.example.json to config.local.json and configure the selected connection first.".into(),
            ),
        }
    }
}
pub fn config_path(exe: &Path) -> Result<PathBuf> {
    let dir = exe.parent().ok_or("Cannot locate executable.")?;
    if let Some(build) = dir.parent()
        && build.file_name().is_some_and(|s| s == "build")
        && let Some(project) = build.parent()
        && project.join("CMakeLists.txt").is_file()
    {
        return Ok(project.join(settings::LOCAL));
    }
    Ok(dir.join(settings::LOCAL))
}
#[cfg(test)]
mod tests {
    use super::*;
    fn launch(args: &[&str]) -> Launch {
        Launch::parse(args).unwrap()
    }
    #[test]
    fn panasonic_reads_only_the_selected_connection() {
        let direct = launch(&["--panasonic", "192.168.1.20"]);
        assert_eq!(direct.source, Source::None);
        assert!(matches!(direct.mode, Mode::Panasonic { input: None, .. }));
        let linked = launch(&["--panasonic", "10.0.0.25", "--denon-input", "BD"]);
        assert_eq!(linked.source, Source::Connection);
        assert!(matches!(linked.mode,Mode::Panasonic{input:Some(s),..} if s=="BD"));
        assert!(Launch::parse(&["--panasonic", "10.0.0.25", "--denon-input", " "]).is_err());
        for bad in [
            "",
            "http://10.0.0.20",
            "0.0.0.0",
            "224.0.0.1",
            "203.0.113.2",
            "10.0.0.20:80",
        ] {
            assert!(Launch::parse(&["--panasonic", bad]).is_err());
        }
    }

    #[test]
    fn files_are_opt_in() {
        assert_eq!(launch(&[]).source, Source::Wheel);
        let preview = launch(&["--config", "my wheel.json"]);
        assert!(matches!(preview.mode, Mode::Room(_)));
        assert_eq!(preview.source, Source::File("my wheel.json".into()));
        let rehearsal = launch(&["--tv-link", "both"]);
        assert_eq!(rehearsal.source, Source::Factory);
        assert_eq!(rehearsal.mode, Mode::Room(TvLink::Both));
        assert_eq!(launch(&["--hid-demo"]).source, Source::Factory);
        let ha = launch(&["--observe"]);
        assert_eq!(
            (ha.mode, ha.source, ha.interval),
            (Mode::Observe, Source::Connection, 500)
        );
        let replay = launch(&["--denon-replay", "zone.jsonl", "--display", "theme.json"]);
        assert_eq!(replay.mode, Mode::Replay("zone.jsonl".into()));
        assert_eq!(replay.source, Source::File("theme.json".into()));
        assert_eq!(
            launch(&["--denon-replay", "zone.jsonl"]).source,
            Source::None
        );
        let record = launch(&["--denon-record", "test log.jsonl"]);
        assert_eq!(record.mode, Mode::Denon(Some("test log.jsonl".into())));
        assert_eq!(record.source, Source::Connection);
        assert_eq!(launch(&["--denon"]).mode, Mode::Denon(None));
        let step = launch(&["--denon-step", "-45.5"]);
        assert_eq!(
            (step.mode, step.source),
            (Mode::Step(-45.5), Source::Connection)
        );
        assert_eq!(launch(&["--denon-demo"]).interval, 25);
    }
    #[test]
    fn standalone_and_linked_feeds() {
        for flag in [
            "--cast-feed",
            "--shield-feed",
            "--shield-demo",
            "--tv-demo",
            "--room-demo",
            "--denon-step-demo",
        ] {
            assert_eq!(launch(&[flag]).source, Source::None);
        }
        let disc = launch(&["--disc-feed", "--display", "disc.json"]);
        assert_eq!(disc.mode, Mode::Player(PlayerKind::Disc));
        assert_eq!(disc.source, Source::File("disc.json".into()));
        let heos = launch(&["--heos-feed", "HEOS Music"]);
        assert_eq!(heos.source, Source::Connection);
        assert_eq!(
            heos.mode,
            Mode::Watch {
                kind: PlayerKind::Heos,
                input: "HEOS Music".into(),
            }
        );
        assert_eq!(
            launch(&["--room-watch", "Media Player", "BD"]).mode,
            Mode::Follow {
                cast: "Media Player".into(),
                disc: "BD".into()
            }
        );
        let shield = launch(&["--shield-feed", "Media Player"]);
        assert_eq!((shield.source, shield.interval), (Source::Connection, 40));
        assert_eq!(launch(&["--tv-feed"]).source, Source::Connection);
        let catalog = launch(&["--ir-catalog", "menu.json"]);
        assert_eq!(catalog.mode, Mode::Catalog("menu.json".into()));
        assert_eq!(catalog.source, Source::Wheel);
        let picker = ["--ir-picker", "remote.bin", "keys.json"];
        if cfg!(feature = "beamhound") {
            assert_eq!(
                launch(&["--ir-picker-demo"]).mode,
                Mode::Picker {
                    database: None,
                    library: None
                }
            );
            assert_eq!(
                launch(&picker).mode,
                Mode::Picker {
                    database: Some("remote.bin".into()),
                    library: Some("keys.json".into())
                }
            );
            assert_eq!(launch(&picker).source, Source::Wheel);
        } else {
            assert!(
                Launch::parse(&picker).is_err() && Launch::parse(&["--ir-picker-demo"]).is_err()
            );
        }
    }
    #[test]
    fn reject_ambiguous_requests() {
        let invalid: &[&[&str]] = &[
            &["--config", ""],
            &["--tv-link", "invalid"],
            &["--denon-step", "-40dB"],
            &["--denon-replay", "zone.jsonl", "--display"],
            &["--disc-feed", "--display"],
            &["--shield-feed", "--display"],
            &["--room-watch", "Cast"],
            &["--denon-demo", "--denon-step", "-40"],
        ];
        for args in invalid {
            assert!(Launch::parse(args).is_err(), "{args:?}");
        }
    }
}
