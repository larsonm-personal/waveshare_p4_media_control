use super::*;
use puck_dial::model::{RemoteState, View};
use puck_room::Phase;
use puck_sim::hid::{Panel, Snapshot};

pub fn snapshot(panel: &Panel, now: u64) -> Dashboard {
    let host = &panel.room.run.host;
    let lan = host.connected();
    let Snapshot {
        face: f,
        labels: l,
        state: s,
    } = panel.describe(now);
    let hint = if f.view == View::Browser {
        if s.testing {
            "Simulated clicker. Volume keys are ignored."
        } else {
            "Offline pairing. All devices and codes are simulated."
        }
    } else if !lan && s.shield_keys {
        "Direct Shield navigation. Tap Done to stop."
    } else if !lan {
        if f.remote == RemoteState::Active {
            "Bluetooth media keys only. Exit remote to stop sending."
        } else {
            "Choose a remote on the dial. Volume and scenes are unavailable."
        }
    } else if s.held {
        "Release the clicker before sending another key."
    } else if f.controls.playback {
        "Tap the center or try Clicker tap. The dial controls the Denon."
    } else {
        "Pair a phone or Shield, then choose its scene."
    };
    Dashboard {
        face: f,
        hid_demo: Some(HidIndicators {
            lan,
            requesting: s.requesting,
            testing: s.testing,
            clicker_saved: s.clicker_saved,
            clicker_on: s.clicker_on,
            held: s.held,
            player_saved: s.player_saved,
            player_on: s.player_on,
            peer: l.peer,
            comparison: l.comparison,
        }),
        rows: [
            row("Denon", &l.input),
            row("Clicker", l.clicker),
            row("Key target", l.target),
            row("Last key", &l.last),
        ],
        status: l.status,
        note: l.note,
        retry: lan && host.status().phase == Phase::Failed,
        hint: hint.into(),
        ..Default::default()
    }
}
