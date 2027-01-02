//! Disposable benchmark only. The emulator places a read-only test window
//! after the application. No filesystem, network or transmitter.
use ir_match::{Error, Options, Query};
use ir_records::{Capture, CaptureId, Carrier, Repeat, Waveform};
use std::time::Instant;

unsafe extern "C" {
    fn esp_flash_read(chip: *mut std::ffi::c_void, buf: *mut u8, offset: u32, len: u32) -> i32;
}

struct Flash(u32);
impl Flash {
    fn read(&mut self, buf: &mut [u8]) -> Result<(), Error> {
        let len = buf.len() as u32;
        if len > 0x400000 - self.0 {
            return Err(Error::Unavailable);
        }
        // SAFETY: The checked range fits this 4 MiB image and the writable
        // buffer. A null chip selects the default SPI flash.
        if unsafe { esp_flash_read(std::ptr::null_mut(), buf.as_mut_ptr(), self.0, len) } != 0 {
            return Err(Error::Unavailable);
        }
        self.0 += len;
        Ok(())
    }
}

#[inline(never)]
pub fn run() {
    let mut flash = Flash(0x180000);
    let mut size = [0; 4];
    flash.read(&mut size).unwrap();
    let size = u32::from_le_bytes(size) as usize;
    let mut raw = [[0i32; 91]; 4];
    for pair in raw.chunks_exact_mut(2) {
        let mut frame = [0; 91 * 4];
        flash.read(&mut frame).unwrap();
        for (i, bytes) in frame.chunks_exact(4).enumerate() {
            let pulse = i32::from_le_bytes(bytes.try_into().unwrap());
            pair[0][i] = pulse - 8;
            pair[1][i] = pulse + 8;
        }
    }
    let captures = std::array::from_fn(|i| Capture {
        waveform: Waveform::new(&raw[i], 91).unwrap(),
        id: Some(CaptureId::new(1, i as u32 + 1).unwrap()),
        carrier: Carrier::Unknown,
        repeat: Repeat::NotFlagged,
    });
    let start = Instant::now();
    let query = Query::new(captures, Options::default()).unwrap();
    let report = query.search(size, |buf| flash.read(buf), "", &[]).unwrap();
    let us = start.elapsed().as_micros();
    assert_eq!(report.best_count(), 1);
    let best = &report.matches[0];
    assert_eq!(best.profile, "AV Receiver/Denon/DNK-04-01");
    assert_eq!(best.worst_us(), 8);
    println!(
        "IR matching profiles={} bytes={size} us={us}",
        report.searched
    );
}
