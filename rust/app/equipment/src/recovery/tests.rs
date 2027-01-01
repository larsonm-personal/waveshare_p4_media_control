use super::*;
use crate::{DeviceReports, Sample, Shown, Snapshot, Submitted};
use Endpoint::{Denon, Shield, Tv};
use player_clients::android;
use puck_policy::room::{Quality, dispatch::Worker};
use std::sync::Arc;

#[test]
fn retry_outage_and_direct_renewal_keep_boot_time() {
    let mut log = Recovery::default();
    log.lease(1, false);
    log.lease(2, false);
    log.lease(5, true);
    log.listener(5, Web::Starting);
    for at in [6, 1006, 2006] {
        log.listener(at, Web::Retry(Retry::Https));
    }
    log.listener(3006, Web::Ready);
    // The station owner has already compared the full lease. No SSID or
    // address is needed to distinguish replacement from a lost station.
    log.lease(5000, true);
    log.listener(5000, Web::Starting);
    log.listener(5001, Web::Ready);
    log.lease(6000, false);
    let day = 86_400_000;
    log.setup_failed(day);
    log.setup_failed(day + 1);
    log.lease(day + 2, true);
    use Change::{Listener, Station};
    assert_eq!(
        log.entries().map(|e| e.change).collect::<Vec<_>>(),
        [
            Station(StationState::Offline),
            Station(StationState::Online),
            Listener(Web::Starting),
            Listener(Web::Retry(Retry::Https)),
            Listener(Web::Ready),
            Listener(Web::Offline),
            Station(StationState::Replaced),
            Listener(Web::Starting),
            Listener(Web::Ready),
            Listener(Web::Offline),
            Station(StationState::Offline),
            Station(StationState::SetupFailed),
            Station(StationState::Online)
        ]
    );
    assert_eq!(log.entries().last().unwrap().ms, day + 2);
    assert_eq!(log.retries(), 3);
}

#[test]
fn bounded_storage_survives_wrap_and_resets_at_boot() {
    let mut log = Recovery::default();
    let capacity = log.entries.capacity();
    log.lease(0, true);
    log.listener(1, Web::Retry(Retry::Https));
    log.queued(Denon);
    for i in 2..202 {
        log.watch(i, i % 2 != 0);
    }
    assert_eq!(log.entries.capacity(), capacity);
    assert_eq!(log.overwritten(), 202 - LIMIT as u32);
    assert_eq!(log.entries().len(), LIMIT);
    assert!(
        log.entries()
            .map(|entry| entry.ms)
            .eq((202 - LIMIT as u64)..202)
    );
    assert_eq!(log.counts(Denon).queued, 1);
    log = Recovery::default();
    assert_eq!(
        (log.entries().len(), log.overwritten(), log.retries()),
        (0, 0, 0)
    );
    assert_eq!(log.counts(Denon), Counts::default());
}

#[test]
fn failures_and_changes_are_scoped_to_the_current_subscription() {
    let mut log = Recovery::default();
    let mut reports = DeviceReports::default();
    log.lease(0, true);
    log.bind(1, Shield, true);
    log.bind(1, Tv, true);
    let tv = Sample {
        sampled: 1,
        snapshot: Snapshot::Tv(Arc::default()),
        ..Default::default()
    };
    let player = |on| {
        Snapshot::Shield(Arc::new(android::Reading {
            on: Some(on),
            ..Default::default()
        }))
    };
    let mut update = |log: &mut Recovery, t, snapshot, live| {
        let sample = Sample {
            sampled: t,
            snapshot,
            ..Default::default()
        };
        reports.update(
            &Quality {
                tv: true,
                shield: live,
                ..Default::default()
            },
            &[],
            |id| match id {
                Tv => Some(&tv),
                Shield => Some(&sample),
                _ => None,
            },
        );
        for id in [Tv, Shield] {
            let (state, changed) = reports.recovery_state(id);
            log.observe(t, id, state, changed);
        }
        let _ = reports.for_dial();
    };
    update(&mut log, 2, player(true), true);
    update(&mut log, 3, player(false), true);
    update(&mut log, 4, player(false), true);
    for t in 5..1005 {
        update(&mut log, t, Snapshot::Failed("private detail"), true);
    }
    update(&mut log, 1005, player(true), false);
    update(&mut log, 1006, player(true), true);
    assert_eq!(
        log.entries()
            .filter(|e| matches!(e.change, Change::Service(Tv, _)))
            .count(),
        2
    );
    assert_eq!(
        log.entries()
            .filter_map(|e| match e.change {
                Change::Service(Shield, state) => Some(state),
                _ => None,
            })
            .collect::<Vec<_>>(),
        [
            Health::Waiting,
            Health::Reporting,
            Health::Failed,
            Health::Stale,
            Health::Reporting
        ]
    );
    assert_eq!(
        log.counts(Shield),
        Counts {
            changes: 1,
            ..Default::default()
        }
    );
    log.bind(1007, Shield, true);
    update(&mut log, 1008, player(false), true);
    log.watch(1010, false);
    let count = log.entries().len();
    update(&mut log, 1011, player(true), true);
    assert_eq!(log.entries().len(), count);
    log.watch(1012, true);
    log.bind(1012, Shield, true);
    update(&mut log, 1013, player(false), true);
    log.lease(1014, false);
    update(&mut log, 1015, player(true), true);
    assert_eq!(log.counts(Shield).changes, 1);
    assert_eq!(log.counts(Tv), Counts::default());
}

#[test]
fn only_control_sends_count_and_receipts_do_not_prove_a_change() {
    let job = |op, order| Job {
        op,
        submitted: Some(Box::new(Submitted {
            order,
            shown: Shown::None,
            target: Worker::Denon,
            origin: Default::default(),
        })),
        ..Default::default()
    };
    for read in [
        Job::default(),
        job(Op::Send, Order::Read),
        job(Op::Send, Order::Check(String::new())),
        job(Op::Guard, Order::ReceiverPower(true)),
        job(
            Op::Route,
            Order::ShieldPlayer(puck_room::device::PlayerCommand {
                key: "up",
                check_tv: false,
            }),
        ),
    ] {
        assert_eq!(read.control_target(), None);
    }
    let mut log = Recovery::default();
    let target = job(Op::Send, Order::ReceiverPower(true))
        .control_target()
        .unwrap();
    for outcome in [
        Outcome::Sent,
        Outcome::Uncertain,
        Outcome::Blocked,
        Outcome::Confirmed,
    ] {
        log.queued(target);
        log.reported(target, outcome);
    }
    assert_eq!(
        log.counts(Denon),
        Counts {
            queued: 4,
            reports: 4,
            uncertain: 1,
            rejected: 1,
            changes: 0
        }
    );
}
