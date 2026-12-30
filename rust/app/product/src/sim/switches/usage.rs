//! Build the switch usage rows when entering one role's menu.
use crate::config::{Config, roles::Phases};
use puck_policy::model::Row;
fn duration(ms: u32) -> String {
    if ms.is_multiple_of(1000) {
        format!("{} s", ms / 1000)
    } else {
        format!("{ms} ms")
    }
}
#[derive(Default)]
pub(super) struct Usage {
    pub(super) title: String,
    pub(super) note: String,
    pub(super) details: Vec<Row>,
}

fn describe_scene(
    cfg: &Config,
    slot: usize,
    title: &str,
    phases: &Phases,
    suggestion: bool,
) -> Option<Usage> {
    let mut item = Usage {
        title: title.into(),
        ..Default::default()
    };
    for (when, tasks) in [
        ("before setup", &phases.before),
        ("after routing", &phases.after_route),
    ] {
        for task in tasks.iter().filter(|v| v.slot == slot) {
            let action = format!("{} {when}", if task.on { "On" } else { "Off" });
            if !item.note.is_empty() {
                item.note += "  /  ";
            }
            item.note += &action;
            item.details.push(Row::new(
                &cfg.plan.groups[task.group].label,
                format!(
                    "{action}  /  {}",
                    if task.required {
                        "Required"
                    } else {
                        "Optional"
                    }
                ),
                false,
            ));
            if task.receiver_on_ms != 0 {
                item.details.push(Row::new(
                    "Receiver on",
                    format!(
                        "At least {} before switch on",
                        duration(task.receiver_on_ms)
                    ),
                    false,
                ));
            }
        }
    }
    if item.details.is_empty() {
        return None;
    }
    let role = &cfg.switches()[slot];
    item.details.insert(
        0,
        Row::new(
            &role.label,
            if suggestion {
                "New scenes only"
            } else {
                &role.id
            },
            false,
        ),
    );
    Some(item)
}

pub(super) fn describe(uses: &mut Vec<Usage>, cfg: &Config, slot: usize, status: &str) {
    uses.clear();
    uses.push(Usage {
        title: "Home Assistant".into(),
        note: format!("Switch state  /  {status}"),
        ..Default::default()
    });
    for _ in cfg
        .plan
        .before_power_change
        .iter()
        .filter(|t| t.slot == slot)
    {
        uses.push(Usage {
            title: "Receiver power guard".into(),
            note: format!(
                "Off first  /  {} before standby",
                duration(cfg.plan.off_lead_ms)
            ),
            ..Default::default()
        });
    }
    let start = uses.len();
    for target in &cfg.targets {
        let name = if target.id == "off" {
            "All off"
        } else {
            &target.label
        };
        if let Some(row) = describe_scene(cfg, slot, name, &target.switches, false) {
            uses.push(row);
        }
    }
    if uses.len() == start {
        uses.push(Usage {
            title: "No scene actions".into(),
            note: "No explicit switch targets".into(),
            ..Default::default()
        });
    }
    if let Some(row) = describe_scene(
        cfg,
        slot,
        "Scene template",
        &cfg.plan.new_scene_defaults,
        true,
    ) {
        uses.push(row);
    }
}
