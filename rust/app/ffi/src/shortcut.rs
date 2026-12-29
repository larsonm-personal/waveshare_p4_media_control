use super::{abi::*, session::State, transfer::Transfer};
use core::mem::size_of;
use puck_policy::{
    documents::Trigger,
    shortcuts::{CAPACITY, Change, Context, Input, Stage, Write},
};

fn stage(current: Stage) -> u32 {
    match current {
        Stage::Closed => PK_EDITING_CLOSED,
        Stage::List => PK_EDITING_LIST,
        Stage::Edit => PK_EDITING_EDIT,
        Stage::Trigger => PK_EDITING_TRIGGER,
        Stage::Listen => PK_EDITING_LISTEN,
        Stage::Modifier => PK_EDITING_MODIFIER,
        Stage::Group => PK_EDITING_GROUP,
        Stage::Key => PK_EDITING_KEY,
        Stage::Device => PK_EDITING_DEVICE,
        Stage::Action => PK_EDITING_ACTION,
        Stage::Conflict => PK_EDITING_CONFLICT,
        Stage::Review => PK_EDITING_REVIEW,
        Stage::Remove => PK_EDITING_REMOVE,
        Stage::Guide => PK_EDITING_GUIDE,
    }
}

pub(super) fn step(s: &mut State, t: &Transfer<'_>) -> Result<PkReply, u32> {
    t.bare()?;
    // SAFETY: only borrowed integers. No C++ object or callback is retained.
    let r = unsafe { t.input::<PkShortcutInput>() }?;
    let saved = unsafe { t.slice::<u16>(r.codes, CAPACITY) }?;
    let dst = t.output::<PkShortcutPage>(size_of::<PkShortcutPage>())?;
    if r.flags & !15 != 0
        || r.rows > 65535
        || saved.iter().any(|&k| Trigger::from_chord(k).is_none())
    {
        return Err(PK_STATUS_INVALID);
    }
    if r.kind == PK_SHORTCUT_FIND {
        if r.rows != 0 || r.value > 1023 || r.flags & !PK_EDITOR_FLAG_AWAKE != 0 {
            return Err(PK_STATUS_INVALID);
        }
        let choice = puck_policy::routing::shortcut(r.value as u16, saved, r.flags != 0);
        // SAFETY: write only the lookup result. Never change the current editor.
        unsafe {
            dst.write(PkShortcutPage {
                source: choice.map_or(u32::MAX, |i| i as u32),
                put: u32::MAX,
                erase: u32::MAX,
                ..Default::default()
            })
        };
        return Ok(PkReply::default());
    }
    let event = match (r.kind, r.value) {
        (PK_SHORTCUT_OPEN, 0) => Input::Open,
        (PK_SHORTCUT_CLOSE, 0) => Input::Close,
        (PK_SHORTCUT_BACK, 0) => Input::Back,
        (PK_SHORTCUT_SELECT, n) if n < r.rows => Input::Select(n as usize),
        (PK_SHORTCUT_CAPTURE, n) => Input::Capture(
            u16::try_from(n)
                .ok()
                .and_then(Trigger::from_chord)
                .ok_or(PK_STATUS_INVALID)?,
        ),
        (PK_SHORTCUT_CONTROL, 0..=1) => Input::Control(r.value != 0),
        (PK_SHORTCUT_GUIDE, 0..=1) => Input::Guide(r.value != 0),
        (PK_SHORTCUT_TICK, 0) => Input::Tick,
        (PK_SHORTCUT_SAVED, 0..=1) => Input::Saved(r.value != 0),
        _ => return Err(PK_STATUS_INVALID),
    };
    let flag = |mask| r.flags & mask != 0;
    let ctx = Context {
        awake: flag(PK_EDITOR_FLAG_AWAKE),
        may_guide: flag(PK_EDITOR_FLAG_GUIDE),
        choices: flag(PK_EDITOR_FLAG_CHOICES),
        listen: flag(PK_EDITOR_FLAG_LISTEN),
        rows: r.rows as usize,
    };
    let editor = &mut s.shortcut;
    let (change, consumed) = editor.advance(event, ctx, t.batch.now_ms, saved);
    let mut write = Write::default();
    let result = match change {
        Change::None => PK_EDITOR_RESULT_SAME,
        Change::Paint => PK_EDITOR_RESULT_PAINT,
        Change::Expired => PK_EDITOR_RESULT_EXPIRED,
        Change::Failed => PK_EDITOR_RESULT_FAILED,
        Change::Save(edit) => {
            write = edit;
            PK_EDITOR_RESULT_SAVE
        }
    };
    let index = |n: Option<usize>| n.map_or(u32::MAX, |i| i as u32);
    // SAFETY: all inputs and one complete output validated before changing state.
    unsafe {
        dst.write(PkShortcutPage {
            deadline: editor.deadline(),
            stage: stage(editor.stage()),
            change: result,
            group: editor.group() as u32,
            selected: index(editor.selected()),
            source: index(editor.edit()),
            duplicate: index(editor.duplicate()),
            chord: editor.trigger().map_or(0, |t| t.chord().into()),
            consumed: consumed.into(),
            put: index(write.put),
            erase: index(write.erase),
        })
    };
    Ok(PkReply::default())
}
