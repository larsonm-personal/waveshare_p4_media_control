//! Tiny optional example catalogs. Presses arrive through encrypted history.
use super::Sample;
use ir_match::REVISION;

pub const BRANDS: [&str; 2] = ["Luma", "Vale"];
// Info and Menu are the two observed keys. The rest are question
// labels, in preference order for equally informative choices.
pub const KEYS: [&str; 15] = [
    "Info", "Menu", "Guide", "Play", "Mute", "Stop", "Pause", "Exit", "Subtitle", "Display",
    "Help", "Sleep", "Audio", "Next", "Record",
];

pub struct Profile {
    pub path: &'static str,
    pub name: &'static str,
    pub brand: usize,
    pub keys: &'static [usize],
}

pub const PROFILES: [Profile; 3] = [
    Profile {
        path: "TV/Luma/Arc",
        name: "Luma Arc",
        brand: 0,
        keys: &[0, 1, 2, 3],
    },
    Profile {
        path: "TV/Luma/Glow",
        name: "Luma Glow",
        brand: 0,
        keys: &[0, 1, 4],
    },
    Profile {
        path: "TV/Vale/Peak",
        name: "Vale Peak",
        brand: 1,
        keys: &[0, 1, 3],
    },
];

// Serialize the same families that brand browsing shows. Use the real
// stream reader, including its version, integrity and shortlist limits.
pub fn pack(sample: Sample) -> Vec<u8> {
    let mut rows = Vec::new();
    let text = |rows: &mut Vec<u8>, s: &str| {
        rows.extend((s.len() as u16).to_le_bytes());
        rows.extend(s.as_bytes());
    };
    let count = if sample == Sample::Crowded {
        25
    } else {
        PROFILES.len()
    };
    rows.extend((count as u32).to_le_bytes());
    for i in 0..count {
        let profile = &PROFILES[i % PROFILES.len()];
        if i < PROFILES.len() {
            text(&mut rows, profile.path);
        } else {
            text(&mut rows, &format!("TV/Other/Example {i}"));
        }
        rows.extend((profile.keys.len() as u16).to_le_bytes());
        for &key in profile.keys {
            for n in [3u16, 500, 700 + 700 * key as u16, 500, 1] {
                rows.extend(n.to_le_bytes());
            }
            text(&mut rows, KEYS[key]);
        }
    }
    let mut out = b"OIRRAW01".to_vec();
    out.extend(REVISION.as_bytes());
    out.extend(b"GPL-2.0\0");
    out.extend((rows.len() as u32).to_le_bytes());
    out.extend(crc32fast::hash(&rows).to_le_bytes());
    out.extend(rows);
    out
}
