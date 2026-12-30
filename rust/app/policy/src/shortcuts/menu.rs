//! Display labels and touch actions share the same row order.
use super::Stage;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pick {
    Action,
    Add,
    Assign,
    Cancel,
    Confirm,
    Device,
    Edit,
    Group,
    Ignore,
    Key,
    Listen,
    Manual,
    Modifier,
    Remove,
    Replace,
    Trigger,
}
/// Labels and actions are defined together so adding a row cannot move a
/// confirmation under a different item. Only a single block may repeat.
#[derive(Clone, Copy)]
pub enum Part {
    Fixed(&'static str, &'static str),
    Saved,
    Guide,
    Current,
    Modifiers,
    Groups,
    Keys,
    Devices,
    Actions,
    Existing,
    Proposed,
    Replace,
}
#[derive(Clone, Copy)]
pub struct Item(Pick, pub Part);
impl Item {
    fn multiple(&self) -> bool {
        matches!(
            self.1,
            Part::Saved
                | Part::Guide
                | Part::Modifiers
                | Part::Groups
                | Part::Keys
                | Part::Devices
                | Part::Actions
        )
    }
}
pub fn layout(stage: Stage, listen: bool) -> (&'static str, &'static str, &'static [Item]) {
    use Part::*;
    const SAVED: Item = Item(Pick::Edit, Saved);
    const CURRENT: Item = Item(Pick::Ignore, Current);
    const MANUAL: Item = Item(Pick::Manual, Fixed("Choose manually", "No keyboard needed"));
    const CANCEL: Item = Item(Pick::Cancel, Fixed("Cancel", ""));
    match stage {
        Stage::Closed => ("", "", &[]),
        Stage::List if !listen => (
            "Shortcuts",
            "Back",
            &[
                Item(Pick::Add, Fixed("Add shortcut", "Choose keys manually")),
                SAVED,
            ],
        ),
        Stage::List => (
            "Shortcuts",
            "Back",
            &[
                Item(Pick::Add, Fixed("Add shortcut", "Listen or choose keys")),
                SAVED,
            ],
        ),
        Stage::Edit => (
            "Edit shortcut",
            "Back",
            &[
                CURRENT,
                Item(Pick::Action, Fixed("Change action", "")),
                Item(Pick::Trigger, Fixed("Change keys", "")),
                Item(Pick::Remove, Fixed("Remove shortcut", "")),
            ],
        ),
        Stage::Trigger if !listen => ("Choose keys", "Back", &[MANUAL]),
        Stage::Trigger => (
            "Choose keys",
            "Back",
            &[
                Item(Pick::Listen, Fixed("Listen", "Press a combination")),
                MANUAL,
            ],
        ),
        Stage::Listen => (
            "Listening",
            "Cancel",
            &[
                Item(
                    Pick::Ignore,
                    Fixed("Press Ctrl or Alt", "Then press one key"),
                ),
                Item(
                    Pick::Ignore,
                    Fixed("Shift is optional", "No device commands"),
                ),
                Item(
                    Pick::Ignore,
                    Fixed("Waiting for keys", "Stops after 10 seconds"),
                ),
            ],
        ),
        Stage::Modifier => ("Modifier", "Back", &[Item(Pick::Modifier, Modifiers)]),
        Stage::Group => ("Key group", "Back", &[Item(Pick::Group, Groups)]),
        Stage::Key => ("Main key", "Back", &[Item(Pick::Key, Keys)]),
        Stage::Device => ("Pick device", "Back", &[Item(Pick::Device, Devices)]),
        Stage::Action => ("", "Back", &[Item(Pick::Assign, Actions)]),
        Stage::Conflict => (
            "Already used",
            "Back",
            &[
                Item(Pick::Ignore, Existing),
                Item(Pick::Ignore, Proposed),
                Item(Pick::Cancel, Fixed("Keep existing", "")),
                Item(Pick::Replace, Replace),
            ],
        ),
        Stage::Review => (
            "Review",
            "Back",
            &[
                CURRENT,
                CANCEL,
                Item(Pick::Confirm, Fixed("Save shortcut", "")),
            ],
        ),
        Stage::Remove => (
            "Remove?",
            "Back",
            &[
                CURRENT,
                CANCEL,
                Item(Pick::Confirm, Fixed("Confirm removal", "")),
            ],
        ),
        Stage::Guide => ("Hold Ctrl", "Back", &[Item(Pick::Ignore, Guide)]),
    }
}
pub(super) fn picked(stage: Stage, listen: bool, row: usize, items: usize) -> (Pick, usize) {
    let (_, _, list) = layout(stage, listen);
    puck_dial::menu::entry(list, list.iter().position(Item::multiple), row, items)
        .map(|(item, i)| (item.0, i))
        .unwrap_or((Pick::Ignore, 0))
}
