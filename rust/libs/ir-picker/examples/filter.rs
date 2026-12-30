//! The caller chooses the button IDs and supplies candidate sets in rank order.
use ir_picker::filter_buttons;

fn main() {
    const POWER: u8 = 1;
    const PLAY: u8 = 2;
    const GUIDE: u8 = 3;
    let candidates = [
        (41, vec![POWER, PLAY, PLAY]),
        (22, vec![POWER, PLAY, GUIDE]),
        (16, vec![POWER, GUIDE]),
        (19, vec![]), // Raw timing only. The available buttons are unknown.
    ];

    let shortlist = filter_buttons(candidates, &[PLAY]);
    assert_eq!(shortlist.total, 3);
    assert_eq!(shortlist.sets, [41, 22]);
    // Only Guide distinguishes the remaining candidates.
    assert_eq!(shortlist.choices, [(GUIDE, 1)].into());
    println!("Candidates {:?}. Ask about Guide.", shortlist.sets);
}
