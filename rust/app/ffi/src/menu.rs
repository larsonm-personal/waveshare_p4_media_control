use super::{abi::*, session::State, transfer::Transfer};
use core::mem::size_of;
use puck_policy::{
    menu::{Model, Request, Restore, Save, Tab},
    pages::Key,
};

fn tab(id: u32) -> Result<Tab, u32> {
    Ok(match id {
        PK_TAB_HOME => Tab::Home,
        PK_TAB_FAVORITES => Tab::Favorites,
        PK_TAB_SCENES => Tab::Scenes,
        PK_TAB_SETTINGS => Tab::Settings,
        PK_TAB_NETWORK => Tab::Network,
        PK_TAB_BROWSER => Tab::Browser,
        PK_TAB_STEP => Tab::Step,
        PK_TAB_PLAYBACK => Tab::Playback,
        PK_TAB_REMOTE => Tab::Remote,
        PK_TAB_KEYPAD => Tab::Keypad,
        PK_TAB_SWITCHES => Tab::Switches,
        PK_TAB_CHOICES => Tab::Choices,
        PK_TAB_SHORTCUTS => Tab::Shortcuts,
        PK_TAB_PAIRING => Tab::Pairing,
        _ => return Err(PK_STATUS_INVALID),
    })
}

pub(super) fn step(s: &mut State, t: &Transfer<'_>) -> Result<PkReply, u32> {
    t.bare()?;
    // SAFETY: borrowed integers from the validated settings layout.
    let r = unsafe { t.input::<PkMenu>() }?;
    let screen = unsafe { t.slice::<i32>(r.screen, 3600) }?;
    let sleep = unsafe { t.slice::<i32>(r.sleep, 1440) }?;
    let dst = t.output::<PkEdited>(size_of::<PkEdited>())?;
    let a = r.state;
    if a.flags & !63 != 0
        || a.rows > u16::MAX.into()
        || !(0..=i32::from(u16::MAX) * 60).contains(&a.position)
        || (r.kind != PK_MENU_SCROLL && r.delta != 0)
        || (r.kind != PK_MENU_PRESS && r.key != 0)
        || (r.kind != PK_MENU_OPEN && r.destination != 0)
        || r.key > Key::Favorites as u32
        || screen.iter().any(|v| !(1..=3600).contains(v))
        || sleep.iter().any(|v| !(1..=1440).contains(v))
    {
        return Err(PK_STATUS_INVALID);
    }
    let request = match r.kind {
        PK_MENU_RESET => Request::Reset,
        PK_MENU_PRESS => Request::Press(Key::read(r.key as i32)),
        PK_MENU_OPEN => Request::Open(tab(r.destination)?),
        PK_MENU_SCROLL => Request::Scroll(r.delta),
        _ => return Err(PK_STATUS_INVALID),
    };
    let has = |flag| a.flags & flag != 0;
    let mut model = Model {
        view: tab(a.view)?,
        dark: a.dark,
        sleep: a.sleep,
        rows: a.rows,
        position: a.position,
        restore: match a.restore {
            PK_RESET_HIDDEN => Restore::Hidden,
            PK_RESET_READY => Restore::Ready,
            PK_RESET_CONFIRM => Restore::Confirm,
            PK_RESET_FAILED => Restore::Failed,
            _ => return Err(PK_STATUS_INVALID),
        },
        save: match a.save {
            PK_SAVE_HIDDEN => Save::Hidden,
            PK_SAVE_READY => Save::Ready,
            PK_SAVE_SAVED => Save::Saved,
            PK_SAVE_FAILED => Save::Failed,
            _ => return Err(PK_STATUS_INVALID),
        },
        navigation: has(PK_PREF_NAVIGATION),
        network: has(PK_PREF_NETWORK),
        elapsed: has(PK_PREF_ELAPSED),
        volume: has(PK_PREF_VOLUME),
        audio: has(PK_PREF_AUDIO),
        video: has(PK_PREF_VIDEO),
    };
    let (consumed, reset) = s.menu.edit(&mut model, request, screen, sleep);
    let state = PkSelection {
        view: match model.view {
            Tab::Home => PK_TAB_HOME,
            Tab::Favorites => PK_TAB_FAVORITES,
            Tab::Scenes => PK_TAB_SCENES,
            Tab::Settings => PK_TAB_SETTINGS,
            Tab::Network => PK_TAB_NETWORK,
            Tab::Browser => PK_TAB_BROWSER,
            Tab::Step => PK_TAB_STEP,
            Tab::Playback => PK_TAB_PLAYBACK,
            Tab::Remote => PK_TAB_REMOTE,
            Tab::Keypad => PK_TAB_KEYPAD,
            Tab::Switches => PK_TAB_SWITCHES,
            Tab::Choices => PK_TAB_CHOICES,
            Tab::Shortcuts => PK_TAB_SHORTCUTS,
            Tab::Pairing => PK_TAB_PAIRING,
        },
        restore: match model.restore {
            Restore::Hidden => PK_RESET_HIDDEN,
            Restore::Ready => PK_RESET_READY,
            Restore::Confirm => PK_RESET_CONFIRM,
            Restore::Failed => PK_RESET_FAILED,
        },
        save: match model.save {
            Save::Hidden => PK_SAVE_HIDDEN,
            Save::Ready => PK_SAVE_READY,
            Save::Saved => PK_SAVE_SAVED,
            Save::Failed => PK_SAVE_FAILED,
        },
        dark: model.dark,
        sleep: model.sleep,
        position: model.position,
        rows: model.rows,
        flags: (PK_PREF_NAVIGATION * u32::from(model.navigation))
            | (PK_PREF_NETWORK * u32::from(model.network))
            | (PK_PREF_ELAPSED * u32::from(model.elapsed))
            | (PK_PREF_VOLUME * u32::from(model.volume))
            | (PK_PREF_AUDIO * u32::from(model.audio))
            | (PK_PREF_VIDEO * u32::from(model.video)),
    };
    // SAFETY: one complete result after checking all spans and tags.
    unsafe {
        dst.write(PkEdited {
            state,
            consumed: consumed.into(),
            reset: reset.into(),
        })
    };
    Ok(PkReply::default())
}
