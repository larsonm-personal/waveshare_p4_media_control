//! Touch and keyboard editing share one draft. Only indices into the owner's
//! immutable catalogue cross this interface. No path can execute an action.
use crate::documents::{KEY_GROUPS, Trigger};

pub const CAPACITY: usize = 4 * 98;
pub const LISTEN_MS: u64 = 10_000;
const GUIDE_MS: u64 = 400;

impl Trigger {
    pub fn chord(self) -> u16 {
        u16::from(self.usage) | (u16::from(self.ctrl) << 8) | (u16::from(self.shift) << 9)
    }

    pub fn from_chord(value: u16) -> Option<Self> {
        let usage = value as u8;
        (value < 1024 && (4..=101).contains(&usage)).then_some(Self {
            usage,
            ctrl: value & 256 != 0,
            shift: value & 512 != 0,
        })
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    #[default]
    Closed,
    List,
    Edit,
    Trigger,
    Listen,
    Modifier,
    Group,
    Key,
    Device,
    Action,
    Conflict,
    Review,
    Remove,
    Guide,
}

#[derive(Clone, Copy)]
pub enum Input {
    Open,
    Close,
    Back,
    Select(usize),
    Capture(Trigger),
    Control(bool),
    Guide(bool),
    Tick,
    Saved(bool),
}

#[derive(Default, Clone, Copy)]
pub struct Context {
    pub awake: bool,
    pub may_guide: bool,
    pub choices: bool,
    pub listen: bool,
    pub rows: usize,
}

// Replace before erasing. Writing at the current length appends a binding.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Write {
    pub put: Option<usize>,
    pub erase: Option<usize>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Change {
    #[default]
    None,
    Paint,
    Expired,
    Save(Write),
    Failed,
}

#[derive(Default)]
pub struct Editor {
    stage: Stage,
    edit: Option<usize>,
    duplicate: Option<usize>,
    trigger: Option<Trigger>,
    group: usize,
    selected: Option<usize>,
    due: u64,
    pending: bool,
}

impl Editor {
    pub fn stage(&self) -> Stage {
        self.stage
    }
    pub fn group(&self) -> usize {
        self.group
    }
    pub fn selected(&self) -> Option<usize> {
        self.selected
    }
    pub fn trigger(&self) -> Option<Trigger> {
        self.trigger
    }
    pub fn edit(&self) -> Option<usize> {
        self.edit
    }
    pub fn duplicate(&self) -> Option<usize> {
        self.duplicate
    }
    pub fn deadline(&self) -> u64 {
        self.due
    }

    fn show(&mut self, stage: Stage) -> Change {
        if matches!(stage, Stage::Closed | Stage::List | Stage::Guide) {
            *self = Self::default();
        }
        self.stage = stage;
        self.due = 0;
        Change::Paint
    }

    fn review(&mut self, saved: &[u16]) -> Change {
        let Some(trigger) = self.trigger else {
            return Change::None;
        };
        self.duplicate = saved
            .iter()
            .position(|&id| id == trigger.chord())
            .filter(|&i| self.edit != Some(i));
        self.show(if self.duplicate.is_some() {
            Stage::Conflict
        } else {
            Stage::Review
        })
    }

    fn keys(&mut self, trigger: Trigger, saved: &[u16]) -> Change {
        self.trigger = Some(trigger);
        if self.edit.is_some() {
            self.review(saved)
        } else {
            self.show(Stage::Device)
        }
    }

    fn choose(&mut self, row: usize, ctx: Context, now: u64, saved: &[u16]) -> Change {
        use Stage::*;
        if row >= ctx.rows {
            return Change::None;
        }
        match (self.stage, row) {
            (List, 0) => self.show(Trigger),
            (List, i) if i <= saved.len() => {
                let Some(key) = crate::documents::Trigger::from_chord(saved[i - 1]) else {
                    return Change::None;
                };
                self.edit = Some(i - 1);
                self.trigger = Some(key);
                self.show(Edit)
            }
            (Edit, 1) => self.show(Device),
            (Edit, 2) => self.show(Trigger),
            (Edit, 3) => self.show(Remove),
            (Trigger, 0) if ctx.listen => {
                let result = self.show(Listen);
                self.due = now.saturating_add(LISTEN_MS);
                result
            }
            (Trigger, i) if i == usize::from(ctx.listen) => self.show(Modifier),
            (Modifier, 0..=3) => {
                self.trigger = Some(crate::documents::Trigger {
                    usage: 0,
                    ctrl: row & 1 == 0,
                    shift: row >= 2,
                });
                self.show(Group)
            }
            (Group, i) if i < KEY_GROUPS.len() => {
                self.group = i;
                self.show(Key)
            }
            (Key, i) => {
                let (first, last) = KEY_GROUPS[self.group];
                let Some(mut trigger) = self.trigger else {
                    return Change::None;
                };
                if i > usize::from(last - first) {
                    return Change::None;
                }
                trigger.usage = first + i as u8;
                self.keys(trigger, saved)
            }
            (Device, i) => {
                self.group = i;
                self.show(Action)
            }
            (Action, i) => {
                self.selected = Some(i);
                self.review(saved)
            }
            (Conflict, 2) | (Review | Remove, 1) => self.show(List),
            (Conflict, 3) => self.show(Review),
            (Review | Remove, 2) => {
                self.pending = true;
                Change::Save(Write {
                    put: (self.stage == Review)
                        .then_some(self.duplicate.or(self.edit).unwrap_or(saved.len())),
                    erase: self
                        .edit
                        .filter(|_| self.stage == Remove || self.duplicate.is_some()),
                })
            }
            _ => Change::None,
        }
    }

    /// Never treat an action key used for capture as a device command. A
    /// held-Ctrl guide, however, dismisses itself and lets that key through.
    pub fn advance(
        &mut self,
        input: Input,
        ctx: Context,
        now: u64,
        saved: &[u16],
    ) -> (Change, bool) {
        use Stage::*;
        if matches!(input, Input::Close) {
            return (self.show(Closed), false);
        }
        if self.pending {
            return (
                match input {
                    Input::Saved(true) => self.show(List),
                    Input::Saved(false) => {
                        self.pending = false;
                        Change::Failed
                    }
                    _ => Change::None,
                },
                true,
            );
        }
        let consumed = !matches!(self.stage, Closed | Guide);
        let change = match input {
            Input::Open => self.show(List),
            Input::Back => self.show(match self.stage {
                Closed | List | Guide => Closed,
                Listen | Modifier => Trigger,
                Group => Modifier,
                Key => Group,
                Action => Device,
                _ => List,
            }),
            Input::Select(row) => self.choose(row, ctx, now, saved),
            Input::Capture(key) => match self.stage {
                Guide => self.show(Closed),
                Closed => {
                    self.due = 0;
                    Change::None
                }
                Listen if (4..=101).contains(&key.usage) => self.keys(key, saved),
                _ => Change::None,
            },
            Input::Control(true) if self.stage == Closed && !ctx.choices => {
                self.due = now.saturating_add(GUIDE_MS);
                Change::None
            }
            Input::Guide(false) | Input::Control(false) => match self.stage {
                Guide => self.show(Closed),
                Closed => {
                    self.due = 0;
                    Change::None
                }
                _ => Change::None,
            },
            Input::Tick if self.stage != Closed && !ctx.awake => self.show(Closed),
            Input::Tick if self.stage == Listen && now >= self.due => {
                self.show(Trigger);
                Change::Expired
            }
            Input::Guide(true) | Input::Tick
                if self.stage == Closed
                    && (matches!(input, Input::Guide(true))
                        || (self.due != 0 && now >= self.due)) =>
            {
                self.due = 0;
                if ctx.awake && ctx.may_guide {
                    self.show(Guide)
                } else {
                    Change::None
                }
            }
            _ => Change::None,
        };
        (change, consumed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn screen() -> Context {
        Context {
            awake: true,
            listen: true,
            may_guide: true,
            rows: 28,
            ..Default::default()
        }
    }
    fn press(editor: &mut Editor, input: Input) -> Change {
        editor.advance(input, screen(), 100, &[260, 261]).0
    }
    fn row(editor: &mut Editor, value: usize) -> Change {
        press(editor, Input::Select(value))
    }

    #[test]
    fn conflict_only_writes_after_two_confirmations() {
        for (source, target) in [(0, 1), (1, 0)] {
            let mut e = Editor::default();
            press(&mut e, Input::Open);
            for n in [source + 1, 2, 0] {
                row(&mut e, n);
            }
            let key = Trigger::from_chord(260 + target as u16).unwrap();
            let (change, consumed) = e.advance(Input::Capture(key), screen(), 300, &[260, 261]);
            assert!(consumed);
            assert_eq!(change, Change::Paint);
            assert_eq!(e.duplicate(), Some(target));
            assert_eq!(e.stage(), Stage::Conflict);
            assert_eq!(row(&mut e, 3), Change::Paint);
            let replace = Change::Save(Write {
                put: Some(target),
                erase: Some(source),
            });
            assert_eq!(row(&mut e, 2), replace);
            assert_eq!(row(&mut e, 2), Change::None);
            assert_eq!(press(&mut e, Input::Saved(false)), Change::Failed);
            assert_eq!(row(&mut e, 2), replace);
            press(&mut e, Input::Saved(true));
            assert_eq!(e.stage(), Stage::List);
            assert_eq!(e.edit(), None);
            assert_eq!(e.duplicate(), None);
        }
    }

    #[test]
    fn offline_choices_use_the_same_hid_groups_and_edit_slots() {
        let mut e = Editor::default();
        let c = Context {
            listen: false,
            ..screen()
        };
        press(&mut e, Input::Open);
        for i in [0, 0, 3, 1, 25, 2, 4] {
            assert_eq!(
                e.advance(Input::Select(i), c, 100, &[260, 261]).0,
                Change::Paint
            );
        }
        assert_eq!(
            e.trigger(),
            Some(Trigger {
                usage: 29,
                ctrl: false,
                shift: true
            })
        );
        assert_eq!((e.group(), e.selected()), (2, Some(4)));
        assert_eq!(
            row(&mut e, 2),
            Change::Save(Write {
                put: Some(2),
                erase: None
            })
        );
        press(&mut e, Input::Saved(true));
        for i in [1, 1, 0, 5] {
            row(&mut e, i);
        }
        assert_eq!(
            row(&mut e, 2),
            Change::Save(Write {
                put: Some(0),
                erase: None
            })
        );
        press(&mut e, Input::Saved(true));
        row(&mut e, 2);
        row(&mut e, 3);
        assert_eq!(
            row(&mut e, 2),
            Change::Save(Write {
                put: None,
                erase: Some(1)
            })
        );
    }

    #[test]
    fn listen_timeout_and_back_never_arm_a_command() {
        let mut e = Editor::default();
        press(&mut e, Input::Open);
        assert_eq!(row(&mut e, 3), Change::None);
        row(&mut e, 0);
        row(&mut e, 0);
        assert_eq!(e.deadline(), 10_100);
        let bad = Trigger {
            usage: 0,
            ctrl: true,
            shift: false,
        };
        assert_eq!(
            e.advance(Input::Capture(bad), screen(), 130, &[]),
            (Change::None, true)
        );
        assert_eq!(
            e.advance(Input::Tick, screen(), 10_099, &[]).0,
            Change::None
        );
        assert_eq!(
            e.advance(Input::Tick, screen(), 10_100, &[]).0,
            Change::Expired
        );
        assert_eq!(e.deadline(), 0);
        assert_eq!(e.stage(), Stage::Trigger);
        for i in [1, 0, 0] {
            row(&mut e, i);
        }
        assert_eq!(row(&mut e, 10), Change::None);
        for stage in [
            Stage::Group,
            Stage::Modifier,
            Stage::Trigger,
            Stage::List,
            Stage::Closed,
        ] {
            press(&mut e, Input::Back);
            assert_eq!(e.stage(), stage);
        }
    }

    #[test]
    fn held_control_yields_to_the_real_key_and_sleep() {
        let mut e = Editor::default();
        let key = Trigger::from_chord(260).unwrap();
        press(&mut e, Input::Control(true));
        assert_eq!(e.deadline(), 500);
        assert!(!e.advance(Input::Capture(key), screen(), 220, &[]).1);
        assert_eq!(e.deadline(), 0);
        press(&mut e, Input::Control(true));
        e.advance(Input::Tick, screen(), 499, &[]);
        assert_eq!(e.stage(), Stage::Closed);
        e.advance(Input::Tick, screen(), 500, &[]);
        assert_eq!(e.stage(), Stage::Guide);
        assert_eq!(
            e.advance(Input::Capture(key), screen(), 501, &[]),
            (Change::Paint, false)
        );
        assert_eq!(e.stage(), Stage::Closed);
        press(&mut e, Input::Guide(true));
        e.advance(Input::Tick, Context::default(), 503, &[]);
        assert_eq!(e.stage(), Stage::Closed);
        assert!(Trigger::from_chord(0x404).is_none());
        assert!(Trigger::from_chord(0x166).is_none());
    }
}
