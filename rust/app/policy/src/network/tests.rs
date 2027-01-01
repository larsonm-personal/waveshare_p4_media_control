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

#[derive(Default)]
struct Fake {
    sample: Option<Station>,
    samples: usize,
    starts: usize,
    joins: usize,
    cancels: usize,
    fail_start: bool,
    fail_join: bool,
}

impl Radio for Fake {
    fn start(&mut self, ssid: &str) -> bool {
        assert_eq!(ssid, "Room");
        self.starts += 1;
        !self.fail_start
    }
    fn sample(&mut self) -> Option<(Station, i32)> {
        self.samples += 1;
        self.sample.clone().map(|s| (s, -50))
    }
    fn connect(&mut self) -> bool {
        self.joins += 1;
        !self.fail_join
    }
    fn disconnect(&mut self) {
        self.cancels += 1;
        self.sample = None;
    }
}

#[test]
fn disabled_radios_do_no_work_and_shutdown_beats_late_events() {
    let mut fake = Fake::default();
    for mut radio in [
        Association::default(),
        Association::new(String::new(), true),
    ] {
        assert_eq!(radio.poll(0, true, &mut fake), None);
        assert_eq!(radio.next_check(), 0);
    }
    assert_eq!((fake.starts, fake.samples, fake.joins), (0, 0, 0));
    let mut radio = Association::new("Room".into(), true);
    radio.poll(0, false, &mut fake);
    radio.disable(&mut fake);
    fake.sample = Some(station());
    for time in [100, 10_000, 1_000_000] {
        assert_eq!(radio.poll(time, true, &mut fake), None);
        assert_eq!(radio.poll(time, false, &mut fake), None);
    }
    assert_eq!((fake.samples, fake.joins, fake.cancels), (1, 1, 1));
}

#[test]
fn missing_address_and_missing_callback_have_separate_watchdogs() {
    let mut fake = Fake {
        fail_start: true,
        ..Default::default()
    };
    let mut radio = Association::new("Room".into(), false);
    for now in 0..2000 {
        radio.poll(now, false, &mut fake);
    }
    assert_eq!((fake.starts, fake.samples, fake.joins), (2, 0, 0));
    fake.fail_start = false;
    radio.poll(2000, false, &mut fake);
    assert_eq!(radio.phase(), Phase::Joining);
    for now in 2001..17000 {
        radio.poll(now, false, &mut fake);
    }
    assert_eq!((fake.joins, fake.cancels), (1, 0));
    radio.poll(17000, false, &mut fake);
    assert_eq!(radio.phase(), Phase::Waiting);
    assert_eq!(fake.cancels, 1);
    let due = radio.next_check();
    for now in 17001..due {
        assert_eq!(radio.poll(now, true, &mut fake), None);
        assert_eq!(radio.next_check(), due);
    }
    radio.poll(due, false, &mut fake);
    let mut association = station();
    association.address = [0; 4];
    fake.sample = Some(association);
    radio.poll(due + 2000, false, &mut fake);
    assert_eq!(radio.phase(), Phase::Address);
    for now in due + 2001..due + 22000 {
        radio.poll(now, false, &mut fake);
    }
    assert_eq!((fake.joins, fake.cancels), (2, 1));
    radio.poll(due + 22000, false, &mut fake);
    assert_eq!(fake.cancels, 2);
    radio.poll(radio.next_check(), false, &mut fake);
    fake.sample = Some(station());
    assert!(matches!(
        radio.poll(radio.next_check(), false, &mut fake),
        Some(Connection::Online { .. })
    ));
    assert_eq!(fake.joins, 3);
}

#[test]
fn an_unusable_or_unapproved_lease_never_enters_the_room() {
    let mut radio = Association::new("Room".into(), true);
    let mut fake = Fake {
        sample: Some(station()),
        ..Default::default()
    };
    assert!(matches!(
        radio.poll(0, false, &mut fake),
        Some(Connection::Online { rssi: -50, .. })
    ));
    assert_eq!(radio.next_check(), 2000);
    assert_eq!(radio.poll(200, false, &mut fake), None);
    assert_eq!(radio.poll(300, true, &mut fake), Some(Connection::Offline));
    assert_eq!(fake.samples, 1);
    assert_eq!(radio.next_check(), 1300);
    let mut other = station();
    other.ssid = "Guest".into();
    fake.sample = Some(other);
    assert_eq!(
        radio.poll(1300, false, &mut fake),
        Some(Connection::Offline)
    );
    assert_eq!(fake.cancels, 1);
    let mut invalid = station();
    invalid.mask = [255, 0, 255, 0];
    fake.sample = Some(invalid);
    assert_eq!(
        radio.poll(radio.next_check(), false, &mut fake),
        Some(Connection::Offline)
    );
    assert_eq!(radio.phase(), Phase::Address);
    for address in [[0; 4], [192, 0, 2, 0], [192, 0, 2, 255]] {
        let mut bad = station();
        bad.address = address;
        fake.sample = Some(bad);
        assert_eq!(
            radio.poll(radio.next_check(), false, &mut fake),
            Some(Connection::Offline)
        );
    }
    fake.sample = Some(station());
    assert!(matches!(
        radio.poll(radio.next_check(), false, &mut fake),
        Some(Connection::Online { .. })
    ));
    fake.sample = None; // Event silently lost after a lease existed.
    assert_eq!(
        radio.poll(radio.next_check(), false, &mut fake),
        Some(Connection::Offline)
    );
    assert_eq!(radio.phase(), Phase::Waiting);
}

#[derive(Clone, Copy, Debug)]
enum Failure {
    Disconnect,
    ImmediateError,
    Silent,
}

#[derive(Debug, PartialEq)]
struct Trace {
    calls: Vec<u64>,
    changes: Vec<(u64, bool)>,
}

fn run_trace(failure: Failure, outages: &[(u64, u64)], fixed_step: bool) -> Trace {
    let mut radio = Association::new("Room".into(), true);
    let mut fake = Fake::default();
    let mut online = false;
    let mut event = None;
    let mut calls = Vec::new();
    let mut changes = Vec::new();
    let end = outages.last().map_or(20_000, |(_, t)| t + 55_000);
    // The fixed reference visits every 100 ms. Otherwise only a driver
    // event, an outage edge or the real policy's next check can wake us.
    let mut ms = 0;
    while ms <= end {
        let down = outages
            .iter()
            .any(|&(start, end)| (start..end).contains(&ms));
        let lost = event == Some(ms) || (fake.sample.is_some() && down);
        if lost {
            event = None;
            fake.sample = None;
        }
        fake.fail_join = down && matches!(failure, Failure::ImmediateError);
        let joins = fake.joins;
        let reading = radio.poll(ms, lost, &mut fake);
        if fake.joins > joins {
            calls.push(ms);
            if !down {
                fake.sample = Some(station());
            } else if matches!(failure, Failure::Disconnect) {
                event = Some(ms + 500);
            }
        }
        if let Some(reading) = reading {
            let up = matches!(reading, Connection::Online { .. });
            assert!(!up || !down);
            if up != online {
                changes.push((ms, up));
                online = up;
            }
        }
        if fixed_step {
            ms += 100;
            continue;
        }
        let mut next = radio.next_check();
        if let Some(callback) = event {
            next = next.min(callback);
        }
        for &(start, finish) in outages {
            for edge in [start, finish] {
                if edge > ms {
                    next = next.min(edge);
                }
            }
        }
        assert!(next > ms, "radio stuck at {ms}");
        ms = next;
    }
    assert!(online);
    assert!(
        calls
            .windows(2)
            .all(|pair| (1000..=45_000).contains(&(pair[1] - pair[0])))
    );
    Trace { calls, changes }
}

fn trace(label: &str, failure: Failure, outages: &[(u64, u64)]) -> Vec<(u64, bool)> {
    let fast = run_trace(failure, outages, false);
    assert_eq!(fast, run_trace(failure, outages, true), "{label}");
    fast.changes
}

#[test]
fn policy_time_radio_outages() {
    for failure in [
        Failure::Disconnect,
        Failure::ImmediateError,
        Failure::Silent,
    ] {
        trace("short drops", failure, &[(6000, 10000), (26000, 30000)]);
        for duration in [600_000, 3_600_000, 86_400_000] {
            for start in [0, 6000] {
                let end = start + duration;
                let run = run_trace(failure, &[(start, end)], false);
                let &(returned, up) = run.changes.last().unwrap();
                assert!(up && (end..=end + 47_000).contains(&returned));
                if start == 0 {
                    assert_eq!(run.changes, [(returned, true)]);
                } else {
                    assert_eq!(
                        run.changes,
                        [(2000, true), (start, false), (returned, true)]
                    );
                }
                // Allow startup backoff, then 30 s between retries plus
                // up to 15 s for a join that never calls back.
                assert!(
                    (duration / 46_000..=duration / 30_000 + 10)
                        .contains(&(run.calls.len() as u64))
                );
                println!(
                    "{failure:?} start={start} duration={duration} attempts={} transitions={:?}",
                    run.calls.len(),
                    run.changes
                );
            }
        }
    }
}

#[test]
fn policy_time_watchdogs_and_lease_replacement() {
    for address in [false, true] {
        for offset in [-1, 0, 1] {
            let mut radio = Association::new("Room".into(), true);
            let mut fake = Fake::default();
            radio.poll(0, false, &mut fake);
            let deadline: u64 = if address {
                fake.sample = Some(Station {
                    address: [0; 4],
                    ..station()
                });
                radio.poll(2000, false, &mut fake);
                22000
            } else {
                15000
            };
            let at = deadline.checked_add_signed(offset).unwrap();
            radio.poll(at, false, &mut fake);
            assert_eq!(fake.cancels, usize::from(at >= deadline));
            assert_eq!(fake.joins, 1);
            assert!(radio.next_check() > at);
        }
    }
    let mut radio = Association::new("Room".into(), true);
    let mut fake = Fake::default();
    radio.poll(0, false, &mut fake);
    // A callback was lost while the owner was suspended. Sample first.
    let day = 86_400_000;
    for (at, last) in [(day, 8), (day + 2000, 9)] {
        let lease = Station {
            address: [192, 0, 2, last],
            ..station()
        };
        fake.sample = Some(lease.clone());
        assert_eq!(
            radio.poll(at, false, &mut fake),
            Some(Connection::Online {
                station: lease,
                rssi: -50
            })
        );
        assert_eq!(radio.poll(at, false, &mut fake), None);
    }
    assert_eq!((fake.joins, fake.cancels), (1, 0));
}

#[test]
fn short_interruptions_reset_the_delay_after_every_lease() {
    use Failure::Disconnect;
    assert_eq!(trace("ready at boot", Disconnect, &[]), [(2000, true)]);
    let late = trace("router ready after 7s", Disconnect, &[(0, 7000)]);
    assert_eq!(late, [(9000, true)]);
    let two = trace(
        "two short outages",
        Disconnect,
        &[(6000, 10000), (26000, 30000)],
    );
    assert_eq!(two.len(), 5);
    let six = trace(
        "six short outages",
        Disconnect,
        &[
            (6000, 10000),
            (26000, 30000),
            (46000, 50000),
            (66000, 70000),
            (86000, 90000),
            (106000, 110000),
        ],
    );
    let (interruptions, remaining) = six[1..].as_chunks::<2>();
    assert_eq!(interruptions.len(), 6);
    assert!(remaining.is_empty());
    for (i, pair) in interruptions.iter().enumerate() {
        let lost = 6000 + 20000 * i as u64;
        assert_eq!(*pair, [(lost, false), (lost + 6000, true)]);
    }
}

#[test]
fn long_outages_at_boot_and_in_a_session_recover_without_intervention() {
    for (label, failure) in [
        ("disconnect", Failure::Disconnect),
        ("immediate error", Failure::ImmediateError),
        ("no callback", Failure::Silent),
    ] {
        for duration in [60_000, 600_000] {
            for start in [0, 6000] {
                let end = start + duration;
                let history = trace(label, failure, &[(start, end)]);
                if start != 0 {
                    assert_eq!(history[..2], [(2000, true), (start, false)]);
                }
                let (returned, online) = *history.last().unwrap();
                assert!(online && (end..=end + 47_000).contains(&returned));
            }
        }
    }
}
