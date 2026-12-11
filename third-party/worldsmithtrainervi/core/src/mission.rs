// worldsmith by worldsmithh and the worldsmith contributors (GPL-3.0-or-later). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "worldsmith by worldsmithh": see NOTICE.md.

use crate::lang::tr;
use crate::log;
use crate::mem::read;
use crate::scriptthread::{self as st, native};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

const EVENT_TYPE: u64 = 0xB73A_81DD_DB2C_9477;
pub const SKIP_STAGE: u32 = 4;
const SUBMIT_SCRIPT_EVENT: u64 = crate::gd::SUBMIT_SCRIPT_EVENT;
const GET_PLAYER_INDEX: u64 = crate::gd::GET_PLAYER_INDEX;

fn owns_event() -> bool {
    crate::scriptspawn::owns(EVENT_TYPE)
}

pub fn send(code: u32) -> String {
    match submit(EVENT_TYPE, owns_event, code) {
        Some((Ok(s), t)) => {
            log!("mission: event {code} sent from thread {t}: {s}");
            if code == SKIP_STAGE { tr("skip sent (mission stages only)").into() } else { tr("mission event {code} sent").replacen("{code}", &code.to_string(), 1) }
        }
        Some((Err(e), _)) => format!("{}: {e}", tr("skip failed")),
        None => tr("skip failed: no script thread with the mission event type").into(),
    }
}

pub fn submit(ty: u64, want: fn() -> bool, code: u32) -> Option<(Result<String, String>, u64)> {
    st::call_in(0, want, Duration::from_secs(5), move || {
        let rec = crate::scriptspawn::type_record(ty);
        if rec == 0 {
            return Err(tr("no event type in this script program").to_string());
        }
        let size = read::<u16>(rec + crate::gd::EVENT_RECORD_SIZE).unwrap_or(0);
        let id = read::<u32>(rec + crate::gd::EVENT_RECORD_ID).unwrap_or(0);
        let mut payload = [0u64; crate::gd::EVENT_PAYLOAD_MAX as usize / 8];
        payload[0] = u64::from(code);
        let tyo = [0u64, 0, rec];
        let player = native(GET_PLAYER_INDEX, &[]).map_or(0, |r| r[0]);
        let mut bits = 1u64 << (player & 63);
        native(SUBMIT_SCRIPT_EVENT, &[payload.as_ptr() as u64, tyo.as_ptr() as u64, &mut bits as *mut u64 as u64]).ok_or(tr("command not bound"))?;
        Ok(format!("record {rec:#x} id {id:#x} size {size}"))
    })
}

pub fn skip() -> String {
    send(SKIP_STAGE)
}

const IS_PED_DEAD_OR_DYING: u64 = crate::gd::IS_PED_DEAD_OR_DYING;
const IS_PLAYER_BEING_ARRESTED: u64 = crate::gd::IS_PLAYER_BEING_ARRESTED;
const IS_SCREEN_FADED_OUT: u64 = crate::gd::IS_SCREEN_FADED_OUT;
const SET_CONTROL_VALUE_NEXT_FRAME: u64 = crate::gd::SET_CONTROL_VALUE_NEXT_FRAME;
const INPUT_GAME_MENU_OPTION: u64 = 0xFBD7_B3E6;
const WINDOW_MS: u64 = 30_000;
static FAIL: AtomicU64 = AtomicU64::new(0);
const FADED: u64 = 1 << 63;

fn now_ms() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64 + 1
}

pub fn fail_tick(ped: [u64; 2]) {
    let b = |r: Option<[u64; 4]>| r.is_some_and(|r| r[0] & 0xff != 0);
    let failing = b(native(IS_PED_DEAD_OR_DYING, &[ped[0], ped[1], 1])) || b(native(IS_PLAYER_BEING_ARRESTED, &[ped[0], ped[1], 1]));
    let now = now_ms();
    let mut f = FAIL.load(Ordering::Relaxed);
    if f != 0 && now - (f & !FADED) > WINDOW_MS {
        f = 0;
    }
    if f == 0 {
        if failing {
            log!("mission: player down, auto-skip armed");
            f = now;
        }
    } else if f & FADED == 0 && b(native(IS_SCREEN_FADED_OUT, &[])) {
        f |= FADED;
    }
    FAIL.store(f, Ordering::Relaxed);
    if f & FADED == 0 {
        return;
    }
    let t = (now - (f & !FADED)) % 1000;
    if t % 500 < 200 {
        native(SET_CONTROL_VALUE_NEXT_FRAME, &[if t < 500 { 0 } else { 2 }, INPUT_GAME_MENU_OPTION, u64::from(1.0f32.to_bits())]);
    }
}

const CONTROLLER: u32 = 0xB63F_E7D7;
const SCRIPT_THREADS: u64 = crate::gd::SCRIPT_THREADS;
const SCRIPT_THREAD_COUNT: u64 = crate::gd::SCRIPT_THREAD_COUNT;
const JCC: usize = crate::gd::CONTROLLER_JCC as usize;
static ORIG: [u8; 25] = [
    0xD7, 0x32, 0x94, 0x19, 0xB7, 0xB2, 0xC9, 0xC5, 0xF1, 0xB1, 0xB3, 0x11, 0x46, 0xB9, 0xD3, 0xC1, 0x20, 0xA6, 0x44, 0x1F, 0xCD, 0x45, 0xFC, 0x46, 0x99,
];
static PAYLOAD: [u8; 22] = [0x19, 0xB7, 0x1A, 0x90, 0xDD, 0x0B, 0xF6, 0xC2, 0xD5, 0x0B, 0x5E, 0x67, 0xB1, 0xB3, 0x85, 0x1D, 0xA7, 0x7C, 0xC1, 0x69, 0x19, 0x65];
const ARM: u8 = 0xE0;

fn module_code(g: &crate::locate::Game, hash: u32) -> Option<(u64, usize)> {
    let n = read::<u16>(g.base + SCRIPT_THREAD_COUNT)? as u64;
    let table = read::<u64>(g.base + SCRIPT_THREADS).filter(|&t| crate::mem::ptr_ok(t))?;
    let mut progs: Vec<u64> = Vec::new();
    for i in 0..n.min(1024) {
        let Some(p) = read::<u64>(table + 8 * i).filter(|&p| crate::mem::ptr_ok(p)) else { continue };
        let Some(prog) = read::<u64>(p + crate::gd::SCRIPT_THREAD_PROGRAM).filter(|&p| crate::mem::ptr_ok(p)) else { continue };
        if !progs.contains(&prog) {
            progs.push(prog);
        }
    }
    let mut k = 0;
    while k < progs.len() && progs.len() < 400 {
        let p = progs[k];
        k += 1;
        let count = read::<u32>(p + crate::gd::SCRIPT_PROGRAM_MODULE_COUNT).unwrap_or(0).min(1000) as u64;
        let Some(list) = read::<u64>(p + crate::gd::SCRIPT_PROGRAM_MODULES).filter(|&l| crate::mem::ptr_ok(l)) else { continue };
        for j in 0..count {
            if let Some(m) = read::<u64>(list + crate::gd::SCRIPT_MODULE_ENTRY_SIZE * j).filter(|&m| crate::mem::ptr_ok(m))
                && !progs.contains(&m)
            {
                progs.push(m);
            }
        }
    }
    progs.into_iter().find(|&p| read::<u32>(p + crate::gd::SCRIPT_PROGRAM_NAME) == Some(hash)).and_then(|p| {
        let code = read::<u64>(p + crate::gd::SCRIPT_PROGRAM_CODE).filter(|&c| crate::mem::ptr_ok(c))?;
        let len = read::<u32>(p + crate::gd::SCRIPT_PROGRAM_CODE_LEN)? as usize;
        (len > JCC + ORIG.len() && len < 32 << 20).then_some((code, len))
    })
}

fn write(at: u64, bytes: &'static [u8]) {
    crate::gamethread::call(move || unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), at as *mut u8, bytes.len()) });
}

pub fn skip_mission(g: &crate::locate::Game) -> String {
    let Some((code, _)) = module_code(g, CONTROLLER) else { return tr("No active mission to skip").into() };
    let at = code + JCC as u64;
    if crate::mem::read_bytes(at, ORIG.len()).as_deref() != Some(&ORIG[..]) {
        log!("mission: skip refused, controller bytes at {at:#x} are not the expected ones");
        return format!("{}: {}", tr("Not done"), tr("this game version's mission code is not the one expected"));
    }
    write(at + 3, &PAYLOAD);
    write(at + 2, &[ARM]);
    log!("mission: skip armed at {at:#x}");
    crate::nap(Duration::from_millis(150));
    if module_code(g, CONTROLLER).is_some_and(|c| c.0 == code) {
        write(at + 2, &ORIG[2..3]);
        crate::nap(Duration::from_millis(50));
        if module_code(g, CONTROLLER).is_some_and(|c| c.0 == code) {
            write(at + 3, &ORIG[3..]);
        }
    }
    tr("Skipping mission...").into()
}
