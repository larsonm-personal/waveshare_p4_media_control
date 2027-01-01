//! TinyUSB acknowledges FIFO space before the host has read the bytes.
//! Count completions across all replies, including the pending comparison.
use crate::prelude::Result;

pub(super) trait Endpoint {
    fn write(&mut self, bytes: &[u8]) -> usize;
    fn completed(&self) -> u32;
    fn connected(&self) -> bool;
    fn now(&self) -> u64;
    fn pause(&mut self);
}

pub struct Replies {
    queued: u32,
}

impl Replies {
    pub(super) fn new(completed: u32) -> Self {
        Self { queued: completed }
    }

    pub(super) fn send(
        &mut self,
        port: &mut impl Endpoint,
        mut bytes: &[u8],
        drain: bool,
        cancel: impl Fn() -> bool,
    ) -> Result<()> {
        // Share one deadline across short writes, FIFO stalls and completion.
        let start = port.now();
        while !bytes.is_empty() || (drain && port.completed() != self.queued) {
            if cancel() {
                return Err("Transfer cancelled".into());
            }
            if !port.connected() {
                return Err("Disconnected".into());
            }
            if port.now().saturating_sub(start) >= 5000 {
                return Err("USB reply timed out".into());
            }
            if !bytes.is_empty() {
                let n = port.write(bytes);
                bytes = bytes.get(n..).ok_or("USB count mismatch")?;
                self.queued = self.queued.wrapping_add(n as u32);
                if n != 0 {
                    continue;
                }
            }
            port.pause();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use puck_update::wire::{Packet, finish_reply};
    use std::cell::Cell;

    #[derive(Default)]
    struct Port {
        time: u64,
        stalled_until: u64,
        detach: Option<u64>,
        completed: u32,
        // Deliver completion notifications in successive simulated ticks.
        completions: std::collections::VecDeque<u32>,
        bytes: Vec<u8>,
    }

    impl Endpoint for Port {
        fn write(&mut self, bytes: &[u8]) -> usize {
            if self.time < self.stalled_until {
                return 0;
            }
            let n = bytes.len().min(7);
            self.bytes.extend_from_slice(&bytes[..n]);
            n
        }
        fn completed(&self) -> u32 {
            self.completed
        }
        fn connected(&self) -> bool {
            self.detach.is_none_or(|time| self.time < time)
        }
        fn now(&self) -> u64 {
            self.time
        }
        fn pause(&mut self) {
            self.time += 250;
            if let Some(n) = self.completions.pop_front() {
                self.completed = self.completed.wrapping_add(n);
            }
        }
    }

    #[test]
    fn final_reply_waits_for_all_bytes_even_across_counter_wrap() {
        let review = Packet::Review(b"comparison").encode();
        let accepted = finish_reply(true, 4096);
        let mut port = Port {
            completed: u32::MAX - 3,
            completions: [review.len() as u32, 0, accepted.len() as u32 - 1, 1].into(),
            ..Default::default()
        };
        let mut replies = Replies::new(port.completed());
        replies.send(&mut port, &review, false, || false).unwrap();
        assert_eq!(port.time, 0);
        replies.send(&mut port, &accepted, true, || false).unwrap();
        assert_eq!(port.time, 1000);
        assert_eq!(port.bytes, [review, accepted].concat());
    }

    #[test]
    fn detach_ends_the_wait_and_a_new_session_can_reject_cleanly() {
        let mut port = Port {
            detach: Some(250),
            completions: [4].into(),
            ..Default::default()
        };
        let mut replies = Replies::new(port.completed());
        let result = replies.send(&mut port, &finish_reply(true, 4096), true, || false);
        assert_eq!(result.unwrap_err(), "Disconnected");
        assert_eq!(port.time, 250);

        port.detach = None;
        port.bytes.clear();
        let rejection = finish_reply(false, 4096);
        port.completions.push_back(rejection.len() as u32);
        let mut next = Replies::new(port.completed());
        next.send(&mut port, &rejection, true, || false).unwrap();
        assert_eq!(port.bytes, rejection);
        assert_eq!(port.time, 500);
    }

    #[test]
    fn fifo_stalls_and_missing_completion_share_one_deadline() {
        for stalled_until in [0, 4750, 6000] {
            let mut port = Port {
                stalled_until,
                ..Default::default()
            };
            let mut replies = Replies::new(0);
            let result = replies.send(&mut port, &finish_reply(false, 0), true, || false);
            assert_eq!(result.unwrap_err(), "USB reply timed out");
            assert_eq!(port.time, 5000);
            assert_eq!(port.bytes.is_empty(), stalled_until > 5000);
        }
    }

    #[test]
    fn cancellation_interrupts_a_blocked_progress_reply() {
        let mut port = Port {
            stalled_until: 5000,
            ..Default::default()
        };
        let cancelled = Cell::new(false);
        let result = Replies::new(0).send(&mut port, &Packet::Progress(32).encode(), false, || {
            cancelled.replace(true)
        });
        assert_eq!(result.unwrap_err(), "Transfer cancelled");
        assert_eq!(port.time, 250);
        assert!(port.bytes.is_empty());
    }
}
