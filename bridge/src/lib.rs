#![no_std]
#![allow(non_snake_case)]
//! Experimental game-side adapter. The tracking process remains native Linux.
mod frame;
mod receiver;
#[allow(dead_code)]
#[path = "../../src/wire.rs"]
mod wire;
use core::{
    cell::UnsafeCell,
    sync::atomic::{AtomicBool, Ordering},
};
use frame::Frame;
use receiver::Receiver;

mod runtime;

#[derive(Default)]
struct State {
    receiver: Option<Receiver>,
    frame: u16,
    center: [f32; 6],
}

fn axes(p: wire::Sample) -> [f32; 6] {
    let [x, y, z] = p.position;
    [p.yaw, p.pitch, p.roll, x, y, z]
}

struct Shared(UnsafeCell<State>);
// SAFETY: only access through with_state, under exclusive atomic acquisition.
unsafe impl Sync for Shared {}
static STATE: Shared = Shared(UnsafeCell::new(State {
    receiver: None,
    frame: 0,
    center: [0.; 6],
}));
static BUSY: AtomicBool = AtomicBool::new(false);

// Return disabled on concurrent or reentrant calls rather than blocking a game thread.
fn with_state(f: impl FnOnce(&mut State) -> i32) -> i32 {
    if BUSY.swap(true, Ordering::Acquire) {
        return 1;
    }
    // SAFETY: only the caller that acquired BUSY can reach this point.
    let result = f(unsafe { &mut *STATE.0.get() });
    BUSY.store(false, Ordering::Release);
    result
}

#[unsafe(no_mangle)]
pub extern "system" fn NP_StartDataTransmission() -> i32 {
    with_state(|s| {
        if s.receiver.is_none() {
            s.receiver = Receiver::open();
        }
        i32::from(s.receiver.is_none())
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn NP_StopDataTransmission() -> i32 {
    with_state(|s| {
        *s = State::default();
        0
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn NP_ReCenter() -> i32 {
    with_state(|s| {
        if let Some(p) = s.receiver.as_mut().and_then(Receiver::poll) {
            s.center = axes(p);
            0
        } else {
            1
        }
    })
}

/// # Safety
/// Caller must supply a writable 68-byte NPClient frame.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn NP_GetData(out: *mut Frame) -> i32 {
    if out.is_null() {
        return 1;
    }
    let mut result = Frame::new(0, None);
    let status = with_state(|s| {
        // A polling gap can leave only expired packets queued. Returning
        // disabled here can make a game stop polling the device permanently.
        // Keep transmission active but never replay a stale or centered offset.
        let angles = s.receiver.as_mut().map(|receiver| {
            receiver.poll().map_or([0.; 6], |p| {
                let mut values = axes(p);
                for (value, center) in values.iter_mut().zip(s.center) {
                    *value -= center;
                }
                values[0] = values[0].clamp(-180., 180.);
                values[1] = values[1].clamp(-90., 90.);
                values[2] = values[2].clamp(-180., 180.);
                values
            })
        });
        s.frame = s.frame.wrapping_add(1);
        result = Frame::new(s.frame, angles);
        result.status as i32
    });
    unsafe {
        out.write_unaligned(result);
    }
    status
}

/// # Safety
/// Caller must supply a writable 16-bit version.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn NP_QueryVersion(out: *mut u16) -> i32 {
    if out.is_null() {
        return 1;
    }
    unsafe {
        out.write_unaligned(0x0500);
    }
    0
}

/// Fixed NPClient protocol strings from OpenTrack's NP_GetSignature.
/// See ATTRIBUTION.md for the source revision and notices.
///
/// # Safety
/// Caller must supply two writable 200-byte signature fields.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn NP_GetSignature(out: *mut u8) -> i32 {
    if out.is_null() {
        return 1;
    }
    const CLIENT: &[u8] = b"precise head tracking\n put your head into the game\n now go look around\n\n Copyright EyeControl Technologies";
    const PROVIDER: &[u8] = b"hardware camera\n software processing data\n track user movement\n\n Copyright EyeControl Technologies";
    // SAFETY: both identifiers fit within their zero-padded fields.
    unsafe {
        out.write_bytes(0, 400);
        out.copy_from_nonoverlapping(CLIENT.as_ptr(), CLIENT.len());
        out.add(200)
            .copy_from_nonoverlapping(PROVIDER.as_ptr(), PROVIDER.len());
    }
    0
}

#[unsafe(no_mangle)]
pub extern "system" fn NP_RegisterWindowHandle(_: usize) -> i32 {
    0
}
#[unsafe(no_mangle)]
pub extern "system" fn NP_UnregisterWindowHandle() -> i32 {
    NP_StopDataTransmission()
}
#[unsafe(no_mangle)]
pub extern "system" fn NP_RequestData(_: u16) -> i32 {
    0
}
#[unsafe(no_mangle)]
pub extern "system" fn NP_RegisterProgramProfileID(_: u16) -> i32 {
    0
}
#[unsafe(no_mangle)]
pub extern "system" fn NP_StartCursor() -> i32 {
    0
}
#[unsafe(no_mangle)]
pub extern "system" fn NP_StopCursor() -> i32 {
    0
}
#[unsafe(no_mangle)]
pub extern "system" fn NP_GetParameter(_: i32, _: usize) -> i32 {
    1
}
#[unsafe(no_mangle)]
pub extern "system" fn NP_SetParameter(_: i32, _: usize) -> i32 {
    1
}
