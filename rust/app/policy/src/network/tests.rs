use super::*;

#[test]
fn station_leases_and_socket_families() {
    let lan = Subnet {
        network: u32::from_be_bytes([192, 0, 2, 128]),
        prefix: 25,
    };
    let peer = [192, 0, 2, 129];
    assert!(lan.allows(&peer) && !lan.allows(&[192, 0, 2, 127]));
    assert!(lan.allows(&Ipv4Addr::from(peer).to_ipv6_mapped().octets()));
    assert!(
        !lan.allows(&[32, 1, 13, 184, 0, 0, 0, 0, 0, 0, 0, 0, 192, 0, 2, 129])
            && !lan.allows(&[])
            && !lan.allows(&[127; 5])
    );
    let wifi = Station {
        interface: "st1".into(),
        ssid: "Room".into(),
        address: [10, 0, 0, 161],
        mask: [255, 255, 255, 224],
    };
    let local = [10, 0, 0, 190];
    let approved = wifi.lan("Room").unwrap();
    assert!(approved.allows(&local) && !approved.allows(&[10, 0, 0, 159]));
    assert!(wifi.lan("Guest").is_none() && Station::default().lan("").is_none());
    assert!(wifi.local("10.0.0.162"));
    assert!(wifi.local("10.0.0.190"));
    for invalid in [
        "10.0.0.159",
        "10.0.0.160",
        "10.0.0.161",
        "10.0.0.191",
        "10.0.0.192",
        "bad",
        "::ffff:10.0.0.162",
    ] {
        assert!(!wifi.local(invalid), "{invalid}");
    }
    let mut other = wifi.clone();
    other.address[3] += 1;
    assert_ne!(wifi, other);
    for mask in [[255, 0, 255, 0], [0; 4]] {
        other.mask = mask;
        assert!(other.lan("Room").is_none());
        assert!(!other.local("10.0.0.190"));
    }
}

#[test]
fn only_the_loopback_peer_can_enter_the_rehearsal() {
    let local = Subnet::host([127, 0, 0, 1]);
    assert!(local.allows(&[127, 0, 0, 1]));
    assert!(local.allows(&Ipv4Addr::LOCALHOST.to_ipv6_mapped().octets()));
    assert!(!local.allows(&[127, 0, 0, 2]));
    assert!(!local.allows(&Ipv6Addr::LOCALHOST.octets()));
}

fn station() -> Station {
    Station {
        interface: "st0".into(),
        ssid: "Room".into(),
        address: [192, 0, 2, 8],
        mask: [255, 255, 255, 0],
    }
}

#[test]
fn disabled_radios_neither_sample_nor_connect() {
    for mut radio in [
        Association::default(),
        Association::new("Room".into(), false),
        Association::new(String::new(), true),
    ] {
        for ms in [0, 1, 1000, 2000, 1_000_000] {
            assert_eq!(
                radio.poll(ms, true, || panic!("inactive"), || panic!("inactive")),
                None
            );
            assert!(radio.next_check() > ms);
        }
    }
}

#[test]
fn loss_beats_the_stale_driver_read_and_an_unapproved_lease_cannot_restore_it() {
    let mut radio = Association::new("Room".into(), true);
    let sample = || Some((station(), -50));
    assert!(matches!(
        radio.poll(0, false, sample, || panic!()),
        Some(Connection::Online { rssi: -50, .. })
    ));
    assert_eq!(radio.next_check(), 2000);
    assert_eq!(
        radio.poll(200, false, || panic!("too soon"), || panic!()),
        None
    );
    assert_eq!(
        radio.poll(
            300,
            true,
            || panic!("still the old lease"),
            || panic!("too soon")
        ),
        Some(Connection::Offline)
    );
    assert_eq!(radio.next_check(), 2300);
    let mut other = station();
    other.ssid = "Guest".into();
    let mut initiated = false;
    assert_eq!(
        radio.poll(
            2300,
            false,
            || Some((other, -42)),
            || {
                initiated = true;
                true
            }
        ),
        Some(Connection::Offline)
    );
    assert!(initiated);
    let mut missing = station();
    missing.address = [0; 4];
    assert_eq!(
        radio.poll(
            4300,
            false,
            || Some((missing, -42)),
            || panic!("one outstanding join")
        ),
        Some(Connection::Offline)
    );
    assert!(matches!(
        radio.poll(6300, false, sample, || panic!()),
        Some(Connection::Online { .. })
    ));
}

#[derive(Clone, Copy)]
enum Driver {
    Disconnect,
    ImmediateError,
    Silent,
}

/// Poll time advances independently of the simulated driver. Only the
/// production scheduler decides whether to read the lease or try to join.
fn trace(label: &str, failure: Driver, outages: &[(u64, u64)]) -> (Vec<u64>, Vec<(u64, bool)>) {
    let mut radio = Association::new("Room".into(), true);
    let mut lease = false;
    let mut online = false;
    let mut event = Some(0);
    let mut calls = Vec::new();
    let mut changes = Vec::new();
    for ms in (0..=600_000).step_by(100) {
        let down = outages
            .iter()
            .any(|&(start, end)| (start..end).contains(&ms));
        let lost = event == Some(ms) || (lease && down);
        if lost {
            event = None;
            lease = false;
        }
        let mut joining = false;
        let reading = radio.poll(
            ms,
            lost,
            || lease.then(|| (station(), -46)),
            || {
                calls.push(ms);
                joining = true;
                !down || !matches!(failure, Driver::ImmediateError)
            },
        );
        if joining {
            if !down {
                lease = true;
            } else if matches!(failure, Driver::Disconnect) {
                event = Some(ms + 500);
            }
        }
        if let Some(reading) = reading {
            let up = matches!(reading, Connection::Online { .. });
            assert!(!up || lease);
            if up != online {
                changes.push((ms, up));
                online = up;
            }
        }
    }
    println!("{label} calls {calls:?}, changes {changes:?} final online {online}");
    (calls, changes)
}

#[test]
fn short_interruptions_recover_and_success_resets_the_attempt_budget() {
    let (_, up) = trace("router available on boot", Driver::Disconnect, &[]);
    assert_eq!(up, [(4000, true)]);
    let (_, up) = trace("router ready after 7s", Driver::Disconnect, &[(0, 7000)]);
    assert_eq!(up, [(9000, true)]);
    let (_, up) = trace(
        "two 4s outages at 6s and 26s",
        Driver::Disconnect,
        &[(6000, 10000), (26000, 30000)],
    );
    assert_eq!(
        up,
        [
            (4000, true),
            (6000, false),
            (12500, true),
            (26000, false),
            (32500, true)
        ]
    );
    // More than one budget's worth of joins, with good leases between.
    let (_, many) = trace(
        "six short outages",
        Driver::Disconnect,
        &[
            (6000, 10000),
            (26000, 30000),
            (46000, 50000),
            (66000, 70000),
            (86000, 90000),
            (106000, 110000),
        ],
    );
    assert_eq!(many.len(), 13);
    assert_eq!(many.last(), Some(&(112500, true)));
}

#[test]
fn report_long_outages_and_stalled_dhcp_without_requiring_failure() {
    // NET-01 should improve these cases. Assert safe scheduling properties
    // and print the outcome without making a regression test require an outage.
    for (label, failure) in [
        ("router ready after 60s", Driver::Disconnect),
        ("immediate error for 60s", Driver::ImmediateError),
        ("accepted without callback", Driver::Silent),
    ] {
        let (calls, changes) = trace(label, failure, &[(0, 60_000)]);
        assert!(!calls.is_empty());
        assert!(calls.windows(2).all(|pair| pair[1] - pair[0] >= 1000));
        assert!(changes.iter().all(|&(ms, _)| ms >= 60_000));
    }
    let (_, changes) = trace(
        "outage at 6s then router back at 66s",
        Driver::Disconnect,
        &[(6000, 66000)],
    );
    assert!(changes.starts_with(&[(4000, true), (6000, false)]));
    assert!(changes.iter().skip(2).all(|&(ms, _)| ms >= 66_000));
}
