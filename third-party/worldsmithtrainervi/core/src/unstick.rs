// worldsmith by worldsmithh and the worldsmith contributors (GPL-3.0-or-later). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "worldsmith by worldsmithh": see NOTICE.md.

use crate::lang::tr;
use crate::mem::read;
use crate::scriptthread::{PLAYER_PED_ID, native};

const GET_CURRENT_PLAYER_ID: u64 = crate::gd::GET_CURRENT_PLAYER_ID;
const SET_PLAYER_CONTROL: u64 = crate::gd::ADD_STATE_REQUEST;
const CLEAR_STATE_REQUEST: u64 = crate::gd::CLEAR_STATE_REQUEST;
const FREEZE_ENTITY_POSITION: u64 = crate::gd::FREEZE_ENTITY_POSITION;
const SET_ENTITY_COLLISION: u64 = crate::gd::SET_ENTITY_COLLISION;
const RENDER_SCRIPT_CAMS: u64 = crate::gd::RENDER_SCRIPT_CAMS;
const CLEAR_FOCUS: u64 = crate::gd::CLEAR_FOCUS;
const REMOVE_CONTROL_REQUEST: u64 = crate::gd::REMOVE_CONTROL_REQUEST;
const NO_PLAYER_CONTROL: u32 = 0x250A_2665;
const DOES_CAM_EXIST: u64 = crate::gd::DOES_CAM_EXIST;
const IS_CAM_RENDERING: u64 = crate::gd::IS_CAM_RENDERING;
const SET_CAM_ACTIVE: u64 = crate::gd::SET_CAM_ACTIVE;
const DESTROY_CAM: u64 = crate::gd::DESTROY_CAM;
const CLEAR_GAMEPLAY_CAM_SCRIPT_STATE: u64 = crate::gd::CLEAR_GAMEPLAY_CAM_SCRIPT_STATE;
const CLEAR_CAM_BOOL_OVERRIDE: u64 = crate::gd::CLEAR_CAM_BOOL_OVERRIDE;
const SCRIPT_CONTROLLED_VIEW: u64 = crate::gd::SCRIPT_CONTROLLED_VIEW;
const FORCE_VIEW_FLAG: u64 = crate::gd::FORCE_VIEW_FLAG;
const IS_IN_GAMEPLAY_CAM_VIEW_MODE: u64 = crate::gd::IS_IN_GAMEPLAY_CAM_VIEW_MODE;
const SET_GAMEPLAY_CAM_BASE_VIEW_MODE: u64 = crate::gd::SET_GAMEPLAY_CAM_BASE_VIEW_MODE;
const IS_FIRST_PERSON_CAMERA_ACTIVE: u64 = crate::gd::IS_FIRST_PERSON_CAMERA_ACTIVE;
const OUR_CAMS: &str = "WORLDSMITH_FREE_CAMS";
const PLAYER_RECORD: u64 = crate::gd::PLAYER_RECORD;
const ERASE_REQUEST: u64 = crate::gd::ERASE_REQUEST;
const PRESET_INDEX: u64 = crate::gd::PRESET_INDEX;
const INPUT_LISTS: u64 = crate::gd::INPUT_LISTS;
const INPUT_LIST_COUNT: u64 = crate::gd::INPUT_LIST_COUNT;
const OWNER: u64 = 0x5753_4D54;

fn base() -> u64 {
    crate::scriptthread::game_base()
}

fn no_control_requests() -> Vec<u64> {
    let index: unsafe extern "system" fn(u32) -> u16 = unsafe { std::mem::transmute(base() + PRESET_INDEX) };
    let want = unsafe { index(NO_PLAYER_CONTROL) };
    let mut out = Vec::new();
    if want == 0xffff {
        return out;
    }
    for s in 0..u64::from(read::<u32>(base() + INPUT_LIST_COUNT).unwrap_or(0).min(256)) {
        let list = base() + INPUT_LISTS + s * crate::gd::INPUT_LIST_SIZE + crate::gd::INPUT_LIST_REQUESTS;
        let (Some(n), Some(at)) = (read::<u32>(list + crate::gd::INPUT_LIST_COUNT_AT), read::<u64>(list + crate::gd::INPUT_LIST_ARRAY)) else { continue };
        for k in 0..u64::from(n.min(1024)) {
            if let Some(e) = read::<[u8; 8]>(at + crate::gd::INPUT_REQUEST_SIZE * k)
                && u16::from_le_bytes([e[crate::gd::INPUT_REQUEST_PRESET as usize], e[crate::gd::INPUT_REQUEST_PRESET as usize + 1]]) == want
            {
                out.push(u64::from(u32::from_le_bytes([e[crate::gd::INPUT_REQUEST_HANDLE as usize], e[crate::gd::INPUT_REQUEST_HANDLE as usize + 1], e[crate::gd::INPUT_REQUEST_HANDLE as usize + 2], e[crate::gd::INPUT_REQUEST_HANDLE as usize + 3]])));
            }
        }
    }
    out
}

fn keys(set: u64) -> Vec<u64> {
    let (Some(groups), Some(table)) = (read::<u32>(set), read::<u64>(set + crate::gd::STATE_SET_TABLE)) else { return Vec::new() };
    let mut out = Vec::new();
    for g in 0..u64::from(groups.min(64)) {
        let at = table + g * crate::gd::STATE_SET_GROUP_SIZE;
        let Some(ctrl) = read::<[u8; 16]>(at) else { break };
        for (k, c) in ctrl.iter().enumerate() {
            if c & 0x80 == 0
                && let Some(key) = read::<u64>(at + crate::gd::STATE_SET_GROUP_KEYS + 8 * k as u64)
            {
                out.push(key);
            }
        }
    }
    out
}

fn release_holds(player: u64) -> bool {
    let record: unsafe extern "system" fn(u32) -> u64 = unsafe { std::mem::transmute(base() + PLAYER_RECORD) };
    let erase: unsafe extern "system" fn(u64, u32, u64) -> u64 = unsafe { std::mem::transmute(base() + ERASE_REQUEST) };
    let r = unsafe { record(player as u32) };
    if r == 0 {
        return false;
    }
    let sets = r + crate::gd::PLAYER_RECORD_SETS;
    let mut found = false;
    for slot in 0..3u32 {
        let set = sets + crate::gd::STATE_SETS_FIRST + u64::from(slot) * crate::gd::STATE_SET_SIZE;
        if read::<u32>(set + crate::gd::STATE_SET_COUNT).unwrap_or(0) == 0 {
            continue;
        }
        found = true;
        for key in keys(set) {
            unsafe { erase(sets, slot, key) };
        }
        if read::<u32>(set + crate::gd::STATE_SET_COUNT).unwrap_or(0) != 0 && keys(set).is_empty() {
            unsafe { ((set + crate::gd::STATE_SET_COUNT) as *mut u32).write_volatile(0) };
        }
        native(SET_PLAYER_CONTROL, &[player, u64::from(slot), OWNER]);
        native(CLEAR_STATE_REQUEST, &[player, u64::from(slot), OWNER]);
    }
    found
}

fn our_cams() -> Vec<u64> {
    std::env::var(OUR_CAMS).unwrap_or_default().split(',').filter_map(|x| u64::from_str_radix(x, 16).ok()).collect()
}

pub fn remember_cam(cam: u64) {
    let mut v = our_cams();
    v.push(cam);
    let s = v.iter().map(|c| format!("{c:x}")).collect::<Vec<_>>().join(",");
    unsafe { std::env::set_var(OUR_CAMS, s) };
}

pub fn drop_cams() {
    for cam in our_cams() {
        if native(DOES_CAM_EXIST, &[cam]).is_some_and(|r| r[0] & 0xff != 0) {
            native(SET_CAM_ACTIVE, &[cam, 0]);
            native(DESTROY_CAM, &[cam, 0]);
        }
    }
    unsafe { std::env::remove_var(OUR_CAMS) };
}

pub fn here() {
    drop_cams();
    stray_cams();
    native(RENDER_SCRIPT_CAMS, &[0, 0, 0, 1, 0, 0]);
    native(CLEAR_FOCUS, &[]);
    if let Some(p) = native(PLAYER_PED_ID, &[]) {
        native(FREEZE_ENTITY_POSITION, &[p[0], p[1], 0]);
        native(SET_ENTITY_COLLISION, &[p[0], p[1], 1, 0, 0]);
    }
    let inputs = no_control_requests();
    for &h in &inputs {
        native(REMOVE_CONTROL_REQUEST, &[h]);
    }
    let player = native(GET_CURRENT_PLAYER_ID, &[]).map_or(0, |r| r[0] & 0xffff_ffff);
    let holds = player != 0 && release_holds(player);
    let fp = view_back();
    crate::log!("unstick: {} input requests removed, holds {}, view {}", inputs.len(), if holds { "released" } else { "none" }, fp);
}

fn view_back() -> &'static str {
    let first = || native(IS_FIRST_PERSON_CAMERA_ACTIVE, &[1, 0, 0]).is_some_and(|r| r[0] & 0xff != 0);
    let was = first();
    crate::toggles::FIRST_PERSON_ON.store(false, std::sync::atomic::Ordering::Relaxed);
    if crate::toggles::is_on(crate::toggles::FIRST_PERSON) {
        crate::toggles::toggle(crate::toggles::FIRST_PERSON);
    }
    native(CLEAR_GAMEPLAY_CAM_SCRIPT_STATE, &[]);
    native(CLEAR_CAM_BOOL_OVERRIDE, &[]);
    native(SCRIPT_CONTROLLED_VIEW, &[0]);
    native(FORCE_VIEW_FLAG, &[0]);
    let m = (0..3).find(|&m| native(IS_IN_GAMEPLAY_CAM_VIEW_MODE, &[m]).is_some_and(|r| r[0] & 0xff != 0)).unwrap_or(1);
    native(SET_GAMEPLAY_CAM_BASE_VIEW_MODE, &[m]);
    match (was, first()) {
        (false, _) => "third person already",
        (true, false) => "back to third person",
        (true, true) => "still first person (next frame decides)",
    }
}

fn stray_cams() {
    for h in (0..64u64).flat_map(|g| (0..16).map(move |i| g << 8 | i)) {
        if native(IS_CAM_RENDERING, &[h]).is_some_and(|r| r[0] & 0xff != 0) {
            native(SET_CAM_ACTIVE, &[h, 0]);
            crate::log!("unstick: camera {h:#x} was still rendering");
        }
    }
}

pub fn run() -> String {
    let done = crate::scriptthread::call(|| {
        here();
    });
    if done.is_some() { tr("Unstick me").into() } else { "script thread not ready".into() }
}
