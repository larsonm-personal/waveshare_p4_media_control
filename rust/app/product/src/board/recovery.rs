//! ESP-EMU fault injection, compiled only in the isolated recovery image.
//! Commands are short, non-IP frames on the test UART. Normal emulator
//! and release builds have neither this decoder nor the test trust root.
#[cfg(feature = "board")]
compile_error!("network trials are for ESP-EMU only");

use super::*;
use std::sync::atomic::AtomicU8;

enum Trial {
    Lease([u8; 5]),
    Heap(u8),
}

static NEXT: Mutex<Option<Trial>> = Mutex::new(None);
static FAILURES: AtomicU8 = AtomicU8::new(1);

pub(super) fn accept(packet: &[u8]) -> bool {
    let trial = match *packet {
        [0, host, mask, bars, fail, network] => Trial::Lease([host, mask, bars, fail, network]),
        [0, b'H', id] => Trial::Heap(id),
        _ => return false,
    };
    *NEXT.lock().unwrap() = Some(trial);
    WAKE.signal();
    true
}

pub(super) fn attempt(page: &str) -> Result<()> {
    println!("Trial listener attempt on {page}");
    if FAILURES
        .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| n.checked_sub(1))
        .is_ok()
    {
        return Err("Cannot start HTTPS".into());
    }
    Ok(())
}

pub(super) fn poll(room: &mut Room, web: &mut inbox::Listener) -> Result<()> {
    let update = NEXT.lock().unwrap().take();
    let [host, mask, bars, fail, network] = match update {
        None => return Ok(()),
        Some(Trial::Lease(args)) => args,
        Some(Trial::Heap(id)) => {
            use crate::platform::heap::Heap;
            // Sample both pools together on the owner task, away from
            // the UART and HTTP stacks. No changes to the release API.
            let a = Heap::Internal.snapshot();
            let b = Heap::Psram.snapshot();
            println!(
                "Trial heap {id} {} {} {} {} {} {} {} {}",
                a.free, a.largest, a.minimum, a.blocks, b.free, b.largest, b.minimum, b.blocks
            );
            return Ok(());
        }
    };
    if host == 255 {
        if !sdk::media_trial_time() {
            return Err("Trial time failed".into());
        }
        return Ok(());
    }
    let mut station = Station::default();
    if host != 0 {
        station.interface = "wifi".into();
        station.ssid = if network == 0 {
            "Puck fixture"
        } else {
            "Second fixture"
        }
        .into();
        station.mask = [255, 255, 255, mask];
        station.address = [192, 0, 2, host];
        if station.lan(&station.ssid).is_none() || !sdk::media_trial_lease(host, mask) {
            return Err("Invalid trial lease".into());
        }
    }
    FAILURES.store(fail, Ordering::Release);
    room.apply_lease(web, station, (host != 0).then_some(bars), "Trial offline")?;
    println!("Trial lease {host} {mask} {bars}");
    Ok(())
}
