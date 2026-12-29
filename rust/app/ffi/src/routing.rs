//! The route table uses transient public identifiers. Zero is absent.
//! A route, an equipment identity and a worker receipt are separate facts.
use super::{abi::*, session::State, transfer::Transfer};
use core::mem::size_of;
use puck_policy::routing::{
    self as route, Button, Delivery, Entry, Event, Lane, Mode, Pins, Player, Press, Reading,
    Result as Decision, Scope,
};

fn player(id: u32) -> Player {
    match id {
        PK_PLAYER_OFF => Player::Off,
        PK_PLAYER_DISC => Player::Disc,
        PK_PLAYER_SHIELD => Player::Shield,
        PK_PLAYER_ROKU => Player::Roku,
        PK_PLAYER_PHONE => Player::Phone,
        _ => Player::Off,
    }
}

fn entry(r: &PkRouteEntry) -> Entry {
    Entry {
        input: r.input,
        port: r.port,
        player: player(r.player),
    }
}

pub(super) fn resolve(t: &Transfer<'_>) -> Result<PkReply, u32> {
    t.bare()?;
    // SAFETY: the caller pins a primitive header and fixed-size rows.
    let request = unsafe { t.input::<PkRoutes>() }?;
    let rows = unsafe { t.slice::<PkRouteEntry>(request.rows, 256) }?;
    if request.selected as usize > rows.len()
        || rows.iter().any(|x| x.player > PK_PLAYER_PHONE)
        || request.flags & !63 != 0
        || (request.disc | request.roku) & !route::ALL != 0
    {
        return Err(PK_STATUS_INVALID);
    }
    let out = t.output::<PkNavigation>(size_of::<PkNavigation>())?;
    let has = |flag| request.flags & flag != 0;
    let selected = request
        .selected
        .checked_sub(1)
        .map(|i| entry(&rows[i as usize]));
    let view = route::resolve(
        rows.iter().map(entry),
        Reading {
            input: request.input,
            port: request.port,
            selected,
            changing: has(PK_ROUTEFLAG_CHANGING),
            tv_off: has(PK_ROUTEFLAG_TV_OFF),
            app: has(PK_ROUTEFLAG_APP),
            expired: has(PK_ROUTEFLAG_EXPIRED),
            awake: has(PK_ROUTEFLAG_AWAKE),
            foreground: has(PK_ROUTEFLAG_FOREGROUND),
            disc: request.disc,
            roku: request.roku,
        },
    );
    let value = PkNavigation {
        active: match view.active {
            Player::Off => PK_PLAYER_OFF,
            Player::Disc => PK_PLAYER_DISC,
            Player::Shield => PK_PLAYER_SHIELD,
            Player::Roku => PK_PLAYER_ROKU,
            Player::Phone => PK_PLAYER_PHONE,
        },
        observed: view.unique.map_or(0, |n| n as u32 + 1),
        check_tv: view.check_tv.into(),
        mismatch: view.mismatch.into(),
        commands: view.commands,
        cast: view.cast.into(),
    };
    // SAFETY: a single checked, aligned, disjoint result.
    unsafe { out.write(value) };
    Ok(PkReply::default())
}

impl From<&PkEpoch> for Pins {
    fn from(p: &PkEpoch) -> Self {
        Self {
            config: p.config,
            owner: p.owner,
            receiver: p.receiver,
            tv: p.tv,
            shield: p.shield,
            assistant: p.assistant,
        }
    }
}

pub(super) fn lookup(t: &Transfer<'_>) -> Result<PkReply, u32> {
    t.bare()?;
    // SAFETY: scalar inputs only, pinned for the call.
    let r = unsafe { t.input::<PkLookup>() }?;
    let out = t.output::<u32>(size_of::<u32>())?;
    let value = match r.subject {
        PK_LOOKUP_HANDSET if r.flags & !127 == 0 && r.slot | r.mask | r.overrides == 0 => {
            let mode = match r.mode {
                PK_LINK_IP_ONLY => Mode::IpOnly,
                PK_LINK_IP_FIRST => Mode::IpFirst,
                PK_LINK_IR_ONLY => Mode::IrOnly,
                _ => return Err(PK_STATUS_INVALID),
            };
            let has = |flag| r.flags & flag != 0;
            let button = Button {
                busy: has(PK_OFFER_BUSY),
                disabled: has(PK_OFFER_DISABLED),
                explicit_ir: has(PK_OFFER_EXPLICIT_IR),
                api: has(PK_OFFER_API),
                permits_ir: has(PK_OFFER_PERMITS_IR),
                assigned: has(PK_OFFER_ASSIGNED),
                waiting_for_app: has(PK_OFFER_WAITING_FOR_APP),
            };
            match route::handset(mode, button) {
                Delivery::Api => PK_VIA_API,
                Delivery::Infrared => PK_VIA_INFRARED,
                Delivery::Disabled => PK_VIA_DISABLED,
                Delivery::NoApi => PK_VIA_NO_API,
                Delivery::RequiresApi => PK_VIA_REQUIRES_API,
                Delivery::Missing => PK_VIA_MISSING,
                Delivery::NoApp => PK_VIA_NO_APP,
                Delivery::Busy => PK_VIA_BUSY,
            }
        }
        PK_LOOKUP_BINDING
            if r.mode == 0 && r.flags <= 1 && r.slot < 4 && (r.mask | r.overrides) < 16 =>
        {
            match route::binding(r.slot, r.mask, r.flags != 0, r.overrides) {
                Scope::Hidden => PK_TARGET_HIDDEN,
                Scope::Home => PK_TARGET_HOME,
                Scope::Favorite => PK_TARGET_FAVORITE,
                Scope::Scene => PK_TARGET_SCENE,
            }
        }
        PK_LOOKUP_PLAYER
            if r.mode | r.overrides == 0
                && r.flags <= 1
                && (r.slot | r.mask) & !route::ALL == 0 =>
        {
            route::player_key(r.slot, r.mask, r.flags != 0).into()
        }
        _ => return Err(PK_STATUS_INVALID),
    };
    // SAFETY: all validation has completed before writing the index.
    unsafe { out.write(value) };
    Ok(PkReply::default())
}

pub(super) fn press(state: &mut State, t: &Transfer<'_>) -> Result<PkReply, u32> {
    t.bare()?;
    // SAFETY: fixed-width initialized fields, no nested pointers.
    let i = unsafe { t.input::<PkPress>() }?;
    let now = t.batch.now_ms;
    if now < state.now || i.pins.config == 0 || (i.operation == 0) != (i.event == PK_PRESS_REQUEST)
    {
        return Err(PK_STATUS_INVALID);
    }
    let event = match i.event {
        PK_PRESS_REQUEST => Event::Request,
        PK_PRESS_DISPATCH => Event::Dispatch,
        PK_PRESS_SENT => Event::Sent,
        PK_PRESS_BLOCKED => Event::Blocked,
        PK_PRESS_UNCERTAIN => Event::Uncertain,
        PK_PRESS_CANCEL => Event::Cancel,
        _ => return Err(PK_STATUS_INVALID),
    };
    let lane = match i.lane {
        PK_LANE_PLAYER => Lane::Player,
        PK_LANE_HANDSET => Lane::Handset,
        PK_LANE_REMOTE => Lane::Remote,
        _ => return Err(PK_STATUS_INVALID),
    };
    let out = t.output::<PkPermit>(size_of::<PkPermit>())?;
    let pins = Pins::from(&i.pins);
    let permit = state.presses.apply(Press {
        now,
        operation: i.operation,
        pins,
        event,
        lane,
    });
    state.now = now;
    let value = PkPermit {
        operation: permit.operation,
        deadline: permit.deadline,
        lane: i.lane,
        result: match permit.result {
            Decision::Ignored => PK_PERMIT_IGNORED,
            Decision::Reserved => PK_PERMIT_RESERVED,
            Decision::Allowed => PK_PERMIT_ALLOWED,
            Decision::Sent => PK_PERMIT_SENT,
            Decision::Uncertain => PK_PERMIT_UNCERTAIN,
            Decision::Blocked => PK_PERMIT_BLOCKED,
            Decision::Busy => PK_PERMIT_BUSY,
        },
    };
    // SAFETY: aligned, exact length checked before reservation.
    unsafe { out.write(value) };
    Ok(PkReply::default())
}
