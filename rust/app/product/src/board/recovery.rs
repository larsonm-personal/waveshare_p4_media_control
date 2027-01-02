//! ESP-EMU fault injection, compiled only in the isolated recovery image.
//! Commands are short, non-IP frames on the test UART. Normal emulator
//! and release builds have neither this decoder nor the test trust root.
#[cfg(feature = "board")]
compile_error!("network trials are for ESP-EMU only");

use super::*;
use crate::platform::{
    heap::{Heap, Monitor},
    micros,
};
use puck_equipment::{Check, Driver, Job, Op, Response, Sample, drivers};
use std::sync::atomic::AtomicU8;

// Arm one ordinary poll. Only the worker that owns the receiver can
// consume the request. Pairing and writes never start a measurement.
static MEASURE: AtomicU8 = AtomicU8::new(0);

#[derive(Default)]
pub(super) struct MeasuredAvr(drivers::Avr);

impl Driver for MeasuredAvr {
    fn reset(&mut self, config: &puck_profiles::Subscription) {
        self.0.reset(config);
    }

    fn period(&self) -> u32 {
        self.0.period()
    }

    fn run(&mut self, job: &Job, sample: &mut Sample, check: &Check) -> Response {
        let id = if matches!(job.op, Op::Poll) {
            MEASURE.swap(0, Ordering::AcqRel)
        } else {
            0
        };
        if id == 0 {
            return self.0.run(job, sample, check);
        }
        let monitor = Monitor::start().ok();
        let internal = Heap::Internal.snapshot();
        let psram = Heap::Psram.snapshot();
        let start = micros();
        let response = self.0.run(job, sample, check);
        let elapsed = micros() - start;
        let internal_end = Heap::Internal.snapshot();
        let psram_end = Heap::Psram.snapshot();
        let local = monitor.is_some();
        drop(monitor);
        println!(
            "Trial poll {id} {local} {elapsed} {} {} {} {} {} {} {} {} {} {} {} {}",
            sample.receiver().is_some(),
            sample.signal_at != 0,
            internal.free,
            internal.largest,
            internal_end.minimum,
            internal_end.free,
            internal_end.largest,
            psram.free,
            psram.largest,
            psram_end.minimum,
            psram_end.free,
            psram_end.largest
        );
        response
    }
}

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
        [0, b'D', id @ 1..=255] => {
            MEASURE.store(id, Ordering::Release);
            return true;
        }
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
        room.trial_link = station.clone();
    }
    FAILURES.store(fail, Ordering::Release);
    room.apply_lease(web, station, (host != 0).then_some(bars), "Trial offline")?;
    println!("Trial lease {host} {mask} {bars}");
    Ok(())
}
