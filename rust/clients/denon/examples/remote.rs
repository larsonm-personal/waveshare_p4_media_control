//! Build a receiver command and parse a synthetic response.
use denon_client::{Command, Power, reply};

fn main() {
    let db = -40.5;
    let mut out = [0; 128];
    let path = Command::SetVolume(db).path(&mut out).unwrap();
    assert_eq!(path, "/goform/formiPhoneAppVolume.xml?1+-40.5");
    let xml = concat!(
        "<rx><cmd><zone1>ON</zone1></cmd><cmd><zone1><source>BD</source></zone1></cmd>",
        "<cmd><zone1><volume>-40.5</volume></zone1></cmd><cmd><zone1>off</zone1></cmd><cmd/></rx>"
    );
    let reading = reply::zone(xml.as_bytes()).unwrap();
    assert_eq!(reading.power, Power::On);
    assert_eq!(reading.input, "BD");
    assert_eq!(reading.db, Some(db));
    assert_eq!(reading.muted, Some(false));
    println!("{db} dB -> {path}");
}

#[test]
fn controls_and_reports() {
    main();
}
