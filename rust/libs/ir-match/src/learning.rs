//! Private receive staging shared by the encrypted trial and the guide.
//! Callers verify peer, age, page continuity and repeat flags before push.
use alloc::vec::Vec;
use ir_records::{Capture, CaptureId, Carrier, Error, MAX_TIMINGS, Repeat, Waveform};

#[derive(Clone)]
pub struct Recording {
    raw: Vec<i32>,
    id: CaptureId,
}

impl Recording {
    pub fn capture(&self) -> Capture<'_> {
        Capture {
            waveform: Waveform::new(&self.raw, self.raw.len()).expect("validated capture"),
            id: Some(self.id),
            carrier: Carrier::Unknown,
            repeat: Repeat::NotFlagged,
        }
    }
}

#[derive(Default)]
pub struct Batch {
    records: Vec<Recording>,
    used: usize,
}

impl Batch {
    pub fn remaining(&self) -> usize {
        MAX_TIMINGS - self.used
    }

    pub fn records(&self) -> &[Recording] {
        &self.records
    }

    pub fn push(&mut self, id: CaptureId, length: usize, raw: Vec<i32>) -> Result<(), Error> {
        if self.records.len() == 4 || length > self.remaining() {
            return Err(Error::Count);
        }
        if let Some(previous) = self.records.last() {
            if previous.id.parts().0 != id.parts().0 {
                return Err(Error::Identity);
            }
            if previous.id >= id {
                return Err(Error::Duplicate);
            }
        }
        Waveform::new(&raw, length)?;
        self.records.push(Recording { raw, id });
        self.used += length;
        Ok(())
    }

    pub fn into_records(self) -> Vec<Recording> {
        self.records
    }
}
