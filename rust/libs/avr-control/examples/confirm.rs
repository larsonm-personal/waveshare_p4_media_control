use avr_control::{Command, Input, Reading, Zone};

fn main() {
    let zone = Zone::parse("ON", "BD", "-40.5", "off", "Stereo").unwrap();
    let observed = Reading { zone, signal: None };
    let goal = Command::SetVolume(-40.5);
    assert_eq!(
        goal.path(&mut [0; 48]),
        Some("/goform/formiPhoneAppVolume.xml?1+-40.5")
    );
    assert_eq!(observed.matches(goal), Some(true));
    assert_eq!(observed.matches(Command::Input(Input::Game)), Some(false));
    assert_eq!(observed.matches(Command::SetDynamicEq(true)), None);
}
