//! Both transports follow the same power, network and bounded retry policy.
use super::*;
use crate::device::bluetooth::recovery::{Event, Recovery, Role, State};
#[derive(Default)]
pub(in crate::board) struct Links {
    pub(in crate::board) input_saved: Option<bool>,
    #[cfg(feature = "hid-trial")]
    pub(super) station: Option<Station>,
    recovery: Recovery,
}

impl Room {
    pub(in crate::board) fn bluetooth_network_change(&mut self) {
        self.release_player();
        hid::invalidate();
        self.links.recovery.network_changed();
        self.record(format!(
            "Bluetooth route reset on network change ({})",
            self.links.recovery.network_changes
        ));
    }

    pub(in crate::board) fn bluetooth_power(&mut self, dark: bool) {
        // Drain at both boundaries so callbacks received while asleep
        // cannot serve as the first neutral report after waking.
        hid::suspend(&mut self.hid);
        #[cfg(feature = "hid-trial")]
        hid::player::discard();
        if dark {
            self.suspend_player();
            self.links.recovery.suspend();
            self.record(format!(
                "Bluetooth suspended for display sleep ({})",
                self.links.recovery.suspensions
            ));
        } else {
            self.pending.refresh = true;
            self.record("Bluetooth awake. Waiting for fresh links.");
        }
    }

    pub(in crate::board) fn reconnect_bluetooth(&mut self, t: u64) {
        let saved = *self.links.input_saved.get_or_insert_with(|| {
            self.settings
                .saved
                .input_binding(&Nvs)
                .ok()
                .flatten()
                .is_some()
        });
        let input = State::from_link(
            cfg!(any(feature = "ble-input", feature = "hid-trial")) && saved && !self.hid.revoked(),
            self.hid.connected(),
        );
        for (role, state) in [(Role::Input, input), (Role::Player, self.player_state())] {
            let Some(event) = self.links.recovery.poll(role, state, t) else {
                continue;
            };
            match event {
                #[cfg(feature = "board-ble")]
                Event::Request(_) => match role {
                    Role::Input => {
                        if let Ok(Some(id)) = self.settings.saved.input_identity(&Nvs) {
                            hid::radio::restore(id)
                        }
                    }
                    Role::Player => self.restore_player(),
                },
                #[cfg(feature = "hid-trial")]
                Event::Request(n) => println!("HID reconnect {role:?} {n}"),
                Event::Lost(n) => self.record(format!("Bluetooth {role:?} link lost ({n})")),
                Event::Attached(n) => {
                    self.record(format!("Bluetooth {role:?} attached after {n} attempts"))
                }
                Event::Exhausted => {
                    // A last outstanding scan or advertisement must not
                    // outlive the room's automatic retry budget.
                    #[cfg(feature = "board-ble")]
                    match role {
                        Role::Input => hid::suspend(&mut self.hid),
                        Role::Player => self.suspend_player(),
                    }
                    self.record(format!("Bluetooth {role:?} stopped after five attempts"))
                }
            }
        }
    }
}
