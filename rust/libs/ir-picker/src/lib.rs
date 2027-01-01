//! Guided, receive-only IR identification. Capture history and filters
//! never assign keys or transmit signals. The optional Beamhound engine
//! supplies decoded sets, ranked candidates and questions.
#![cfg_attr(feature = "beamhound", doc = include_str!("../README.md"))]
#![cfg_attr(not(feature = "beamhound"), no_std, forbid(unsafe_code))]

extern crate alloc;
use alloc::{collections::BTreeMap, string::String, vec::Vec};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Capture {
    pub name: String,
    /// Alternating mark/space durations, positive microseconds.
    pub timings: Vec<u32>,
    pub button: Option<u8>,
    /// Receiver boot and press numbers, when supplied by the recording source.
    pub identity: Option<(u32, u32)>,
}
impl Capture {
    /// A rename does not make an answered press available again. For
    /// anonymous recordings, compare the original label and waveform.
    pub fn same_press(&self, other: &Self) -> bool {
        match (self.identity, other.identity) {
            (Some(a), Some(b)) => a == b,
            _ => self == other,
        }
    }

    pub fn recorded(name: impl Into<String>, timings: Vec<u32>) -> Self {
        Self {
            name: name.into(),
            timings,
            button: None,
            identity: None,
        }
    }
}

#[derive(Default)]
pub struct ButtonList {
    pub total: usize,
    pub sets: Vec<u32>,
    pub choices: BTreeMap<u8, usize>,
}

/// Supply one representative per decoded code set, in rank order.
/// Multiple encodings of a button count once. A raw Power recording
/// gives no information about other keys.
pub fn filter_buttons(
    ranked: impl IntoIterator<Item = (u32, Vec<u8>)>,
    wanted: &[u8],
) -> ButtonList {
    let mut result = ButtonList::default();
    for (id, mut buttons) in ranked {
        if buttons.is_empty() {
            continue;
        }
        result.total += 1;
        // We already own this profile's key buffer. Collapse multiple
        // encodings in place and leave the ranked remote order intact.
        buttons.sort_unstable();
        buttons.dedup();
        if wanted.iter().all(|key| buttons.contains(key)) {
            result.sets.push(id);
            for key in buttons {
                *result.choices.entry(key).or_default() += 1;
            }
        }
    }
    result
        .choices
        .retain(|_, count| *count != result.sets.len());
    result
}

#[cfg(feature = "beamhound")]
mod bridge;
#[cfg(feature = "beamhound")]
mod database;
#[cfg(feature = "beamhound")]
mod picker;
#[cfg(feature = "beamhound")]
pub use database::{Database, Profile, Report, example};
#[cfg(feature = "beamhound")]
pub use picker::{Action, Picker, Row};

#[cfg(test)]
mod tests {
    use alloc::vec;

    #[test]
    fn count_each_key_once_and_skip_unknown_or_shared_keys() {
        let sets = || [(1, vec![3, 4, 4]), (2, vec![]), (3, vec![3, 5])];
        let all = super::filter_buttons(sets(), &[]);
        assert_eq!(all.total, 2);
        assert_eq!(all.sets, [1, 3]);
        assert_eq!(all.choices, [(4, 1), (5, 1)].into());
        let filtered = super::filter_buttons(sets(), &[5]);
        assert_eq!(filtered.sets, [3]);
        assert!(filtered.choices.is_empty());
        assert!(super::filter_buttons(sets(), &[4, 5]).sets.is_empty());
    }
}
