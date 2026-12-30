//! A shortcut fires once, after an all-keys-up report.
use media_keys::{Matcher, Press, keyboard};

fn main() {
    let mut matcher = Matcher::default();
    let idle = keyboard([0; 4]);
    // Keyboard usage 4 (A) and 224 (left Control).
    let control_a = keyboard([1 << 4, 0, 0, 1 << 32]);
    assert_eq!(matcher.classify(control_a), Press::None);
    assert_eq!(matcher.classify(idle), Press::None);
    assert_eq!(matcher.classify(control_a), Press::Shortcut);
    assert_eq!(matcher.classify(control_a), Press::None);
    matcher.reset();
    assert_eq!(matcher.classify(control_a), Press::None);
}
