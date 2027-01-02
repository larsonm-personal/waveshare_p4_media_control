//! Pairing lives on the private LVGL layer. The shared dial, USB and
//! browser input vocabulary never contain the prompt or its controls.
pub(super) mod report;
use super::*;
use crate::device::bluetooth::pairing::{Method, Page, Pairing, Request};
use hid::radio;
use hid_input::media_keys::{NEXT, PLAY_PAUSE, PREVIOUS};
use puck_profiles::devices::input::{Binding, Kind};

fn name(action: u16) -> &'static str {
    match action {
        NEXT => "Next",
        PREVIOUS => "Previous",
        PLAY_PAUSE => "Play/Pause",
        _ => "Unsupported",
    }
}

fn clicker(card: &Card, guard: &DisplayLock, button: u16, action: u16) {
    card.label(guard, -50, 20, &format!("Button: {}", name(button)));
    card.button(guard, 2, (0, 10), 286, &format!("Send {}", name(action)));
    card.label(guard, 62, 18, "Tap to change action");
}

#[derive(Default)]
pub(super) struct Dialog {
    pairing: Pairing,
    seconds: u64,
}

impl Dialog {
    pub(super) fn active(&self) -> bool {
        !matches!(self.pairing.page(), Page::Closed)
    }
}

impl Room {
    #[cfg(any(feature = "ble-input", feature = "hid-trial"))]
    pub(super) fn open_bluetooth(&mut self) {
        hid::suspend(&mut self.hid);
        let setup = &mut self.bluetooth.pairing;
        let saved = &self.settings.saved;
        if self.hid.revoked() {
            setup.removal_pending(now());
        } else {
            match (saved.pending_unbond(&Nvs), saved.input_binding(&Nvs)) {
                (Ok(Some(_)), _) => setup.removal_pending(now()),
                (Ok(None), Ok(binding)) => setup.manage(binding, now()),
                _ => setup.message("Check private storage", now()),
            }
        }
        self.draw_bluetooth();
    }

    pub(super) fn bluetooth_input(&mut self, pressed: Option<usize>) {
        let t = now();
        let setup = &mut self.bluetooth.pairing;
        let event = radio::next();
        let mut changed = setup.expire(t);
        if pressed == Some(0) {
            setup.tap(0, t);
            changed = true;
        } else if !changed {
            match event {
                Ok(Some((scan, event))) => changed = setup.receive(scan, event, t),
                Ok(None) => {}
                Err(()) => {
                    setup.fail("Connection interrupted", t);
                    changed = true;
                }
            }
            // Never transfer a click to a newly arrived prompt.
            if let Some(id) = pressed
                && (!changed || matches!(setup.page(), Page::Scan(..)))
            {
                changed = self.bluetooth_button(id, t);
            }
        }
        let setup = &self.bluetooth.pairing;
        if changed {
            if matches!(
                setup.page(),
                Page::Closed | Page::Failed(_) | Page::Message(_) | Page::RetryRemoval
            ) {
                radio::issue(Request::Stop);
            }
            if matches!(setup.page(), Page::Closed) {
                self.dismiss_card();
            } else {
                self.draw_bluetooth();
            }
        } else if self.bluetooth.seconds != setup.seconds(t) {
            self.bluetooth.seconds = setup.seconds(t);
            self.card
                .countdown(&DisplayLock::take(), self.bluetooth.seconds);
        }
    }

    // Only called with a local click from the current private panel.
    // Commit and contact the stack before taking the display lock.
    fn bluetooth_button(&mut self, id: usize, t: u64) -> bool {
        let setup = &mut self.bluetooth.pairing;
        let saved = &mut self.settings.saved;
        let message = match (setup.page(), id) {
            (Page::Ready(_), 2) => return setup.cycle_action(),
            (Page::Ready(review), 1) if review.tested.is_some() => {
                let Some(peer) = radio::peer() else {
                    setup.fail("Connection lost", t);
                    return true;
                };
                if setup.save(saved, &Nvs, peer, now()).is_err() {
                    setup.message("Input not saved", t);
                    return true;
                }
                "Input saved"
            }
            (Page::Edit { action, .. }, 1) => {
                if saved.change_clicker(&Nvs, *action).is_err() {
                    setup.message("Action not saved", t);
                    return true;
                }
                "Action saved"
            }
            (Page::Forget, 1) | (Page::RetryRemoval, 1)
                if self.hid.revoked() || matches!(setup.page(), Page::Forget) =>
            {
                if self.hid.forget(saved, &Nvs, hid::release).is_err() {
                    setup.removal_pending(t);
                    return true;
                }
                "Input forgotten"
            }
            (Page::RetryRemoval, 1) => "Old bond removed",
            _ => {
                let Some(request) = setup.tap(id, t) else {
                    return false;
                };
                radio::issue(request);
                return true;
            }
        };
        Media::sync();
        // This also retires the previous identity on replacement. Never
        // roll back the local decision if the Bluetooth stack refuses.
        match saved.pending_unbond(&Nvs) {
            Ok(None) => {}
            Ok(Some(old)) if radio::remove(old) && saved.confirm_unbond(&Nvs, old).is_ok() => {
                Media::sync()
            }
            _ => {
                setup.removal_pending(now());
                return true;
            }
        }
        setup.message(message, now());
        true
    }

    fn draw_bluetooth(&mut self) {
        let guard = DisplayLock::take();
        let title = match self.bluetooth.pairing.page() {
            Page::Closed => return,
            Page::Choose => "Bluetooth input",
            Page::Manage(Binding::Keyboard) => "Saved keyboard",
            Page::Manage(Binding::Clicker { .. }) => "Saved clicker",
            Page::Edit { .. } => "Button action",
            Page::Forget => "Forget input?",
            Page::RetryRemoval => "Removal incomplete",
            Page::Message(_) => "Bluetooth",
            Page::Scan(Kind::Keyboard, _) => "Find keyboard",
            Page::Scan(Kind::Clicker, _) => "Find clicker",
            Page::Connecting(_) => "Connecting",
            Page::Confirm(..) => "Pair this input?",
            Page::Waiting(..) => "Pairing",
            Page::Ready(review) if review.tested.is_some() => "Input tested",
            Page::Ready(_) => "Link verified",
            Page::Failed(_) => "Pairing stopped",
        };
        self.begin_card(&guard, title);
        let card = &mut self.card;
        self.bluetooth.seconds = self.bluetooth.pairing.seconds(now());
        card.countdown(&guard, self.bluetooth.seconds);
        match self.bluetooth.pairing.page() {
            Page::Closed => {}
            Page::Choose => {
                card.label(&guard, -60, 18, "Choose an input to search for");
                card.button(&guard, 1, (0, -6), 260, "Keyboard");
                card.button(&guard, 2, (0, 64), 260, "Clicker");
                card.button(&guard, 0, (0, 136), 170, "Cancel");
            }
            Page::Scan(_, rows) => {
                if rows.is_empty() {
                    card.label(&guard, -18, 20, "Searching nearby...");
                    card.label(&guard, 26, 18, "Put the input in pairing mode");
                }
                for (index, row) in rows.iter().enumerate() {
                    card.button(
                        &guard,
                        index + 1,
                        (0, -50 + index as i32 * 68),
                        324,
                        &row.label,
                    );
                }
                card.button(&guard, 0, (0, 156), 168, "Cancel");
            }
            Page::Connecting(target) => {
                card.label(&guard, -32, 20, &target.device.label);
                card.label(&guard, 18, 18, "Waiting for pairing method");
                card.button(&guard, 0, (0, 117), 186, "Cancel");
            }
            Page::Confirm(target, _, method) | Page::Waiting(target, _, method) => {
                let waiting = matches!(self.bluetooth.pairing.page(), Page::Waiting(..));
                card.label(&guard, -62, 20, &target.device.label);
                if let Some(digits) = method.digits() {
                    card.label(&guard, -14, 32, &digits);
                    let hint = match (method, waiting) {
                        (Method::Display(_), false) => "Tap Pair, then type this code",
                        (Method::Display(_), true) => "Type the code and press Enter",
                        (_, false) => "Do both codes match?",
                        (_, true) => "Waiting for the other device",
                    };
                    card.label(&guard, 41, 18, hint);
                } else {
                    card.label(&guard, -10, 20, "No code to compare");
                    card.label(
                        &guard,
                        38,
                        18,
                        if waiting {
                            "Waiting for the other device"
                        } else {
                            "Pair only your nearby input"
                        },
                    );
                }
                if waiting {
                    card.button(&guard, 0, (0, 117), 186, "Cancel");
                } else {
                    card.choice(
                        &guard,
                        if matches!(method, Method::Compare(_)) {
                            "Match"
                        } else {
                            "Pair"
                        },
                    );
                }
            }
            Page::Ready(review) => match review.tested {
                None => {
                    let instruction = match review.kind {
                        Kind::Keyboard => "Press a key to test",
                        Kind::Clicker => "Press one media button",
                    };
                    card.label(&guard, -38, 20, "Release all keys first");
                    card.label(&guard, 8, 20, instruction);
                    card.label(&guard, 54, 18, "No command will be sent");
                    card.button(&guard, 0, (0, 117), 186, "Cancel");
                }
                Some(binding) => {
                    match binding {
                        Binding::Keyboard => {
                            card.label(&guard, -35, 20, "Key received");
                            card.label(&guard, 15, 18, "Edit shortcuts in Webmin");
                        }
                        Binding::Clicker { button, action } => {
                            clicker(card, &guard, button, action)
                        }
                    }
                    card.choice(
                        &guard,
                        if self.bluetooth.pairing.replacing() {
                            "Replace"
                        } else {
                            "Save"
                        },
                    );
                }
            },
            Page::Manage(binding) => {
                match binding {
                    Binding::Keyboard => card.label(&guard, -47, 18, "Edit shortcuts in Webmin"),
                    Binding::Clicker { action, .. } => card.button(
                        &guard,
                        3,
                        (0, -50),
                        294,
                        &format!("Action: {}", name(*action)),
                    ),
                }
                card.button(&guard, 1, (0, 18), 284, "Change input");
                card.button(&guard, 2, (0, 86), 284, "Forget input");
                card.button(&guard, 0, (0, 156), 166, "Done");
            }
            Page::Edit { button, action } => {
                clicker(card, &guard, *button, *action);
                card.choice(&guard, "Save");
            }
            Page::Forget => {
                card.label(&guard, -32, 20, "Remove the saved input");
                card.label(&guard, 16, 18, "and its Bluetooth bond?");
                card.choice(&guard, "Forget");
            }
            Page::RetryRemoval => {
                if self.hid.revoked() {
                    card.label(&guard, -34, 20, "Erase failed");
                    card.label(&guard, 12, 18, "Retry before restarting");
                } else {
                    card.label(&guard, -34, 20, "Old input disabled");
                    card.label(&guard, 12, 18, "Bond removal pending");
                }
                card.choice(&guard, "Retry");
            }
            Page::Message(text) => {
                card.label(&guard, -14, 20, text);
                card.button(&guard, 0, (0, 117), 186, "Done");
            }
            Page::Failed(reason) => {
                card.label(&guard, -16, 20, reason);
                card.choice(&guard, "Try again");
            }
        }
    }
}
