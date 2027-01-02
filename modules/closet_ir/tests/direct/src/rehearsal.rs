//! Synthetic history service and local console exercise. Only the three
//! read actions below are permitted, even when a transmitter is offered.
use crate::{
    receive::{Scope, Session, Stop},
    responder::{self, Node},
};
use esphome_client::types::ListEntitiesDoneResponse;
use ir_history::fixture::{announce, call, reply};
use ir_records::{Carrier, Repeat};
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Case {
    Four,
    Duplicate,
    Repeat,
    Reboot,
    Late,
    WrongCall,
    Truncated,
    Collision,
    Silent,
    Cancel,
    Peer,
    Network,
    Expired,
    Retry,
}
use Case::*;
const CASES: &[(Case, Option<Stop>)] = &[
    (Four, None),
    (Duplicate, Some(Stop::Duplicate)),
    (Repeat, Some(Stop::Repeat)),
    (Reboot, Some(Stop::Restart)),
    (Late, Some(Stop::Late)),
    (WrongCall, Some(Stop::Invalid)),
    (Truncated, Some(Stop::Invalid)),
    (Collision, Some(Stop::Peer)),
    (Silent, Some(Stop::Timeout)),
    (Cancel, Some(Stop::Cancelled)),
    (Peer, Some(Stop::Peer)),
    (Network, Some(Stop::Network)),
    (Expired, Some(Stop::Expired)),
    (Retry, None),
];
static WAITING: AtomicBool = AtomicBool::new(false);

fn serve(mut node: Node, case: Case) -> std::io::Result<()> {
    announce(&mut node, case == Collision)?;
    if case == Collision {
        return node.closed();
    }
    node.send(ListEntitiesDoneResponse {})?;
    let mut seq = 0;
    for index in 0..4 {
        let previous = if case == Retry { 80 } else { 40 } + index;
        let id = previous + 1;
        call(&mut node, &mut seq, 11, &[1])?;
        reply(
            &mut node,
            seq,
            format!(r#"{{"boot":7,"last_id":{previous},"items":[{{"id":{previous}}}]}}"#),
        )?;
        call(&mut node, &mut seq, 12, &[previous])?;
        if case == Four && index == 0 {
            reply(
                &mut node,
                seq,
                format!(r#"{{"boot":7,"last_id":{previous},"items":[]}}"#),
            )?;
            call(&mut node, &mut seq, 12, &[previous])?;
        }
        if case == Silent || (index == 1 && matches!(case, Cancel | Peer | Network | Expired)) {
            if case != Silent {
                WAITING.store(true, Ordering::Release);
                if case == Cancel {
                    println!("IR pending | C cancel");
                }
            }
            return node.closed();
        }
        let seq_id = if index == 1 && case == Duplicate {
            previous
        } else {
            id
        };
        let similar = case == Repeat;
        let age = if case == Late { 60000 } else { 0 };
        reply(
            &mut node,
            if case == WrongCall { seq - 1 } else { seq },
            format!(
                r#"{{"boot":7,"last_id":{seq_id},"items":[{{"id":{seq_id},"age_ms":{age},"similar":{similar},"length":99}}]}}"#
            ),
        )?;
        if seq_id != id || matches!(case, Repeat | Late | WrongCall) {
            return node.closed();
        }
        for offset in [0, 96] {
            call(&mut node, &mut seq, 13, &[id, offset])?;
            let boot = if offset == 96 && case == Reboot { 8 } else { 7 };
            let (part, next) = if offset == 0 {
                ([500, -600].repeat(48), 96)
            } else {
                (vec![500, -600, if index < 2 { 510 } else { 710 }], -1)
            };
            let next = if case == Truncated { -1 } else { next };
            reply(
                &mut node,
                seq,
                format!(
                    r#"{{"boot":{boot},"id":{id},"length":99,"similar":false,"timings_us":{part:?},"next_offset":{next}}}"#
                ),
            )?;
            if boot != 7 || case == Truncated {
                return node.closed();
            }
        }
    }
    node.closed()
}

#[cfg(target_os = "espidf")]
fn key() -> Option<u8> {
    unsafe extern "C" {
        fn read(fd: i32, out: *mut u8, len: usize) -> isize;
    }
    let mut byte = 0;
    // SAFETY: IDF console input is nonblocking. The buffer holds one byte.
    (unsafe { read(0, &mut byte, 1) } == 1).then_some(byte.to_ascii_uppercase())
}

fn request(retry: bool) -> bool {
    let expected = if retry { b'R' } else { b'S' };
    println!(
        "IR local {} | C cancel",
        if retry { "R retry" } else { "S start" }
    );
    #[cfg(target_os = "espidf")]
    loop {
        match key() {
            Some(k) if k == expected => return true,
            Some(b'C') => return false,
            _ => std::thread::sleep(Duration::from_millis(10)),
        }
    }
    #[cfg(not(target_os = "espidf"))]
    {
        let _ = expected;
        true
    }
}

pub fn run(rt: &tokio::runtime::Runtime) -> bool {
    if !request(false) {
        return false;
    }
    let mut cases = CASES.iter();
    let listener = responder::listen(cases.len(), move |node| {
        serve(node, cases.next().unwrap().0)
    });
    let mut retry = false;
    let mut library = Vec::new();
    for &(case, expected) in CASES {
        WAITING.store(false, Ordering::Release);
        if case != Four && !request(retry) {
            listener.cancel();
            return false;
        }
        let selected = Scope {
            peer: 1,
            network: 1,
            setup: 1,
            expires: Instant::now() + Duration::from_secs(30),
        };
        let current = |_count: usize| {
            #[cfg(target_os = "espidf")]
            if key() == Some(b'C') {
                return None;
            }
            let mut scope = selected;
            if WAITING.load(Ordering::Acquire) {
                match case {
                    Peer => scope.peer += 1,
                    Network => scope.network += 1,
                    Expired => scope.expires = Instant::now(),
                    #[cfg(not(target_os = "espidf"))]
                    Cancel => return None,
                    _ => {}
                }
            }
            Some(scope)
        };
        let attempt = Session {
            selected,
            current,
            press_timeout: if case == Silent {
                Duration::from_millis(350)
            } else {
                Duration::from_secs(3)
            },
        };
        let result = rt.block_on(attempt.learn());
        if matches!(result, Err(Stop::Cancelled))
            && (case != Cancel || !WAITING.load(Ordering::Acquire))
        {
            listener.cancel();
            println!("IR learn stopped Cancelled");
            return false;
        }
        assert_eq!(result.as_ref().err().copied(), expected, "{case:?}");
        retry = result.is_err();
        match result {
            Ok(records) => {
                assert_eq!(records.len(), 4);
                for (i, record) in records.iter().enumerate() {
                    let press = record.capture();
                    let first = if case == Retry { 81 } else { 41 };
                    assert_eq!(press.id.unwrap().parts(), (7, first + i as u32));
                    assert_eq!(press.repeat, Repeat::NotFlagged);
                    assert_eq!(press.carrier, Carrier::Unknown);
                    assert_eq!(press.waveform.timings_us().len(), 99);
                    assert_eq!(
                        press.waveform.timings_us()[98],
                        if i < 2 { 510 } else { 710 }
                    );
                }
                library = records;
                println!("IR learn 4/4 complete");
            }
            Err(reason) => {
                // Only a complete batch can replace the prior in-memory fixture.
                assert_eq!(library.len(), 4);
                for (i, record) in library.iter().enumerate() {
                    let prior = record.capture();
                    assert_eq!(prior.id.unwrap().parts(), (7, 41 + i as u32));
                    assert_eq!(
                        prior.waveform.timings_us()[98],
                        if i < 2 { 510 } else { 710 }
                    );
                }
                println!("IR learn stopped {reason:?}");
            }
        }
    }
    listener.finish();
    println!("IR receive checks passed");
    true
}

#[cfg(test)]
#[test]
fn private_presses() {
    let _port = crate::TEST_PORT.lock().unwrap();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    assert!(run(&runtime));
}
