//! The displayed block reason and attempted Home/shortcut delivery consume
//! the same facts. Receiver-specific reasons remain in the device library.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Binding {
    Lighting {
        linked: bool,
        online: bool,
        busy: bool,
    },
    Outlet {
        assigned: bool,
        guarded: bool,
        known: bool,
    },
    Receiver {
        present: bool,
        blocked: bool,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Availability {
    Available,
    Sending,
    Unlinked,
    Offline,
    Missing,
    Receiver,
}

impl Binding {
    pub fn availability(self) -> Availability {
        use Availability::*;
        match self {
            Self::Lighting { busy: true, .. } => Sending,
            Self::Lighting { linked: false, .. }
            | Self::Outlet {
                assigned: false, ..
            }
            | Self::Outlet { guarded: true, .. }
            | Self::Receiver { present: false, .. } => Unlinked,
            Self::Lighting { online: false, .. } => Offline,
            Self::Outlet { known: false, .. } => Missing,
            Self::Receiver { blocked: true, .. } => Receiver,
            _ => Available,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Compression {
    options: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Open,
    Refresh,
    Pick(u8),
    Close,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct List {
    pub options: u8,
    pub current: Option<u8>,
    pub chosen: Option<u8>,
    pub scroll: u8,
}

impl Compression {
    /// Option ordinals follow the installed command vocabulary. A change in
    /// the available set cannot shift a new option under an existing contact.
    pub fn update(&mut self, event: Event, same: bool, available: u8, current: Option<u8>) -> List {
        if event == Event::Open {
            self.options = available;
        } else if !same || event == Event::Close || available != self.options {
            self.options = 0;
        }
        let mut list = List {
            options: self.options,
            ..List::default()
        };
        let mut row = 0;
        for option in 0..5 {
            if self.options & (1 << option) == 0 {
                continue;
            }
            if Some(option) == current {
                list.current = Some(row);
                list.scroll = row.saturating_sub(3);
            }
            if event == Event::Pick(row) {
                list.chosen = Some(option);
                list.options = 0;
                self.options = 0;
                break;
            }
            row += 1;
        }
        list
    }
}
