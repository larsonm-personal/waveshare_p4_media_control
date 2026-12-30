//! The room can address four control workers and two auxiliary workers.
//! HEOS is private to a receiver capture. It never accepts a room job.
use puck_policy::room::dispatch::Worker as Target;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Endpoint {
    Cast,
    Denon,
    Discovery,
    Assistant,
    Shield,
    Tv,
}

impl Endpoint {
    /// Drain every subscription before routing a player request. Keep the order
    /// stable for simultaneous completions across the six queues.
    pub const ALL: [Self; 6] = [
        Self::Cast,
        Self::Denon,
        Self::Discovery,
        Self::Assistant,
        Self::Shield,
        Self::Tv,
    ];
    pub const PAIRABLE: [Self; 4] = [Self::Denon, Self::Tv, Self::Shield, Self::Assistant];

    /// Public Webmin field and private equipment record key.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Cast => "cast",
            Self::Denon => "denon",
            Self::Discovery => "discovery",
            Self::Assistant => "home_assistant",
            Self::Shield => "shield",
            Self::Tv => "tv",
        }
    }

    pub fn named(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|id| id.key() == key)
    }
}

impl From<Target> for Endpoint {
    fn from(target: Target) -> Self {
        match target {
            Target::Denon => Self::Denon,
            Target::Tv => Self::Tv,
            Target::Shield => Self::Shield,
            Target::Assistant => Self::Assistant,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_slot_per_queue_and_only_control_workers_can_pair() {
        let keys = [
            "cast",
            "denon",
            "discovery",
            "home_assistant",
            "shield",
            "tv",
        ];
        for (slot, key) in keys.into_iter().enumerate() {
            let id = Endpoint::named(key).unwrap();
            assert_eq!(id as usize, slot);
            assert_eq!(Endpoint::ALL[slot], id);
        }
        for invalid in ["", "tv_power", "heos", "Denon", "receiver", "all"] {
            assert_eq!(Endpoint::named(invalid), None);
        }
        let controls = [Target::Denon, Target::Tv, Target::Shield, Target::Assistant];
        assert_eq!(controls.map(Endpoint::from), Endpoint::PAIRABLE);
        assert_eq!(
            Endpoint::PAIRABLE.map(Endpoint::key),
            ["denon", "tv", "shield", "home_assistant"]
        );
    }
}
