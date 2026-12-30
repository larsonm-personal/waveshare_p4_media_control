//! Bounded scratch space for network replies, separate from editable documents.
use bounded_json::Value;

#[derive(Default)]
pub struct Packet {
    bytes: Vec<u8>,
    slots: Vec<bounded_json::Slot>,
}
impl Packet {
    /// For registration packets, release decoded credentials as soon as
    /// their owner has taken a copy. Slots contain only offsets and tags.
    pub fn erase_bytes(&mut self) {
        use zeroize::Zeroize;
        self.bytes.zeroize();
    }

    pub fn read(&mut self, input: &[u8]) -> Option<Value<'_>> {
        let length = input.len();
        if length == 0 || length > 4 * 1024 * 1024 {
            return None;
        }
        let slots = bounded_json::slot_capacity(input);
        self.bytes
            .try_reserve(length.saturating_sub(self.bytes.len()))
            .ok()?;
        self.slots
            .try_reserve(slots.saturating_sub(self.slots.len()))
            .ok()?;
        self.bytes.resize(length, 0);
        self.slots.resize(slots, [0; 4]);
        bounded_json::parse(
            input,
            &mut self.bytes,
            &mut self.slots,
            bounded_json::Options {
                comments: false,
                max_depth: bounded_json::MAX_DEPTH,
            },
        )
        .ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packet_limits_are_independent_of_the_settings_reader() {
        let mut packet = Packet::default();
        let depth = bounded_json::MAX_DEPTH;
        let nested = |n| format!("{}0{}", "[".repeat(n), "]".repeat(n));
        assert!(packet.read(nested(depth - 1).as_bytes()).is_some());
        assert!(packet.read(nested(depth + 1).as_bytes()).is_none());
        assert!(packet.read(b"[/* comment */1]").is_none());
        assert!(packet.read(b"[1]").is_some());
    }
}
