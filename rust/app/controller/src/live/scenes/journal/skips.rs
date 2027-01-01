//! A skip applies to one step, even when the same switch is used again.
//! Keep one flag per slot and stage. Only the short list needs labels.
use super::*;

#[derive(Default)]
pub(super) struct Skips {
    before: Vec<bool>,
    after: Vec<bool>,
    sound: Vec<Command>,
    examples: Vec<(Command, Option<Stage>)>,
    pub(super) count: usize,
}

impl Skips {
    pub(super) fn outlet(&self, stage: Stage, slot: usize) -> bool {
        let flags = match stage {
            Stage::Entry => &self.before,
            Stage::After => &self.after,
            Stage::Guard => return false,
        };
        flags.get(slot).copied().unwrap_or(false)
    }

    pub(super) fn setting(&self, key: AudioSetting) -> bool {
        self.sound.contains(&Command::Audio(key))
    }

    pub(super) fn skip_switch(&mut self, stage: Stage, goal: OutletCommand) {
        let flags = match stage {
            Stage::Entry => &mut self.before,
            Stage::After => &mut self.after,
            Stage::Guard => return,
        };
        let slot = usize::from(goal.slot);
        if slot >= flags.len() {
            flags.resize(slot + 1, false);
        }
        if !flags[slot] {
            flags[slot] = true;
            self.record(Command::Outlet(goal), Some(stage));
        }
    }

    pub(super) fn skip_sound(&mut self, cmd: Command) {
        if !self.sound.contains(&cmd) {
            self.sound.push(cmd);
            self.record(cmd, None);
        }
    }

    fn record(&mut self, cmd: Command, stage: Option<Stage>) {
        self.count += 1;
        if self.examples.len() < EXAMPLES {
            self.examples.push((cmd, stage));
        }
    }

    pub(super) fn advice(&self) -> &'static str {
        if self.sound.is_empty() {
            "Check the skipped switches and their Home Assistant links."
        } else if self.sound.len() == self.count {
            "Check available sound settings for the current signal."
        } else {
            "Check optional links and available sound settings."
        }
    }

    pub(super) fn labels(&self, cfg: &Config, slot: usize) -> Vec<String> {
        let steps = &cfg.targets[slot].switches;
        self.examples
            .iter()
            .map(|&(cmd, stage)| {
                let name = device(cmd, cfg.switches());
                if let Command::Outlet(goal) = cmd {
                    let same =
                        |step: &puck_config::roles::Target| step.slot == usize::from(goal.slot);
                    if steps.before.iter().any(same) && steps.after_route.iter().any(same) {
                        return match stage {
                            Some(Stage::Entry) => format!("{name} (before route)"),
                            Some(Stage::After) => format!("{name} (after route)"),
                            _ => name.to_owned(),
                        };
                    }
                }
                name.to_owned()
            })
            .collect()
    }
}
