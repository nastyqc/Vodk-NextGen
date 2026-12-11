// worldsmith by worldsmithh and the worldsmith contributors (GPL-3.0-or-later). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "worldsmith by worldsmithh": see NOTICE.md.

#![allow(dead_code)]

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU16, AtomicU32, Ordering};

pub static KEY_FP: AtomicU16 = AtomicU16::new(0x74);
pub static PAD_FP: AtomicU32 = AtomicU32::new(0);
pub static PAD_ACT: AtomicU32 = AtomicU32::new(0);
pub static PAD_OPEN: AtomicU32 = AtomicU32::new(PAD_RB | PAD_DPAD_LEFT);

fn pad_used(_: u32) -> bool {
    false
}

pub const OPEN_CHOICES: [(u32, &str, &str); 5] = [
    (PAD_RB | PAD_DPAD_LEFT, "RB", "D-pad left"),
    (PAD_LB | PAD_DPAD_LEFT, "LB", "D-pad left"),
    (PAD_LB | PAD_RB, "LB", "RB"),
    (PAD_L3 | PAD_R3, "L3", "R3"),
    (PAD_BACK | PAD_START, "Back", "Start"),
];

pub fn open_choice() -> usize {
    OPEN_CHOICES.iter().position(|c| c.0 == PAD_OPEN.load(Ordering::Relaxed)).unwrap_or(0)
}

pub fn open_label(k: usize) -> String {
    let (_, a, b) = OPEN_CHOICES[k];
    format!("{a} + {}", if b.starts_with("D-pad") { crate::lang::tr(b) } else { b })
}

pub fn open_free(mask: u32) -> bool {
    mask != PAD_FP.load(Ordering::Relaxed) && mask != PAD_ACT.load(Ordering::Relaxed) && !pad_used(mask)
}

pub fn step_open(fwd: bool) -> String {
    let n = OPEN_CHOICES.len();
    let mut k = open_choice();
    for _ in 0..n {
        k = (k + if fwd { 1 } else { n - 1 }) % n;
        if open_free(OPEN_CHOICES[k].0) {
            break;
        }
    }
    PAD_OPEN.store(OPEN_CHOICES[k].0, Ordering::Relaxed);
    open_label(k)
}

pub const PAD_CHOICES: [(u32, &str, &str); 6] = [
    (0, "Off", ""),
    (PAD_LB | PAD_DPAD_DOWN, "LB", "D-pad down"),
    (PAD_RB | PAD_DPAD_DOWN, "RB", "D-pad down"),
    (PAD_L3 | PAD_DPAD_DOWN, "L3", "D-pad down"),
    (PAD_R3 | PAD_DPAD_DOWN, "R3", "D-pad down"),
    (PAD_LB | PAD_RB, "LB", "RB"),
];

fn choice(m: &AtomicU32) -> usize {
    let m = m.load(Ordering::Relaxed);
    PAD_CHOICES.iter().position(|c| c.0 == m).unwrap_or(0)
}

pub fn pad_choice() -> usize {
    choice(&PAD_FP)
}

fn step(m: &AtomicU32, other: &AtomicU32, fwd: bool) -> String {
    let n = PAD_CHOICES.len();
    let mut k = choice(m);
    loop {
        k = (k + if fwd { 1 } else { n - 1 }) % n;
        if k == 0 || PAD_CHOICES[k].0 != other.load(Ordering::Relaxed) && PAD_CHOICES[k].0 != PAD_OPEN.load(Ordering::Relaxed) && !pad_used(PAD_CHOICES[k].0) {
            break;
        }
    }
    m.store(PAD_CHOICES[k].0, Ordering::Relaxed);
    pad_label(k)
}

pub fn step_pad(fwd: bool) -> String {
    step(&PAD_FP, &PAD_ACT, fwd)
}

pub fn pad_label(k: usize) -> String {
    let (_, a, b) = PAD_CHOICES[k];
    if b.is_empty() { crate::lang::tr(a).to_string() } else { format!("{a} + {}", crate::lang::tr(b)) }
}

pub const PAD_DPAD_UP: u32 = 0x0001;
pub const PAD_DPAD_DOWN: u32 = 0x0002;
pub const PAD_DPAD_LEFT: u32 = 0x0004;
pub const PAD_DPAD_RIGHT: u32 = 0x0008;
pub const PAD_START: u32 = 0x0010;
pub const PAD_BACK: u32 = 0x0020;
pub const PAD_L3: u32 = 0x0040;
pub const PAD_R3: u32 = 0x0080;
pub const PAD_LB: u32 = 0x0100;
pub const PAD_RB: u32 = 0x0200;
pub const PAD_A: u32 = 0x1000;
pub const PAD_B: u32 = 0x2000;
pub const PAD_X: u32 = 0x4000;
pub const PAD_Y: u32 = 0x8000;
pub const PAD_LT: u32 = 0x1_0000;
pub const PAD_RT: u32 = 0x2_0000;

pub const TRIGGER_ON: u8 = 60;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Gamepad {
    buttons: u16,
    left_trigger: u8,
    right_trigger: u8,
    thumb_lx: i16,
    thumb_ly: i16,
    thumb_rx: i16,
    thumb_ry: i16,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct State {
    packet: u32,
    gamepad: Gamepad,
}

type GetState = unsafe extern "system" fn(u32, *mut State) -> u32;

fn xinput() -> Option<GetState> {
    static FOUND: OnceLock<Option<GetState>> = OnceLock::new();
    *FOUND.get_or_init(|| {
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
        for dll in ["xinput1_4.dll", "xinput1_3.dll", "xinput9_1_0.dll"] {
            let name: Vec<u16> = dll.encode_utf16().chain(std::iter::once(0)).collect();
            let lib = unsafe { LoadLibraryW(name.as_ptr()) };
            if lib.is_null() {
                continue;
            }
            let proc = unsafe { GetProcAddress(lib, c"XInputGetState".as_ptr() as *const u8) };
            if let Some(p) = proc {
                return Some(unsafe { std::mem::transmute::<_, GetState>(p) });
            }
        }
        None
    })
}

pub(crate) fn pad_held(mask: u32) -> bool {
    mask != 0 && pad_buttons() & mask == mask
}

pub fn pad_buttons() -> u32 {
    let mut all = crate::dualsense::buttons_held();
    let Some(get) = xinput() else { return all };
    for slot in 0..4 {
        let mut st = State::default();
        if unsafe { get(slot, &mut st) } != 0 {
            continue;
        }
        let mut down = u32::from(st.gamepad.buttons);
        if st.gamepad.left_trigger > TRIGGER_ON {
            down |= PAD_LT;
        }
        if st.gamepad.right_trigger > TRIGGER_ON {
            down |= PAD_RT;
        }
        all |= down;
    }
    all
}

static STICK: AtomicU32 = AtomicU32::new(0);

pub fn pad_stick() -> u32 {
    let Some(get) = xinput() else { return 0 };
    let before = STICK.load(Ordering::Relaxed);
    let (on, off) = (16_384, 10_922);
    let mut all = 0;
    for slot in 0..4 {
        let mut st = State::default();
        if unsafe { get(slot, &mut st) } != 0 {
            continue;
        }
        let side = |v: i32, plus: u32, minus: u32| {
            if v > on || before & plus != 0 && v > off {
                plus
            } else if v < -on || before & minus != 0 && v < -off {
                minus
            } else {
                0
            }
        };
        all |= side(i32::from(st.gamepad.thumb_lx), PAD_DPAD_RIGHT, PAD_DPAD_LEFT) | side(i32::from(st.gamepad.thumb_ly), PAD_DPAD_UP, PAD_DPAD_DOWN);
    }
    STICK.store(all, Ordering::Relaxed);
    all
}

pub fn pad_axes() -> (f32, f32, f32, f32) {
    let none = || crate::dualsense::axes().unwrap_or((0.0, 0.0, 0.0, 0.0));
    let Some(get) = xinput() else { return none() };
    let mut st = State::default();
    if (0..4).all(|slot| unsafe { get(slot, &mut st) } != 0) {
        return none();
    }
    let axis = |v: i16| if v.unsigned_abs() < 7849 { 0.0 } else { f32::from(v) / 32767.0 };
    let g = &st.gamepad;
    (axis(g.thumb_lx), axis(g.thumb_ly), f32::from(g.left_trigger) / 255.0, f32::from(g.right_trigger) / 255.0)
}

pub fn down() -> Option<&'static str> {
    let key = KEY_FP.load(Ordering::Relaxed);
    if key != 0 && !crate::menu::is_open() && crate::pressed(key) {
        return Some("key");
    }
    (!crate::padmenu::active() && pad_held(PAD_FP.load(Ordering::Relaxed))).then_some("controller")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_combo_cycles_and_skips_first_person() {
        PAD_OPEN.store(PAD_RB | PAD_DPAD_LEFT, Ordering::Relaxed);
        PAD_FP.store(PAD_LB | PAD_RB, Ordering::Relaxed);
        assert_eq!(open_choice(), 0);
        step_open(true);
        assert_eq!(PAD_OPEN.load(Ordering::Relaxed), PAD_LB | PAD_DPAD_LEFT);
        step_open(true);
        assert_eq!(PAD_OPEN.load(Ordering::Relaxed), PAD_L3 | PAD_R3, "LB + RB is first person's");
        assert_eq!(step_open(true), "Back + Start");
        step_open(true);
        assert_eq!(open_choice(), 0, "wraps to RB + D-pad left");
        PAD_OPEN.store(PAD_LB | PAD_RB, Ordering::Relaxed);
        PAD_FP.store(PAD_R3 | PAD_DPAD_DOWN, Ordering::Relaxed);
        step_pad(true);
        assert_eq!(PAD_FP.load(Ordering::Relaxed), 0);
        PAD_OPEN.store(PAD_RB | PAD_DPAD_LEFT, Ordering::Relaxed);
        PAD_FP.store(0, Ordering::Relaxed);
    }
}
