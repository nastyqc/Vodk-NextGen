// worldsmith by worldsmithh and the worldsmith contributors (GPL-3.0-or-later). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "worldsmith by worldsmithh": see NOTICE.md.

use crate::lang::tr;
use crate::locate::Game;
use crate::mem::{ptr_ok, read};
use crate::scriptthread::{cmd, entity_cmd};
use std::sync::atomic::{AtomicBool, Ordering};

const MAX_LEVEL: i32 = 6;
const MAX_LEVEL_GLOBAL: u64 = crate::gd::MAX_LEVEL_GLOBAL;
const CLEAR_PLAYER_WANTED_LEVEL: u64 = crate::gd::CLEAR_PLAYER_WANTED_LEVEL;
const GET_PLAYER_WANTED_LEVEL: u64 = crate::gd::GET_PLAYER_WANTED_LEVEL;
const SET_WANTED_LEVEL_FOR_PED: u64 = crate::gd::SET_WANTED_LEVEL_FOR_PED;
const SET_MAX_WANTED_LEVEL: u64 = crate::gd::SET_MAX_WANTED_LEVEL;

pub static NEVER: AtomicBool = AtomicBool::new(false);

pub fn clear(g: &Game, ped: u64) -> bool {
    if entity_cmd(g.base, ped, CLEAR_PLAYER_WANTED_LEVEL, &[]).is_some() {
        return true;
    }
    let base = g.base;
    crate::gamethread::call(move || unsafe {
        let f: unsafe extern "system" fn(u64) = std::mem::transmute(base + crate::gd::CLEAR_WANTED);
        f(ped);
    })
    .is_some()
}

pub fn level(g: &Game, ped: u64) -> Option<i32> {
    if let Some(r) = entity_cmd(g.base, ped, GET_PLAYER_WANTED_LEVEL, &[]) {
        return Some(r[0] as i32);
    }
    let (base, id) = (g.base, read::<u32>(ped + crate::gd::ENTITY_ID)?);
    let comp = crate::gamethread::call(move || unsafe {
        let f: unsafe extern "system" fn(u32) -> u64 = std::mem::transmute(base + crate::gd::WANTED_COMPONENT);
        f(id)
    })?;
    ptr_ok(comp).then(|| read::<i32>(comp + crate::gd::WANTED_COMPONENT_LEVEL)).flatten()
}

pub fn set_level(g: &Game, ped: u64, n: i32) -> bool {
    let base = g.base;
    let n = n.clamp(0, MAX_LEVEL);
    if entity_cmd(base, ped, SET_WANTED_LEVEL_FOR_PED, &[n as u64]).is_some() {
        return true;
    }
    crate::gamethread::call(move || unsafe {
        let f: unsafe extern "system" fn(u64, i32, u8, u8, u8) = std::mem::transmute(base + crate::gd::SET_WANTED_LEVEL);
        f(ped, n, 1, 1, 1);
    })
    .is_some()
}

pub fn max_out(g: &Game, ped: u64) -> String {
    if NEVER.load(Ordering::Relaxed) {
        return tr("never wanted is on").into();
    }
    let max = read::<i32>(g.base + MAX_LEVEL_GLOBAL).filter(|m| (1..=MAX_LEVEL).contains(m)).unwrap_or(MAX_LEVEL);
    if !set_level(g, ped, max) {
        return tr("could not set the wanted level").into();
    }
    crate::nap(std::time::Duration::from_millis(500));
    match level(g, ped).unwrap_or(0) {
        0 => tr("wanted level stays 0 (police ignore me is on)").into(),
        n => tr("wanted level {n} of {max}").replacen("{n}", &n.to_string(), 1).replacen("{max}", &max.to_string(), 1),
    }
}

fn set_max(g: &Game, max: i32) {
    if cmd(SET_MAX_WANTED_LEVEL, &[max as u64]).is_some() {
        return;
    }
    let base = g.base;
    crate::gamethread::call(move || unsafe {
        let f: unsafe extern "system" fn(i32) = std::mem::transmute(base + crate::gd::SET_MAX_WANTED);
        f(max);
    });
}

pub fn set_never(g: &Game, ped: u64, on: bool) {
    NEVER.store(on, Ordering::Relaxed);
    set_max(g, if on { 0 } else { MAX_LEVEL });
    if on {
        clear(g, ped);
    }
}

pub fn tick(g: &Game) {
    if NEVER.load(Ordering::Relaxed) && read::<i32>(g.base + MAX_LEVEL_GLOBAL).is_some_and(|m| m != 0) {
        set_max(g, 0);
    }
}

const LAW: u64 = 0x11CA_4541;
fn records(p: [u64; 2]) -> (u64, u64) {
    use crate::scriptthread::native;
    let cat = |c: u64| native(crate::gd::_HAS_ENTITY_CRIMES_FOR_FACTION_TYPE, &[p[0], p[1], c, 0, 0, 1]).map_or(0, |r| r[0] & 0xff);
    let standing = native(crate::gd::_GET_FACTION_STANDING_FOR_ENTITY, &[p[0], p[1], LAW, p[0], p[1], 1]).map_or(0, |r| r[0] & 0xffff_ffff);
    (cat(0) | cat(4), standing)
}

pub(crate) fn heat_left(p: [u64; 2]) -> bool {
    records(p) != (0, 0)
}

pub fn clear_all() -> String {
    use crate::scriptthread::{PLAYER_PED_ID, native};
    crate::scriptthread::call(|| {
        let Some(r) = native(PLAYER_PED_ID, &[]) else { return tr("no player").to_string() };
        let p = [r[0], r[1]];
        let before = records(p);
        if let Some(id) = native(crate::gd::_GET_WANTED_INCIDENT_FOR_PED, &[p[0], p[1], 0, 0]).map(|r| r[0] as i32)
            && id != -1
            && native(crate::gd::IS_INCIDENT_VALID, &[id as u64, 0]).is_some_and(|r| r[0] & 0xff != 0)
        {
            native(crate::gd::DELETE_INCIDENT, &[id as u64]);
        }
        native(crate::gd::CLEAR_PLAYER_WANTED_LEVEL, &p);
        native(crate::gd::_CLEAR_PED_LAW_RECORDS_FOR_FACTION, &[p[0], p[1], LAW, 0, 1]);
        native(crate::gd::_DISCARD_CRIMES_OF_PED, &p);
        native(crate::gd::_CLEAR_PED_CRIMES_FOR_FACTION, &[p[0], p[1], LAW, 0, 0]);
        if let Some(f) = native(crate::gd::_GET_LAW_FACTION_OF_PED, &[0, 0]).map(|r| r[0] & 0xffff_ffff).filter(|&f| f != 0 && f != LAW) {
            native(crate::gd::_CLEAR_PED_CRIMES_FOR_FACTION, &[p[0], p[1], f, 0, 0]);
        }
        let veh = native(crate::gd::GET_VEHICLE_PED_IS_USING, &[p[0], p[1], 0]).map(|r| [r[0], r[1]]).filter(|v| v[0] != 0);
        for e in std::iter::once(p).chain(veh) {
            for c in 0..5 {
                native(crate::gd::_ABSOLVE_PED_CRIMES, &[e[0], e[1], c, 0, 0]);
            }
        }
        if let Some(v) = veh {
            native(crate::gd::_CLEAR_PED_CRIMES_FOR_FACTION, &[v[0], v[1], LAW, 0, 0]);
        }
        native(crate::gd::_CLEAR_CRIME_RECORD_FOR_PED, &[p[0], p[1], 1]);
        native(crate::gd::_CLEAR_CRIME_RECORD_FOR_PED, &[p[0], p[1], 0]);
        native(crate::gd::_CLEAR_PED_LAW_JURISDICTION, &[p[0], p[1], LAW]);
        native(crate::gd::_ABSOLVE_PED_RECOGNITION, &[p[0], p[1], LAW, p[0], p[1]]);
        native(crate::gd::_ABSOLVE_PED_FROM_WITNESSES, &[p[0], p[1], 0, 0]);
        native(crate::gd::RESET_WANTED_LEVEL_DIFFICULTY, &p);
        native(crate::gd::_CLEAR_ACTIVE_STUNT_JUMP, &[]);
        native(crate::gd::CANCEL_ALL_POLICE_REPORTS, &[]);
        let after = records(p);
        format!("{} ({} {:x} -> {:x}, {} {:x} -> {:x})", tr("wanted and heat cleared"), tr("records"), before.0, after.0, tr("law standing"), before.1, after.1)
    })
    .unwrap_or_else(|| "script thread not ready".into())
}

const CRIME_TIERS: [u32; 7] = [0, 0xDCE6_E966, 0xB846_A9F9, 0x7989_9614, 0x622E_EB4E, 0x5D81_EFFB, 0x9326_A70C];
pub static CRIME_LOCK: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub(crate) fn crime_tier(p: [u64; 2]) -> usize {
    let h = crate::scriptthread::native(crate::gd::_GET_FACTION_STANDING_FOR_ENTITY, &[p[0], p[1], LAW, p[0], p[1], 1]).map_or(0, |r| r[0] as u32);
    CRIME_TIERS.iter().position(|&t| t == h).unwrap_or(0)
}

pub(crate) fn set_crime_tier(p: [u64; 2], n: usize) {
    use crate::scriptthread::native;
    native(crate::gd::_CLEAR_PED_CRIMES_FOR_FACTION, &[p[0], p[1], LAW, 0, 0]);
    if n > 0 {
        native(crate::gd::_SET_FACTION_STANDING_FOR_ENTITY, &[p[0], p[1], LAW, p[0], p[1], u64::from(CRIME_TIERS[n % 7]), 1, 1, u64::from((-1.0f32).to_bits()), 0]);
    }
}

pub fn next_crime_tier() -> String {
    step_crime_tier(1)
}

pub fn prev_crime_tier() -> String {
    step_crime_tier(CRIME_TIERS.len() - 1)
}

fn step_crime_tier(d: usize) -> String {
    use crate::scriptthread::{PLAYER_PED_ID, native};
    crate::scriptthread::call(move || {
        let Some(r) = native(PLAYER_PED_ID, &[]) else { return tr("no player").to_string() };
        let p = [r[0], r[1]];
        let n = (crime_tier(p) + d) % CRIME_TIERS.len();
        set_crime_tier(p, n);
        CRIME_LOCK.store(n, Ordering::Relaxed);
        format!("{} {} ({} {})", tr("suspect stars"), n, tr("read back"), crime_tier(p))
    })
    .unwrap_or_else(|| "script thread not ready".into())
}
