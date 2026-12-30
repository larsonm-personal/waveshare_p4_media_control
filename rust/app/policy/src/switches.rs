//! Resolved public switch roles, groups and the scenes that use them.
//! Both installed scenes and the scene editor expand the same groups.
//! No equipment credentials or transport details belong here.
use std::collections::BTreeMap;

#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Switch {
    pub id: String,
    pub label: String,
    pub guarded: bool,
}
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Roles {
    pub switches: Vec<Switch>,
    pub lighting: BTreeMap<String, String>,
}
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Target {
    pub slot: usize,
    pub on: bool,
    pub required: bool,
    pub receiver_on_ms: u32,
    pub group: usize,
}
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Phases {
    pub before: Vec<Target>,
    pub after_route: Vec<Target>,
}
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Group {
    pub id: String,
    pub label: String,
    pub targets: Vec<Target>,
}
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct GroupRefs {
    pub before: Vec<usize>,
    pub after_route: Vec<usize>,
}
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Scene {
    pub id: String,
    pub label: String,
    pub phases: Phases,
}
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Plan {
    pub roles: Roles,
    pub groups: Vec<Group>,
    pub before_power_change: Vec<Target>,
    pub off_lead_ms: u32,
    pub new_scene_defaults: Phases,
    pub new_scene_groups: GroupRefs,
}

/// The document reader returns a reusable plan and an ordered list of
/// expanded scenes. The owner moves each expansion into its scene once.
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    #[cfg_attr(feature = "serde", serde(flatten))]
    pub plan: Plan,
    pub scenes: Vec<Scene>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Before,
    AfterRoute,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhaseError {
    Conflict(usize),
    Delayed(usize),
    Guarded(usize),
    Unknown(usize),
}
impl Plan {
    /// Preserve the first mention of each outlet. Repeated assignments
    /// can strengthen a requirement or delay, never override its state.
    pub fn expand(
        &self,
        refs: &[usize],
        phase: Phase,
    ) -> std::result::Result<Vec<Target>, PhaseError> {
        let mut result = Vec::<Target>::new();
        for &index in refs {
            let group = self.groups.get(index).ok_or(PhaseError::Unknown(index))?;
            for task in &group.targets {
                let slot = task.slot;
                if phase == Phase::Before && task.receiver_on_ms != 0 {
                    return Err(PhaseError::Delayed(slot));
                }
                if phase == Phase::Before
                    && task.on
                    && self.before_power_change.iter().any(|v| v.slot == slot)
                {
                    return Err(PhaseError::Guarded(slot));
                }
                if let Some(prior) = result.iter_mut().find(|t| t.slot == slot) {
                    if prior.on != task.on {
                        return Err(PhaseError::Conflict(slot));
                    }
                    prior.required |= task.required;
                    prior.receiver_on_ms = prior.receiver_on_ms.max(task.receiver_on_ms);
                } else {
                    result.push(*task);
                }
            }
        }
        Ok(result)
    }
}
