//! A role has one immutable table per installation. Only the meaning of
//! a key and its possible transport live here. The private emitter command,
//! button labels and drawing stay with the owner of that table.
use super::{Action, Device, api_only_id, api_only_key, is_volume_key};
use crate::routing::{self, Delivery, Mode};
use puck_dial::regions::MAX_REGIONS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verb {
    Disabled,
    Key,
    Player,
    Menu,
    TvInput,
    ReceiverInput,
    Compression,
    Mute,
    Louder,
    Quieter,
    Infrared,
    Unsupported,
}

// Raw membership in the current device reports. Only this module decides
// which report applies, including for overrides targeting another device.
#[derive(Clone, Copy, Default)]
pub struct Available {
    pub own: bool,
    pub receiver: bool,
    pub menu: bool,
    pub input: bool,
    pub compression: bool,
    pub port: bool,
    pub connected: bool,
}

#[derive(Clone, Copy)]
enum Ir {
    Forbidden,
    Missing,
    Assigned,
}

#[derive(Clone, Copy)]
struct Binding {
    verb: Verb,
    ir: Ir,
}

/// A name saved for the tray must never double as an automatic backup
/// for a different action assigned to that position.
pub fn explicit_ir_only(family: Device, id: &str) -> bool {
    family == Device::Disc && id == "eject"
}

/// Both the authoring preview and the installed key use this rule.
pub fn permits_ir(family: Device, action: Action, id: &str, value: &str) -> bool {
    !matches!(
        action,
        Action::Unavailable | Action::TvInput | Action::ReceiverInput | Action::ReceiverCompression
    ) && !is_volume_key(value)
        && !api_only_key(value)
        && !api_only_id(family, id)
        && (!explicit_ir_only(family, id) || action == Action::Infrared)
}

impl Binding {
    const EMPTY: Self = Self {
        verb: Verb::Disabled,
        ir: Ir::Forbidden,
    };

    fn new(
        family: Device,
        action: Action,
        id: &str,
        value: &str,
        menu: bool,
        assigned: bool,
    ) -> Self {
        let volume_key = || match value {
            "mute" => Verb::Mute,
            "volume_up" => Verb::Louder,
            "volume_down" => Verb::Quieter,
            _ => Verb::Unsupported,
        };
        let verb = match action {
            Action::Unavailable => return Self::EMPTY,
            Action::Key if family == Device::Receiver && menu => Verb::Menu,
            Action::Key if family == Device::Receiver => volume_key(),
            Action::ReceiverVolume => volume_key(),
            // A reassigned disc key is never an alias for the original
            // navigation command. Play is deliberately a separate control.
            Action::Key if family == Device::Disc && id == value && value != "play" => Verb::Player,
            Action::Key => Verb::Key,
            Action::Infrared => Verb::Infrared,
            Action::TvInput => Verb::TvInput,
            Action::ReceiverInput => Verb::ReceiverInput,
            Action::ReceiverCompression => Verb::Compression,
        };
        let ir = if !permits_ir(family, action, id, value) {
            Ir::Forbidden
        } else if assigned {
            Ir::Assigned
        } else {
            Ir::Missing
        };
        Self { verb, ir }
    }

    fn deliver(self, family: Device, mode: Mode, available: Available, busy: bool) -> Delivery {
        let api = match self.verb {
            Verb::Key | Verb::Player | Verb::Unsupported => available.own,
            Verb::Menu => available.menu,
            Verb::Mute | Verb::Louder | Verb::Quieter => available.receiver,
            Verb::ReceiverInput => available.input,
            Verb::TvInput => available.port,
            Verb::Compression => available.compression,
            Verb::Disabled | Verb::Infrared => false,
        };
        let offer = routing::Button {
            api,
            busy,
            disabled: self.verb == Verb::Disabled,
            explicit_ir: self.verb == Verb::Infrared,
            permits_ir: !matches!(self.ir, Ir::Forbidden),
            assigned: matches!(self.ir, Ir::Assigned),
            waiting_for_app: family == Device::Shield
                && self.verb == Verb::Key
                && available.connected,
        };
        match routing::handset(mode, offer) {
            Delivery::Api if self.verb == Verb::Unsupported => Delivery::NoApi,
            via => via,
        }
    }
}

/// Entries stay in visible order, including unavailable buttons.
/// Nonempty maps are installed only into the requested device slot.
pub struct Map {
    family: Device,
    mode: Mode,
    keys: Vec<Binding>,
}

impl Map {
    pub fn new(family: Device, mode: Mode) -> Self {
        Self {
            family,
            mode,
            keys: Vec::new(),
        }
    }

    /// Return the newly enabled player bit, or zero for a handset-only
    /// command. Rejecting a row must leave both the table and mask intact.
    pub fn add(
        &mut self,
        action: Action,
        id: &str,
        label: &str,
        value: &str,
        menu: bool,
        assigned: bool,
    ) -> Option<u32> {
        if self.keys.len() == MAX_REGIONS || !super::valid(self.family, action, id, label, value) {
            return None;
        }
        let key = Binding::new(self.family, action, id, value, menu, assigned);
        self.keys.push(key);
        Some(
            if key.verb == Verb::Player
                && key.deliver(self.family, self.mode, Available::default(), false)
                    == Delivery::Infrared
            {
                puck_dial::model::Key::command_bit(id)
            } else {
                0
            },
        )
    }

    fn at(&self, index: usize) -> Option<Binding> {
        self.keys.get(index).copied()
    }

    fn decision(&self, binding: Binding, offer: Available, busy: bool) -> (Verb, Delivery) {
        (
            binding.verb,
            binding.deliver(self.family, self.mode, offer, busy),
        )
    }
}

#[derive(Default)]
pub struct Catalog {
    config: u32,
    offered: [bool; Device::ALL.len()],
    maps: [Option<Map>; Device::ALL.len()],
}

impl Catalog {
    pub fn configure(&mut self, offered: [bool; Device::ALL.len()]) -> Option<u32> {
        self.config = self.config.checked_add(1)?;
        self.offered = offered;
        self.maps = Default::default();
        Some(self.config)
    }

    pub fn install(&mut self, config: u32, map: Map) -> bool {
        let index = map.family.index();
        if config != self.config
            || !self.offered[index]
            || map.keys.is_empty()
            || self.maps[index].is_some()
        {
            return false;
        }
        self.maps[index] = Some(map);
        true
    }

    fn map(&self, config: u32, role: Device) -> Option<&Map> {
        if config != self.config {
            return None;
        }
        self.maps[role.index()].as_ref()
    }

    pub fn count(&self, config: u32, role: Device) -> Option<usize> {
        self.map(config, role).map(|m| m.keys.len())
    }

    /// A static description for learning shortcuts. Preserve disabled
    /// slots so the labels stay in order. A press always rechecks
    /// the current assignment, availability and pending operations.
    pub fn inspect(
        &self,
        config: u32,
        role: Device,
    ) -> Option<impl ExactSizeIterator<Item = (Verb, Delivery)> + '_> {
        let map = self.map(config, role)?;
        Some(
            map.keys
                .iter()
                .copied()
                .map(move |key| map.decision(key, Available::default(), false)),
        )
    }

    pub fn resolve(
        &self,
        config: u32,
        role: Device,
        slot: usize,
        offer: Available,
        busy: bool,
    ) -> Option<(Verb, Delivery)> {
        let map = self.map(config, role)?;
        Some(map.decision(map.at(slot)?, offer, busy))
    }
}

#[cfg(test)]
mod tests;
