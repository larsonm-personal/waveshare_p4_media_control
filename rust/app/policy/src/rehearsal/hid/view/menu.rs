//! Menu rows carry their own labels and selection state.
use super::{Bond, Clicker, Model, Page, Phone, Shield, label};
use crate::model::{Menu, MenuSource, Row};

impl Model {
    pub(super) fn menu(&self, automatic: bool, now: u64) -> Menu {
        let mut menu = Menu {
            source: MenuSource::Bluetooth,
            ..Default::default()
        };
        let p = &self.pairing;
        let name = p.peer.name();
        let input = p.peer == Clicker;
        match p.page {
            Page::Devices => {
                menu.title = "Bluetooth".into();
                for (i, (peer, detail)) in [
                    (Phone, "Control music"),
                    (Shield, "Control video"),
                    (Clicker, "Use as input"),
                ]
                .into_iter()
                .enumerate()
                {
                    let state = match p.bond(peer) {
                        Bond::Missing => "Pair",
                        Bond::Offline => "Offline",
                        Bond::Saved if peer == self.linked || peer == Clicker => "Linked",
                        Bond::Saved => "Saved",
                    };
                    menu.rows[i] = Row::new(peer.name(), format!("{state}   /   {detail}"), true);
                }
                if automatic {
                    menu.rows[3] = Row::new("Player", "Try the center button", true);
                } else {
                    menu.rows[3] = Row::new("Remote", "Return to Bluetooth control", true);
                }
            }
            Page::Discover => {
                menu.title = format!("Pair {name}");
                menu.rows[0] = Row::new(
                    "Open Bluetooth",
                    format!("{name}   /   Add a device"),
                    false,
                );
                menu.rows[1] = Row::new("Select Media Puck", "Choose puck on your device", false);
                menu.rows[2] = Row::new(
                    "Compare numbers",
                    "Check both screens before pairing",
                    false,
                );
            }
            Page::Compare => {
                menu.title = format!("Pair {name}");
                menu.rows[0] = Row::new("Check both screens", "Does the number match?", false);
                menu.rows[1] = Row::new("481 260", "Code on this puck", false);
                menu.rows[2] = Row::new("Codes match", "Allow media keys", true);
            }
            Page::Scan => {
                menu.title = "Add clicker".into();
                menu.rows[0] = Row::new("Start pairing", "Use the button on the clicker", false);
                menu.rows[1] = Row::new("Media clicker", "Nearby   /   Bluetooth LE", true);
                menu.rows[2] = Row::new("Input only", "Choose the device you recognize", false);
            }
            Page::Test => {
                menu.title = "Test clicker".into();
                menu.rows[0] = Row::new("Pick a button", "Try a clicker media key", false);
                menu.rows[1] = Row::new("Test only", "This press stays on the puck", false);
                menu.rows[2] = Row::new(
                    if p.linked(p.peer) {
                        "Keep action"
                    } else {
                        "Default action"
                    },
                    label(p.action),
                    false,
                );
            }
            Page::Details => {
                menu.title = name.into();
                let offline = p.bond(p.peer) == Bond::Offline;
                if !input && p.peer != self.linked {
                    menu.rows[0] = Row::new(
                        if offline {
                            "Enable link"
                        } else {
                            "Disable link"
                        },
                        "Keep saved pairing",
                        true,
                    );
                } else if offline {
                    menu.rows[0] = Row::new("Reconnect", "Resume this link", true);
                } else {
                    menu.rows[0] = Row::new("Disconnect", "Keep saved pairing", true);
                }
                if input {
                    menu.rows[1] = Row::new(
                        "Button action",
                        format!("{}  >  {}", label(p.physical), label(p.action)),
                        true,
                    );
                } else {
                    menu.rows[1] =
                        Row::new("Media keys only", "Volume stays on the receiver", false);
                }
                menu.rows[2] = Row::new("Forget device", "Remove this pairing", true);
                if input && !offline {
                    menu.rows[3] = Row::new("Change button", "Keep this action", true);
                } else {
                    menu.rows[3] = Row::new("All devices", "Manage other links", true);
                }
            }
            Page::Forget => {
                menu.title = format!("Forget {name}?");
                menu.rows[0] = Row::new("Remove pairing", "You will need to pair again", false);
                menu.rows[1] = Row::new("Other devices", "Their links stay saved", false);
                menu.rows[2] = Row::new("Forget", name, true);
                menu.rows[3] = Row::new("Keep device", "Go back", true);
            }
            Page::Closed => {}
        }
        if p.pending() {
            menu.rows[3] = Row::new(
                if p.page == Page::Compare {
                    "Reject"
                } else {
                    "Cancel"
                },
                format!("{} s left", p.remaining(now)),
                true,
            );
        }

        menu
    }
}
