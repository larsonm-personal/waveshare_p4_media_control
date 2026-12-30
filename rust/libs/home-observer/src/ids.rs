//! Validate the entity name before building a request or saving a binding.
pub fn valid_id(id: &str, prefix: &str) -> bool {
    id.len() <= 128
        && id.strip_prefix(prefix).is_some_and(|s| {
            !s.is_empty()
                && s.bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
        })
}
pub fn switch(id: &str) -> bool {
    valid_id(id, "switch.")
}
pub fn accessory(id: &str) -> bool {
    switch(id) || valid_id(id, "light.")
}
pub fn scene(id: &str) -> bool {
    valid_id(id, "scene.")
}
pub fn remote(id: &str) -> bool {
    valid_id(id, "remote.") || valid_id(id, "infrared.")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn entity_ids_require_the_right_domain_and_a_single_name() {
        assert!(switch("switch.sub_1"));
        assert!(accessory("light.zone2"));
        assert!(!switch("light.zone2"));
        assert!(remote("infrared.hall") && remote("remote.hall"));
        assert!(scene("scene.watch_disc"));
        for invalid in [
            "switch.",
            "switch..day",
            "switch.X",
            "switch.one/other",
            "switch.two?",
        ] {
            assert!(!accessory(invalid));
        }
    }
}
