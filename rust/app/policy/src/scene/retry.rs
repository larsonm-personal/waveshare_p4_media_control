//! Retry state lives for one installed layout. Keep one deadline and one
//! skip flag per named outlet. All storage is fixed before the first tick.
use super::*;
use guarded_sequence::{Budget, Next, Wait};

pub(super) struct Outlets {
    budgets: Box<[Budget<Power>]>,
    skipped: Box<[bool]>,
    active: usize,
}

impl Outlets {
    pub(super) fn new(count: usize) -> Self {
        let count = count.min(PORTS);
        Self {
            budgets: vec![Budget::default(); count].into_boxed_slice(),
            skipped: vec![false; count].into_boxed_slice(),
            active: 0,
        }
    }

    pub(super) fn len(&self) -> usize {
        self.budgets.len()
    }

    pub(super) fn reset(&mut self) {
        self.budgets[..self.active].fill(Budget::default());
        self.active = 0;
        self.new_stage();
    }

    pub(super) fn new_stage(&mut self) {
        self.skipped.fill(false);
    }

    pub(super) fn skipped(&self, slot: u8) -> Option<bool> {
        self.skipped.get(usize::from(slot)).copied()
    }

    fn budget(&mut self, slot: u8) -> Option<&mut Budget<Power>> {
        let i = usize::from(slot);
        let lane = self.budgets.get_mut(i)?;
        self.active = self.active.max(i + 1);
        Some(lane)
    }

    fn satisfy(&mut self, world: &impl World, decision: Decision) {
        let cmd = decision.command;
        for (i, lane) in self.budgets[..self.active].iter_mut().enumerate() {
            if let Command::Outlet(outlet) = cmd
                && i == usize::from(outlet.slot)
                && decision.phase == Phase::Missing
            {
                continue;
            }
            if let Some(requested) = lane.key()
                && world.outlet(i as u8).value == requested
            {
                *lane = Budget::default();
            }
        }
    }
}

impl Sequence {
    pub(super) fn wait(&mut self, p: Plan, now: u64, cmd: Command) -> Decision {
        let wait = if let Command::Outlet(outlet) = cmd {
            let Some(lane) = self.outlets.budget(outlet.slot) else {
                return Decision::new(Phase::Failed, cmd);
            };
            self.window.wait(lane, now, p.limits)
        } else {
            self.window.wait(&mut self.primary, now, p.limits)
        };
        match wait {
            Wait::Until {
                remaining,
                attempt,
                inherited,
            } => Decision {
                phase: if inherited {
                    Phase::Finishing
                } else {
                    Phase::Confirming
                },
                command: cmd,
                remaining,
                attempt,
            },
            Wait::Failed(attempt) => Decision {
                phase: Phase::Failed,
                command: cmd,
                remaining: 0,
                attempt,
            },
            Wait::Done => Decision::default(),
        }
    }

    pub(super) fn reconcile(
        &mut self,
        p: Plan,
        w: &impl World,
        now: u64,
        audio: Option<AudioSetting>,
        mut next: Decision,
    ) -> Decision {
        let cmd = next.command;
        let seen = w.seen();
        self.outlets.satisfy(w, next);
        if self.primary.sent()
            && self
                .primary
                .key()
                .is_some_and(|prev| !prev.unresolved(&seen, audio))
        {
            self.primary = Budget::default();
        }
        if !matches!(next.phase, Phase::Send | Phase::Missing) {
            return next;
        }
        let write = next.phase == Phase::Send;
        let result = if let Command::Outlet(outlet) = cmd {
            let Some(lane) = self.outlets.budget(outlet.slot) else {
                return Decision::new(Phase::Failed, cmd);
            };
            let target = Power::from(outlet.on);
            let status = lane.advance(
                target,
                lane.key() == Some(target),
                write,
                Some(w.outlet(outlet.slot).time),
                now,
                p.limits,
            );
            next.attempt = lane.attempt();
            if status == Next::Exhausted && outlet.optional {
                *lane = Budget::default();
                self.outlets.skipped[usize::from(outlet.slot)] = true;
                self.window.extend(p.limits.interval());
                next.phase = Phase::Skipped;
                return next;
            }
            status
        } else {
            let same = self.primary.key().is_some_and(|old| {
                (cmd.device() == old.device() && cmd.setting() == old.setting())
                    || (!write && old.unresolved(&seen, audio))
            });
            let retry =
                matches!(cmd.device(), Device::Input | Device::Audio).then_some(seen.input_time);
            let status = self.primary.advance(cmd, same, write, retry, now, p.limits);
            next.attempt = self.primary.attempt();
            if status == Next::Exhausted {
                next.command = self.primary.key().unwrap_or(cmd);
            }
            status
        };
        next.phase = match result {
            Next::Write => Phase::Send,
            Next::Read => Phase::Missing,
            Next::Confirm => Phase::Confirming,
            Next::Exhausted => Phase::Failed,
        };
        next
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_follows_the_installed_roles_and_reuses_both_buffers() {
        for count in [0, 1, 2, 17, PORTS] {
            let mut table = Outlets::new(count);
            let bytes = std::mem::size_of_val(table.budgets.as_ref())
                + std::mem::size_of_val(table.skipped.as_ref());
            assert_eq!(
                bytes,
                count * (size_of::<Budget<Power>>() + size_of::<bool>())
            );
            let ptrs = (table.budgets.as_ptr(), table.skipped.as_ptr());
            for slot in 0..=u8::MAX {
                let valid = usize::from(slot) < count;
                assert_eq!(table.budget(slot).is_some(), valid);
                assert_eq!(table.skipped(slot).is_some(), valid);
            }
            table.skipped.fill(true);
            table.reset();
            assert_eq!(table.active, 0);
            assert!(!table.skipped.contains(&true));
            assert_eq!(ptrs, (table.budgets.as_ptr(), table.skipped.as_ptr()));
        }
    }
}
