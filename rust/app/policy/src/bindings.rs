//! Resolved public handset bindings. Protocol catalogs and artwork never enter this layer.
include!(concat!(env!("OUT_DIR"), "/catalog.rs"));

pub fn tag_bit(name: &str) -> u32 {
    TAGS.iter().position(|s| *s == name).map_or(0, |i| 1 << i)
}
pub fn identifier(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'_' | b'-'))
}
pub fn caption(s: &str) -> bool {
    s.len() <= 160 && !s.trim_matches(' ').is_empty() && !s.bytes().any(|c| c < 32 || c == 127)
}
pub fn selected(
    family: Device,
    role: &str,
    id: &str,
    revision: u32,
    expected: &str,
    wanted: u32,
) -> bool {
    family.role() == role
        && identifier(id)
        && id == expected
        && (1..=65535).contains(&revision)
        && revision == wanted
}
pub fn tv_input(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}
pub fn valid(family: Device, kind: Action, id: &str, label: &str, value: &str) -> bool {
    identifier(id) && caption(label) && valid_action(family, kind, value)
}
pub fn valid_action(family: Device, kind: Action, value: &str) -> bool {
    match kind {
        Action::Unavailable => caption(value),
        Action::Key => family.key(value),
        Action::TvInput => tv_input(value),
        Action::ReceiverInput => input(value),
        Action::ReceiverVolume => volume(value),
        Action::ReceiverCompression => compression(value),
        Action::Infrared => value.is_empty(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Device::*;
    #[test]
    fn role_revision_and_id_must_all_match() {
        assert!(selected(Disc, "disc", "bd-1", 65535, "bd-1", 65535));
        for (r, s, t) in [
            ("tv", 1, 1),
            ("disc", 0, 0),
            ("disc", 65536, 65536),
            ("disc", 1, 2),
        ] {
            assert!(!selected(Disc, r, "bd-1", s, "bd-1", t));
        }
        assert!(!selected(Disc, "disc", "bd-2", 1, "bd-1", 1));
        for bad in ["", "aa/b", "A", "x ", "a\n"] {
            assert!(!identifier(bad));
        }
    }
    #[test]
    fn binding_families_are_separate() {
        use Action::*;
        for (d, a, good, bad) in [
            (Receiver, Key, "page_down", "home"),
            (Disc, Key, "red", "setup"),
            (Tv, Key, "volume_down", "toggle"),
            (Shield, Key, "toggle", "volume_down"),
            (Tv, TvInput, "HDMI_1", "HDMI 1"),
            (Shield, ReceiverVolume, "mute", "louder"),
            (Disc, ReceiverInput, "SAT/CBL", "sat/cbl"),
            (Tv, ReceiverCompression, "auto", "unknown"),
            (Receiver, Infrared, "", "up"),
            (Tv, Unavailable, "No signal", " "),
        ] {
            assert!(valid(d, a, "b", "Button", good));
            assert!(!valid(d, a, "b", "Button", bad));
            assert!(!valid(d, a, "b", "Bad\n", good));
        }
    }
}
