//! Pair a local press with an invalidation and the next complete refresh.
//! No coordinates, control names or Webmin actions enter the samples.
use std::fmt;
use std::mem;

const TIMEOUT_US: u64 = 5_000_000;

#[derive(Default)]
pub(super) struct Locks {
    count: u32,
    wait: u64,
    held: u64,
    max_wait: u64,
    max_held: u64,
}

impl Locks {
    pub fn record(&mut self, wait: u64, held: u64) {
        self.count += 1;
        self.wait += wait;
        self.held += held;
        self.max_wait = self.max_wait.max(wait);
        self.max_held = self.max_held.max(held);
    }
}

impl fmt::Display for Locks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "locks={} lock_wait={} lock_held={} max_wait={} max_held={}",
            self.count, self.wait, self.held, self.max_wait, self.max_held
        )
    }
}

#[derive(Default)]
pub(super) struct Presses {
    down: u32,
    paired: u32,
    skipped: u32,
    queue: u64,
    prepare: u64,
    refresh: u64,
    worst: u32,
    samples: [u32; 32],
}

impl Presses {
    pub fn active(&self) -> bool {
        self.down != 0 || self.paired != 0 || self.skipped != 0
    }

    pub fn distribution(&mut self) -> super::Distribution {
        let n = self.samples.len().min(self.paired as usize);
        super::distribution(&mut self.samples[..n], self.paired)
    }
}

impl fmt::Display for Presses {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "down={} paired={} skipped={} queue={} prepare={} refresh={} max={}",
            self.down,
            self.paired,
            self.skipped,
            self.queue,
            self.prepare,
            self.refresh,
            self.worst
        )
    }
}

struct Press {
    down: u64,
    published: Option<(u64, u64)>,
}

#[derive(Default)]
pub(super) struct Probe {
    pub locks: Locks,
    presses: Presses,
    pending: Option<Press>,
}

impl Probe {
    fn cancel(&mut self) {
        if self.pending.take().is_some() {
            self.presses.skipped += 1;
        }
    }

    // Ignore ambiguous pairs rather than timing an unrelated update. This
    // measures stationary presses. A move, release or loss ends the sample.
    pub fn contact(&mut self, down: bool, now: u64) {
        self.cancel();
        if down {
            self.presses.down += 1;
            self.pending = Some(Press {
                down: now,
                published: None,
            });
        }
    }

    pub fn publish(&mut self, acquired: u64, now: u64, changed: bool) {
        let Some(press) = &mut self.pending else {
            return;
        };
        if press.published.is_some() && !changed {
            return;
        }
        if !changed || press.published.is_some() || acquired < press.down || acquired > now {
            self.cancel();
            return;
        }
        press.published = Some((acquired, now));
    }

    pub fn complete(&mut self, now: u64) {
        let Some(Press {
            down,
            published: Some((acquired, published)),
        }) = self.pending
        else {
            return;
        };
        if now < published || now - down > TIMEOUT_US {
            self.cancel();
            return;
        }
        self.pending = None;
        let elapsed = (now - down) as u32;
        let p = &mut self.presses;
        if let Some(sample) = p.samples.get_mut(p.paired as usize) {
            *sample = elapsed;
        }
        p.paired += 1;
        p.queue += acquired - down;
        p.prepare += published - acquired;
        p.refresh += now - published;
        p.worst = p.worst.max(elapsed);
    }

    pub fn take(&mut self, now: u64) -> (Locks, Presses) {
        if self
            .pending
            .as_ref()
            .is_some_and(|p| now.saturating_sub(p.down) > TIMEOUT_US)
        {
            self.cancel();
        }
        (mem::take(&mut self.locks), mem::take(&mut self.presses))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measurements_cross_windows_but_never_reuse_a_press() {
        let mut probe = Probe::default();
        probe.locks.record(400, 1000);
        probe.locks.record(120, 2000);
        probe.contact(true, 120);
        probe.complete(140); // A redraw before the press is collected.
        probe.publish(200, 500, true);
        let (locks, pending) = probe.take(550);
        assert_eq!(
            locks.to_string(),
            "locks=2 lock_wait=520 lock_held=3000 max_wait=400 max_held=2000"
        );
        assert!(pending.active());
        assert_eq!((pending.down, pending.paired, pending.skipped), (1, 0, 0));
        probe.publish(560, 580, false);
        probe.complete(600);
        probe.complete(800);
        let (_, mut done) = probe.take(850);
        assert_eq!(
            done.to_string(),
            "down=0 paired=1 skipped=0 queue=80 prepare=300 refresh=100 max=480"
        );
        assert_eq!(done.distribution().0, Some((480, 480)));
        assert!(!probe.take(900).1.active());
    }

    #[test]
    fn cancelled_superseded_or_unchanged_frames_are_never_samples() {
        let mut probe = Probe::default();
        probe.contact(true, 10);
        probe.contact(true, 20);
        probe.publish(25, 28, false);
        probe.contact(true, 30);
        probe.publish(31, 32, true);
        probe.contact(false, 34);
        probe.contact(true, 40);
        probe.publish(41, 42, true);
        probe.publish(43, 44, true);
        probe.complete(45);
        probe.contact(true, 50);
        probe.publish(51, 52, true);
        probe.complete(TIMEOUT_US + 51);
        probe.contact(true, TIMEOUT_US + 60);
        let (_, done) = probe.take(2 * TIMEOUT_US + 65);
        assert_eq!((done.down, done.paired, done.skipped), (6, 0, 6));
    }

    #[test]
    fn burst_uses_every_press_for_totals_and_suppresses_partial_quantiles() {
        let mut probe = Probe::default();
        for n in 0..33 {
            let t = n * 100;
            probe.contact(true, t);
            probe.publish(t + 10, t + 25, true);
            probe.complete(t + 30 + n);
        }
        let (_, mut done) = probe.take(4000);
        assert_eq!(done.paired, 33);
        assert_eq!(done.worst, 62);
        assert_eq!(done.distribution().0, None);
    }
}
