//! Encrypted ESPHome feasibility check. Only a synthetic loopback node is allowed.
#![warn(clippy::undocumented_unsafe_blocks)]

#[cfg(target_os = "espidf")]
mod board;
#[cfg(all(feature = "client", any(test, target_os = "espidf")))]
mod client;
#[cfg(all(feature = "loopback", any(test, target_os = "espidf")))]
mod fallback;
#[cfg(all(feature = "client", any(test, target_os = "espidf")))]
use ir_history::link;
#[cfg(all(feature = "matching", target_os = "espidf"))]
mod matching;
#[cfg(all(feature = "loopback", any(test, target_os = "espidf")))]
mod peer;
#[cfg(all(feature = "receive", any(test, target_os = "espidf")))]
use ir_history::receive;
#[cfg(all(feature = "receive", any(test, target_os = "espidf")))]
mod rehearsal;
#[cfg(all(
    any(feature = "receive", feature = "loopback"),
    any(test, target_os = "espidf")
))]
use ir_history::responder;

#[cfg(all(test, any(feature = "loopback", feature = "receive")))]
static TEST_PORT: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(all(test, feature = "loopback"))]
#[test]
fn encrypted_delivery_and_stops() {
    let _port = TEST_PORT.lock().unwrap();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    check(&runtime);
}

#[cfg(all(feature = "loopback", any(test, target_os = "espidf")))]
fn check(rt: &tokio::runtime::Runtime) {
    use client::Delivery::*;
    use peer::Case::*;
    use tokio::time::{Duration, Instant};
    const CASES: &[(peer::Case, client::Delivery)] = &[
        (WrongVersion, Rejected),
        (DifferentNode, Rejected),
        (DifferentDevice, Rejected),
        (ReceiveOnly, Rejected),
        (Ambiguous, Rejected),
        (Cancel, Cancelled),
        (Dropped, Unavailable),
        (Stalled, Unavailable),
        (Ready, Submitted),
    ];
    fallback::stopped();
    let listener = peer::start(CASES);
    assert_eq!(
        rt.block_on(client::send(Instant::now(), || true)),
        Cancelled
    );
    for &(case, expected) in CASES {
        let result = if matches!(case, Ready | Cancel | Dropped) {
            rt.block_on(fallback::retry(case == Cancel))
        } else {
            rt.block_on(client::send(
                Instant::now()
                    + if case == Stalled {
                        Duration::from_millis(700)
                    } else {
                        Duration::from_secs(5)
                    },
                || true,
            ))
        };
        println!("IR {case:?} result {result:?}");
        assert_eq!(result, expected, "{case:?}");
    }
    listener.finish();
    println!("IR verified {} exchanges", CASES.len());
}
