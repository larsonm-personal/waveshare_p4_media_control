//! Synthetic responses used by the display trials and desktop replays.
use denon_client::sample;
use puck_dial::model::Playback;
use puck_monitor::Player;

pub fn player(line: &str, time: u64) -> Option<(&'static str, &'static str, Player)> {
    let mut p = Player {
        clock: Playback {
            sampled_at: time,
            ..Default::default()
        },
        ..Default::default()
    };
    let (input, label) = match line {
        "movie" => {
            p.clock.position = 2640000;
            p.clock.duration = 6600000;
            p.clock.playing = true;
            p.status = "Playing".into();
            ("BD", "Disc position")
        }
        "inactive" => {
            p.inactive = true;
            ("MPLAY", "Cast HDMI inactive")
        }
        "live" => {
            p.clock.playing = true;
            p.status = "Playing".into();
            p.notice = "Live".into();
            p.format = "Cast  video/webm".into();
            ("MPLAY", "Cast live")
        }
        "cast" | "paused" => {
            let playing = line == "cast";
            p.clock.position = 72000;
            p.clock.duration = 160000;
            p.clock.playing = playing;
            p.rate = 1.0;
            p.status = if playing { "Playing" } else { "Paused" }.into();
            p.format = "Cast  avc1, mp4a".into();
            (
                "MPLAY",
                if playing {
                    "Cast playing"
                } else {
                    "Cast paused"
                },
            )
        }
        _ => return None,
    };
    Some((input, label, p))
}

pub fn large() -> Vec<u8> {
    let xml = std::str::from_utf8(sample::INFO).unwrap();
    let at = xml.find("<param").unwrap();
    let mut out = Vec::with_capacity(32768);
    out.extend_from_slice(&xml.as_bytes()[..at]);
    for i in 0..240 {
        out.extend_from_slice(
            format!("<param name=\"extra{i}\">{}</param>", "x".repeat(96)).as_bytes(),
        );
    }
    let rest = &xml.as_bytes()[at..];
    out.resize(32768 - rest.len(), b' ');
    out.extend_from_slice(rest);
    out
}
