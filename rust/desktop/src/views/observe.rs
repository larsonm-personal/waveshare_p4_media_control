//! Read-only Home Assistant monitor. Position samples carry wall-clock
//! time, while retries and expiry use the monotonic polling clock.
use super::*;
use crate::observation::{Endpoint, Role, Source};
use media_clients::assistant::{MAX_ATTEMPTS, Outcome, ReadError, State};
use puck_policy::model::{Face, Playback};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

fn active(s: &State) -> bool {
    matches!(
        s.state.as_str(),
        "on" | "idle" | "playing" | "paused" | "buffering"
    )
}
fn source(s: &State) -> &str {
    if active(s) && !s.source.is_empty() {
        &s.source
    } else {
        &s.state
    }
}
fn receiver(d: &mut Dashboard, s: &State) {
    d.rows[0].1 = source(s).into();
    d.note = format!("Main zone   /   {}", s.state);
    let f = &mut d.face;
    if !active(s) {
        f.audio.clone_from(&s.state);
        return;
    }
    f.source = source(s).into();
    if let Some(v) = s.volume {
        f.level = (v * 100.).round() as i32;
        f.volume = f.level.to_string();
        f.units = "%".into();
    }
    f.muted = s.muted.unwrap_or_default();
    f.audio = if f.settings.show_audio && !s.sound_mode.is_empty() {
        format!("Mode  {}", s.sound_mode)
    } else {
        String::new()
    };
}
fn age(stamp: &str, utc: u64) -> u64 {
    if !stamp.ends_with('Z') && !stamp.ends_with("+00:00") {
        return 0;
    }
    let Ok(when) = OffsetDateTime::parse(stamp, &Rfc3339) else {
        return 0;
    };
    let Ok(secs) = u64::try_from(when.unix_timestamp()) else {
        return 0;
    };
    utc.saturating_sub(secs).saturating_mul(1000)
}
fn player(f: &mut Face, s: &State, utc: u64) {
    if active(s) {
        f.detail.clone_from(&s.title);
    }
    let Some(media) = &s.media else {
        return;
    };
    let playing = s.state == "playing";
    if !playing && !matches!(s.state.as_str(), "paused" | "buffering") {
        return;
    }
    let elapsed = if playing {
        age(&media.updated_at, utc)
    } else {
        0
    };
    f.show_playback(
        Playback {
            position: media.position,
            duration: media.duration,
            sampled_at: 0,
            playing,
        },
        elapsed,
    );
}
fn fault(d: &mut Dashboard, item: &Source) {
    let name = match item.role {
        Role::Receiver => "Denon",
        Role::Tv => "LG",
        Role::Player => "Player",
        Role::Plug => "Switch",
    };
    let entity = &item.entity;
    let outcome = entity.timer.outcome();
    let why = entity.error().unwrap_or(ReadError::Expired).to_string();
    d.fault = true;
    if outcome == Outcome::StopSession {
        d.connected = false;
        d.retry = false;
        d.status = why;
        d.note = "Polling stopped. Check settings.".into();
    } else {
        d.status = format!("{name} unavailable");
        d.note = why;
        let count = entity.timer.failures();
        if outcome == Outcome::Retry {
            d.note
                .push_str(&format!("  /  Try {} of {MAX_ATTEMPTS}", count + 1));
        }
        if entity.timer.exhausted() {
            d.note.push_str(&format!("  /  {count} attempts"));
        } else if outcome == Outcome::StopEntity {
            d.note.push_str("  /  Read stopped");
        }
    }
    d.face.notice.clone_from(&d.status);
    d.face.warning = true;
}

pub fn observed(ep: &Endpoint, now: u64, utc_seconds: u64, settings: Settings) -> Dashboard {
    let mut d = Dashboard {
        face: Face {
            settings,
            observer: "HOME ASSISTANT".into(),
            source: "Denon".into(),
            audio: "No data".into(),
            ..Default::default()
        },
        rows: [
            row("Denon", "Unknown"),
            row("LG webOS", "Unknown"),
            row("Player", "Not set"),
            row("Subwoofers", "Not set"),
        ],
        status: "Connecting".into(),
        note: "No device commands sent".into(),
        ..Default::default()
    };
    let mut plugs = 0;
    let mut on = 0;
    let mut known = true;
    let mut pending = false;
    let mut failed = None;
    for item in &ep.sources {
        let e = &item.entity;
        let reading = e.current(now);
        if e.timer.outcome() == Outcome::Pending {
            pending = true;
        } else if reading.is_none()
            && (failed.is_none() || e.timer.outcome() == Outcome::StopSession)
        {
            failed = Some(item);
        }
        d.connected |= reading.is_some();
        d.retry |= e.timer.exhausted();
        match (item.role, reading) {
            (Role::Receiver, Some(s)) => receiver(&mut d, s),
            (Role::Tv, Some(s)) => d.rows[1].1 = source(s).into(),
            (Role::Player, sample) => {
                d.rows[2].1 = sample.map_or("Unknown", |s| s.state.as_str()).into();
                if let Some(s) = sample {
                    player(&mut d.face, s, utc_seconds);
                }
            }
            (Role::Plug, sample) => {
                plugs += 1;
                match sample.map(|s| s.state.as_str()) {
                    Some("on") => on += 1,
                    Some("off") => (),
                    _ => known = false,
                }
            }
            _ => (),
        }
    }
    if plugs > 0 {
        d.rows[3].1 = if known {
            format!("{on} / {plugs} on")
        } else {
            "Unknown".into()
        };
    }
    if let Some(item) = failed {
        fault(&mut d, item);
    } else if pending {
        d.face.notice = "Connecting".into();
    } else {
        d.status = "Connected".into();
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn position_uses_utc_sample() {
        for stamp in ["1970-01-01T00:00:02Z", "1970-01-01T00:00:02.400+00:00"] {
            assert_eq!(age(stamp, 8), 6000);
            assert_eq!(age(stamp, 1), 0);
        }
        for stamp in ["1970-01-01T00:00:02+01:00", "wrong", "1969-12-31T23:59:59Z"] {
            assert_eq!(age(stamp, 8), 0);
        }
    }
}
