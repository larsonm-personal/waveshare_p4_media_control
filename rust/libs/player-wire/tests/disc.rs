//! Same synthetic status records as modules/panasonic_bluray. No device
//! or third-party interpreter is needed to run these cases.
use player_wire::disc::{Detail, Playback, State::*};

fn reply(row: &str) -> Vec<u8> {
    format!("00,\"\",1\r\n{row}\r\n").into_bytes()
}

#[test]
fn current_title_and_elapsed_only() {
    for (pst, detail, state, position, duration) in [
        (
            "1,94,0,0",
            "0,0,0,94,3600",
            Playing,
            Some(94000),
            Some(3600000),
        ),
        (
            "2,96,0,0",
            "0,0,0,96,3600",
            Paused,
            Some(96000),
            Some(3600000),
        ),
        ("0,-2,0,0", "2,0,0,0,3600", Stopped, None, None),
        ("0,0,0,0", "0,0,0,0,0", Standby, None, None),
        ("2,-2,0,0", "0,0,0,0,0", Paused, None, None),
        ("1,120,0,0", "0,0,0,120,10", Playing, Some(120000), None),
        ("9,45,0,0", "0,0,0,45,60", Unknown, None, None),
        ("1,0,0,0", "0,0,0,0,300", Playing, Some(0), Some(300000)),
    ] {
        let status = Playback::parse(&reply(pst)).unwrap();
        let full = status.reading(Detail::parse(&reply(detail)).unwrap());
        assert_eq!(
            (full.state, full.position_ms, full.duration_ms),
            (state, position, duration)
        );
        let limited = status.reading(Detail::parse(b"FE\r\n").unwrap());
        assert_eq!(limited.position_ms, position);
        assert_eq!(limited.duration_ms, None);
        assert_ne!(limited.state, Standby);
    }
}

#[test]
fn incomplete_and_rejected_reads_are_not_standby() {
    for row in [
        "0",
        "2,bad,0,0",
        "1,96,0,0,0,0",
        "0,1,0,0\r\n0,2,0,0",
        "1,2147483648,0,0",
    ] {
        assert!(Playback::parse(&reply(row)).is_none());
        assert!(Detail::parse(&reply(row)).is_none());
    }
    assert!(Playback::parse(b"FE\r\n").is_none());
    let bytes = reply("0,0,0,0,0");
    for cut in 0..bytes.len() {
        assert!(Detail::parse(&bytes[..cut]).is_none());
    }
    assert!(Detail::parse(b"FF\r\n").is_none());
    assert!(Playback::parse(&vec![0; 2049]).is_none());
}
