#![cfg_attr(not(test), no_std)]
//! The only unsafe application boundary. No reference escapes a call.
//!
//! The caller provides initialized, writable, pinned storage for the whole session.
//! The first eight bytes are zero before init. A single owner serializes all calls.
//! Batch and reply must be valid for their respective full lengths and disjoint.
//! Rust checks tags, alignment, nulls, sizes and overlap. It cannot establish native
//! pointer provenance, lifetime, initialization or exclusive access.

#[allow(dead_code)] // Some shared tags and constants are consumed only in the native facade.
mod abi {
    include!(concat!(env!("OUT_DIR"), "/abi.rs"));
}
#[cfg(feature = "device")]
mod approval;
#[cfg(feature = "device")]
mod avr;
#[cfg(feature = "device")]
mod direct;
mod documents;
mod encoder;
mod frame;
#[cfg(feature = "device")]
mod geometry;
mod gestures;
#[cfg(feature = "device")]
mod handset;
mod menu;
#[cfg(feature = "device")]
mod monitor;
#[cfg(feature = "device")]
mod observations;
mod pages;
mod project;
#[cfg(feature = "device")]
mod routing;
mod scene;
mod session;
mod setup;
mod shortcut;
mod transfer;
mod trial;
#[cfg(feature = "device")]
mod viewer;

use abi::*;
use core::mem::{align_of, size_of};
use session::State;

#[cfg(not(test))]
#[panic_handler]
fn abort(_: &core::panic::PanicInfo<'_>) -> ! {
    unsafe extern "C" {
        fn abort() -> !;
    }
    // The final CRT / ESP-IDF owns the fatal path. Never unwind through native code.
    unsafe { abort() }
}

const _: () = assert!(size_of::<State>() <= PK_STATE_BYTES as usize);
const _: () = assert!(align_of::<State>() == PK_STATE_ALIGN as usize);

fn valid<T>(p: *const T) -> bool {
    !p.is_null() && p.is_aligned() && p.addr().checked_add(size_of::<T>()).is_some()
}

fn overlaps<A, B>(a: *const A, b: *const B) -> bool {
    a.addr() < b.addr() + size_of::<B>() && b.addr() < a.addr() + size_of::<A>()
}

unsafe fn query(fingerprint: u64, out: *mut PkLimits) -> u32 {
    if fingerprint != PK_FINGERPRINT {
        return PK_STATUS_MISMATCH;
    }
    if !valid(out) {
        return PK_STATUS_INVALID;
    }
    // SAFETY: non-null, aligned, writable by the caller contract.
    unsafe {
        out.write(PkLimits {
            bytes: size_of::<State>() as u32,
            alignment: align_of::<State>() as u32,
            effects: 1,
            cancellations: 1,
        });
    }
    PK_STATUS_OK
}

unsafe fn init(state: *mut u8, bytes: u32, mode: u32) -> u32 {
    let slot = state.cast::<State>();
    if !valid(slot)
        || (bytes as usize) < size_of::<State>()
        || !matches!(
            mode,
            PK_MODE_DEVICE | PK_MODE_DOCUMENTS | PK_MODE_DEMO | PK_MODE_TRIAL
        )
    {
        return PK_STATUS_INVALID;
    }
    // SAFETY: caller zeroes the prefix and reserves at least bytes bytes.
    if unsafe { slot.cast::<u64>().read() } != 0 {
        return PK_STATUS_INVALID;
    }
    unsafe { slot.write(State::new(mode)) };
    PK_STATUS_OK
}

unsafe fn step(state: *mut u8, batch: *const PkBatch, reply: *mut PkReply) -> u32 {
    let slot = state.cast::<State>();
    if !valid(slot)
        || !valid(batch)
        || !valid(reply)
        || overlaps(slot, batch)
        || overlaps(slot, reply)
        || overlaps(batch, reply)
    {
        return PK_STATUS_INVALID;
    }
    // SAFETY: exclusive initialized storage from init, the prefix is the first
    // repr(C) field. Do not form a typed state reference after a drop.
    if unsafe { slot.cast::<u64>().read() } != PK_FINGERPRINT {
        return PK_STATUS_CLOSED;
    }
    let batch = unsafe { &*batch };
    let transfer = match unsafe { transfer::Transfer::new(batch, slot, reply) } {
        Ok(value) => value,
        Err(status) => return status,
    };
    // A draft can plan synthetic scenes and project its own pages.
    // No press, network, approval or effect receipt can enter the job.
    let mode = unsafe { (*slot).mode };
    if (mode == PK_MODE_DOCUMENTS
        && !matches!(
            batch.kind,
            PK_EVENT_DOCUMENT | PK_EVENT_MENU | PK_EVENT_PLAN | PK_EVENT_SNAPSHOT
        ))
        || (mode == PK_MODE_DEVICE
            && matches!(
                batch.kind,
                PK_EVENT_DOCUMENT | PK_EVENT_ENCODER | PK_EVENT_TRIAL
            ))
        || (mode == PK_MODE_TRIAL && batch.kind != PK_EVENT_TRIAL)
        || (mode == PK_MODE_DEMO
            && !matches!(
                batch.kind,
                PK_EVENT_MENU | PK_EVENT_SHORTCUT | PK_EVENT_ENCODER | PK_EVENT_HOME_KEY
            ))
    {
        return PK_STATUS_UNAVAILABLE;
    }
    let result = match batch.kind {
        PK_EVENT_DOCUMENT => documents::step(unsafe { &mut *slot }, transfer),
        #[cfg(feature = "device")]
        PK_EVENT_REVIEW => approval::step(unsafe { &mut *slot }, &transfer),
        #[cfg(feature = "device")]
        PK_EVENT_HANDSET => handset::review(&transfer),
        PK_EVENT_TRIAL => trial::update(unsafe { &mut *slot }, &transfer),
        PK_EVENT_ENCODER => encoder::update(unsafe { &mut *slot }, &transfer),
        PK_EVENT_SHORTCUT => shortcut::step(unsafe { &mut *slot }, &transfer),
        PK_EVENT_MENU => menu::step(unsafe { &mut *slot }, &transfer),
        PK_EVENT_PLAN => pages::plan(transfer),
        PK_EVENT_HOME_KEY => pages::home_key(&transfer),
        #[cfg(feature = "device")]
        PK_EVENT_VIEWER => viewer::step(unsafe { &mut *slot }, &transfer),
        PK_EVENT_TOUCH => gestures::step(unsafe { &mut *slot }, &transfer),
        #[cfg(feature = "device")]
        PK_EVENT_ROUTES => routing::resolve(&transfer),
        #[cfg(feature = "device")]
        PK_EVENT_LOOKUP => routing::lookup(&transfer),
        #[cfg(feature = "device")]
        PK_EVENT_PRESS => routing::press(unsafe { &mut *slot }, &transfer),
        #[cfg(feature = "device")]
        PK_EVENT_DIRECT => direct::step(unsafe { &mut *slot }, &transfer),
        PK_EVENT_SNAPSHOT => frame::publish(unsafe { &mut *slot }, &transfer),
        #[cfg(feature = "device")]
        PK_EVENT_SERVICE => observations::service(unsafe { &*slot }, &transfer),
        #[cfg(feature = "device")]
        PK_EVENT_MONITOR => monitor::step(unsafe { &mut *slot }, &transfer),
        #[cfg(feature = "device")]
        PK_EVENT_OBSERVATIONS => observations::receive(unsafe { &mut *slot }, &transfer),
        #[cfg(feature = "device")]
        PK_EVENT_RECEIVER => avr::query(&transfer),
        #[cfg(feature = "device")]
        PK_EVENT_REGIONS | PK_EVENT_HIT | PK_EVENT_OUTLINE => geometry::query(&transfer),
        #[cfg(feature = "device")]
        PK_EVENT_SCENE_START | PK_EVENT_SCENE_POLL | PK_EVENT_SCENE_CANCEL => {
            scene::step(unsafe { &mut *slot }, &transfer)
        }
        #[cfg(feature = "device")]
        _ if batch.payload.bytes != 0 || batch.output.bytes != 0 => Err(PK_STATUS_INVALID),
        #[cfg(feature = "device")]
        _ => unsafe { &mut *slot }.apply(batch),
        #[cfg(not(feature = "device"))]
        _ => Err(PK_STATUS_INVALID),
    };
    match result {
        Ok(value) => {
            unsafe { reply.write(value) };
            PK_STATUS_OK
        }
        Err(status) => status,
    }
}

unsafe fn frame(state: *const u8, request: *const PkProjection, out: *mut PkDisplay) -> u32 {
    // SAFETY: this is the only caller. The owner pins all four input
    // spans and keeps destination buffers disjoint for this call.
    unsafe { frame::render(state, request, out) }.map_or_else(|error| error, |()| PK_STATUS_OK)
}

unsafe fn drop(state: *mut u8) -> u32 {
    let slot = state.cast::<State>();
    if !valid(slot) {
        return PK_STATUS_INVALID;
    }
    // SAFETY: owner has stopped producers and copied outstanding effects.
    if unsafe { slot.cast::<u64>().read() } != PK_FINGERPRINT {
        return PK_STATUS_CLOSED;
    }
    unsafe {
        slot.drop_in_place();
        slot.write_bytes(0, 1);
    }
    PK_STATUS_OK
}
