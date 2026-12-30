use media_keys::{Clicker, LinkId, PLAY_PAUSE, Router, UP, payload};

fn main() {
    let mut input = Clicker::default();
    let mut player = Router::default();
    player.route(LinkId::new(7));
    for (bits, usage) in [(1, PLAY_PAUSE), (0, UP)] {
        let key = input.change(bits).unwrap();
        let report = player.keypad(key).unwrap();
        assert_eq!(
            (report.link.get(), report.usage, payload(key)),
            (7, usage, bits)
        );
    }
}
