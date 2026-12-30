//! The preflight and resulting evidence must refer to the same receiver,
//! signal and generation that authorized the original command.
use crate::half_db;
use avr_control::owned::Zone;
use puck_policy::level::Level;

#[derive(Clone, Default, Copy)]
pub struct Evidence {
    pub operation: u64,
    pub receipt: u64,
    pub started: u64,
    pub received: u64,
    pub sample: Option<Level>,
    pub source: u64,
}
pub fn sample(z: &Zone) -> Option<Level> {
    if !z.view().can_read_signal() {
        return None;
    }
    Some(Level {
        half_db: half_db(z.db?)?,
        muted: z.muted?,
    })
}
