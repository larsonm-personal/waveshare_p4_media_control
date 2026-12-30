//! The public scene settings in receiver application order. Applying
//! mode or loudness can change which compression choices are available.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum AudioSetting {
    #[default]
    Mode,
    Loudness,
    Compression,
    DynamicEq,
    DynamicVolume,
}

impl AudioSetting {
    pub const ALL: [Self; 5] = [
        Self::Mode,
        Self::Loudness,
        Self::Compression,
        Self::DynamicEq,
        Self::DynamicVolume,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Mode => "mode",
            Self::Loudness => "loudness",
            Self::Compression => "compression",
            Self::DynamicEq => "dynamic-eq",
            Self::DynamicVolume => "dynamic-volume",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Mode => "Sound mode",
            Self::Loudness => "Loudness",
            Self::Compression => "Compression",
            Self::DynamicEq => "Dynamic EQ",
            Self::DynamicVolume => "Dynamic Volume",
        }
    }
}

use super::{MAX_AGE, Plan, Power, Readings, Sample};

// A codec alternative is selected once the route is confirmed. The room
// controller describes the chosen branch only after this poll commits it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(u8)]
pub enum Branch {
    #[default]
    None,
    Then,
    Else,
    Skip,
    Fail,
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Audio {
    #[default]
    Ready,
    Missing,
    Set(AudioSetting),
    Observe(u64),
    Failed,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Choice {
    // A public plan position and a private operation identity are independent.
    pub priority: u8,
    pub setting: AudioSetting,
    pub matched: Option<bool>,
    pub branch: Branch,
}

#[derive(Debug, Default)]
pub struct AudioFacts<'a> {
    pub source_current: bool,
    pub rule: Option<Rule<'a>>,
    pub choices: &'a [Choice],
    // An optional pre-resolved setting is also useful to offline consumers.
    pub selected: Option<AudioSetting>,
}
#[derive(Debug, Clone, Copy)]
pub struct Rule<'a> {
    pub expected: &'a str,
    pub observed: &'a str,
    pub stamp: Sample,
    pub skip_unknown: bool,
}

fn codec(bytes: &str) -> impl Iterator<Item = u8> + '_ {
    // ASCII case and runs of spaces only. Preserve the '+' in DD+.
    let mut previous_space = false;
    bytes.trim_matches(' ').bytes().filter_map(move |x| {
        let duplicate = x == b' ' && previous_space;
        previous_space = x == b' ';
        (!duplicate).then_some(x.to_ascii_uppercase())
    })
}

impl Rule<'_> {
    // Both execution and preview reject a codec from a previous route.
    // Execution alone owns the observation window and its expiry policy.
    fn choice(self, now: u64, selected: u64, seen: &Readings<'_>, current: bool) -> Option<Branch> {
        let since = selected
            .max(seen.receiver.time.stable)
            .max(seen.input_time.stable);
        if !current
            || !seen.input_time.at_least(selected)
            || !self.stamp.at_least(since)
            || !self.stamp.fresh(now, MAX_AGE)
            || self.observed.trim_matches(' ').is_empty()
        {
            return None;
        }
        Some(if codec(self.observed).eq(codec(self.expected)) {
            Branch::Then
        } else {
            Branch::Else
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Comparison {
    pub guard: bool,
    pub input_current: bool,
    pub input_matches: bool,
    pub port_matches: bool,
    pub audio_current: bool,
    pub branch: Branch,
}

/// Evaluate a single observation. This cannot select a target, advance an
/// active deadline, consume a pending acknowledgement or generate a request.
pub fn compare(plan: Plan, seen: &Readings<'_>, facts: &AudioFacts<'_>, now: u64) -> Comparison {
    let changes = |goal, actual| goal != Power::Unknown && goal != actual;
    let guard = changes(plan.receiver, seen.receiver.value)
        || (plan.linked && changes(plan.tv, seen.tv.value));
    let input_current = seen.receiver.value == Power::On
        && seen.input_time.at_least(seen.receiver.time.stable)
        && seen.input_time.fresh(now, MAX_AGE)
        && !seen.input.is_empty();
    let input_matches = input_current && seen.input_matches();
    let port_matches = seen.tv.value == Power::On
        && seen.tv_time.stable >= seen.tv.time.stable
        && seen.tv_time.fresh(now, MAX_AGE)
        && seen.tv_port == seen.target_port;
    let audio_current = facts.source_current
        && input_current
        && (!plan.check_input || input_matches)
        && (!plan.check_port || port_matches);
    let branch = facts
        .rule
        .and_then(|r| r.choice(now, 0, seen, audio_current))
        .unwrap_or(Branch::None);
    Comparison {
        guard,
        input_current,
        input_matches,
        port_matches,
        audio_current,
        branch,
    }
}

#[derive(Default)]
pub(super) struct Sound {
    window: Option<u64>,
    chosen: Branch,
}
impl Sound {
    pub(super) fn evaluate(
        &mut self,
        now: u64,
        selected: u64,
        timeout: u64,
        seen: &Readings<'_>,
        facts: &AudioFacts<'_>,
    ) -> (Audio, Branch) {
        if let Some(setting) = facts.selected {
            return (Audio::Set(setting), Branch::None);
        }
        let mut action = Branch::None;
        if let Some(rule) = facts.rule.filter(|_| self.chosen == Branch::None) {
            let deadline = *self
                .window
                .get_or_insert_with(|| now.saturating_add(timeout));
            let choice = rule.choice(now, selected, seen, now <= deadline && facts.source_current);
            if choice.is_none() && now < deadline {
                return (Audio::Observe(deadline - now), Branch::None);
            }
            self.chosen = if let Some(branch) = choice {
                branch
            } else if rule.skip_unknown {
                Branch::Skip
            } else {
                Branch::Fail
            };
            action = self.chosen;
            if action == Branch::Fail {
                return (Audio::Failed, action);
            }
        }
        (facts.next(self.chosen), action)
    }
}

impl AudioFacts<'_> {
    fn next(&self, chosen: Branch) -> Audio {
        // Apply mode and loudness before compression. Either may change
        // what the receiver can report. Only the selected branch participates.
        let mut first: Option<&Choice> = None;
        for option in self.choices {
            if option.branch != Branch::None && option.branch != chosen {
                continue;
            }
            if !self.source_current {
                return Audio::Missing;
            }
            if option.matched == Some(false)
                && first.is_none_or(|other| option.priority < other.priority)
            {
                first = Some(option);
            }
        }
        first.map_or(Audio::Ready, |choice| Audio::Set(choice.setting))
    }
}

#[cfg(test)]
mod comparison_tests {
    use super::super::{Limits, Observed};
    use super::*;
    #[test]
    fn audio_priority_is_independent_of_array_order_and_other_branches() {
        use AudioSetting::*;
        let choice = |priority, setting, branch| Choice {
            priority,
            setting,
            branch,
            matched: Some(false),
        };
        let mut input = [
            choice(3, DynamicEq, Branch::None),
            choice(0, Mode, Branch::None),
            choice(2, Compression, Branch::Then),
            choice(2, DynamicVolume, Branch::Else),
            choice(1, Loudness, Branch::None),
        ];
        for _ in 0..input.len() {
            input.rotate_left(1);
            for (mode, loudness, expect) in [
                (Some(false), Some(false), [Mode; 3]),
                (Some(true), Some(false), [Loudness; 3]),
                (None, Some(true), [Compression, DynamicVolume, DynamicEq]),
            ] {
                for target in &mut input {
                    match target.priority {
                        0 => target.matched = mode,
                        1 => target.matched = loudness,
                        _ => {}
                    }
                }
                let mut facts = AudioFacts {
                    choices: &input,
                    ..Default::default()
                };
                assert_eq!(facts.next(Branch::Then), Audio::Missing);
                facts.source_current = true;
                for (branch, id) in [Branch::Then, Branch::Else, Branch::Skip]
                    .into_iter()
                    .zip(expect)
                {
                    assert_eq!(facts.next(branch), Audio::Set(id));
                }
            }
        }
    }

    #[test]
    fn comparison_does_not_infer_an_audio_match_from_a_previous_input() {
        let plan = Plan {
            receiver: Power::On,
            tv: Power::Off,
            check_input: true,
            check_port: false,
            linked: true,
            lead: 2000,
            limits: Limits::new(500, 2).unwrap(),
            settings: 1,
        };
        let stamp = Sample {
            started: Some(45),
            stable: 40,
        };
        let on = Observed {
            value: Power::On,
            time: stamp,
        };
        let mut seen = Readings {
            receiver: on,
            tv: on,
            input: "GAME",
            input_time: stamp,
            tv_port: "",
            tv_time: stamp,
            target_input: "GAME",
            target_port: "HDMI2",
        };
        let mut facts = AudioFacts {
            source_current: true,
            rule: Some(Rule {
                expected: "DD+ Surround",
                observed: " dd+   SURROUND ",
                stamp,
                skip_unknown: false,
            }),
            ..Default::default()
        };
        let initial = compare(plan, &seen, &facts, 60);
        assert!(initial.guard && initial.input_matches && initial.audio_current);
        assert_eq!(initial.branch, Branch::Then);
        facts.rule.as_mut().unwrap().observed = "DD Surround";
        assert_eq!(compare(plan, &seen, &facts, 60).branch, Branch::Else);
        facts.rule.as_mut().unwrap().stamp.started = Some(39);
        assert_eq!(compare(plan, &seen, &facts, 60).branch, Branch::None);
        facts.rule.as_mut().unwrap().stamp = stamp;
        assert!(
            !compare(
                Plan {
                    check_port: true,
                    ..plan
                },
                &seen,
                &facts,
                60
            )
            .audio_current
        );
        seen.input = "CD";
        assert!(!compare(plan, &seen, &facts, 60).audio_current);
        seen.input = "GAME";
        let expired = compare(plan, &seen, &facts, 45 + MAX_AGE);
        assert!(!expired.input_current && !expired.audio_current);
        assert_eq!(expired.branch, Branch::None);
    }
}
