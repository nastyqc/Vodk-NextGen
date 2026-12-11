// worldsmith by worldsmithh and the worldsmith contributors (GPL-3.0-or-later). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "worldsmith by worldsmithh": see NOTICE.md.

use crate::locate::Game;
use crate::mem::read;
use crate::scriptthread::{cmd, entity_cmd};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

const DAMAGE_TYPES: i32 = 19;
const INFINITE_STAMINA_FLAG: u32 = 540;
const SET_ENTITY_INVINCIBLE: u64 = crate::gd::SET_ENTITY_INVINCIBLE;
const SET_PED_INFINITE_AMMO_ALL_WEAPONS: u64 = crate::gd::SET_PED_INFINITE_AMMO_ALL_WEAPONS;
const SET_PED_CONFIG_FLAG: u64 = crate::gd::SET_PED_CONFIG_FLAG;
const SET_ENTITY_HEALTH: u64 = crate::gd::SET_ENTITY_HEALTH;
const GET_PED_MAX_HEALTH: u64 = crate::gd::GET_PED_MAX_HEALTH;
const SET_VEHICLE_FIXED: u64 = crate::gd::SET_VEHICLE_FIXED;
const SET_VEHICLE_DIRT_LEVEL: u64 = crate::gd::SET_VEHICLE_DIRT_LEVEL;
const SET_CLOCK_TIME: u64 = crate::gd::SET_CLOCK_TIME;

pub static GOD: AtomicBool = AtomicBool::new(false);
pub static AMMO: AtomicBool = AtomicBool::new(false);
pub static STAMINA: AtomicBool = AtomicBool::new(false);

fn on_game<R: Send + 'static>(f: impl FnOnce() -> R + Send + 'static) -> Option<R> {
    crate::gamethread::call(f)
}

pub fn set_god(g: &Game, ped: u64, on: bool) {
    if entity_cmd(g.base, ped, SET_ENTITY_INVINCIBLE, &[u64::from(on)]).is_some() {
        return;
    }
    let base = g.base;
    on_game(move || unsafe {
        let f: unsafe extern "system" fn(u64, i32, f32) = std::mem::transmute(base + crate::gd::PED_SET_INVINCIBLE);
        for t in 0..DAMAGE_TYPES {
            f(ped, t, if on { 0.0 } else { 1.0 });
        }
    });
}

const GET_CURRENT_PED_WEAPON: u64 = crate::gd::GET_CURRENT_PED_WEAPON;
const GET_AMMO_IN_CLIP: u64 = crate::gd::GET_AMMO_IN_CLIP;
const SET_AMMO_IN_CLIP: u64 = crate::gd::SET_AMMO_IN_CLIP;

const SET_PED_INFINITE_AMMO_CLIP: u64 = crate::gd::SET_PED_INFINITE_AMMO_CLIP;

pub fn install(g: &Game) {
    if let Ok(ped) = crate::game::player_ped(g) {
        entity_cmd(g.base, ped, SET_PED_INFINITE_AMMO_CLIP, &[0]);
    }
    crate::events::on(g, crate::events::Event::PlayerShot, refill_clip);
}

pub fn refill_clip(g: &Game) {
    if crate::toggles::is_on(crate::toggles::AMMO) {
        top_up(g);
    }
}

fn weapon_ref(key: &[u8; 16]) -> [u64; 4] {
    let q0 = u64::from_le_bytes(key[..8].try_into().unwrap());
    let q1 = u64::from_le_bytes(key[8..].try_into().unwrap());
    [(q0 >> 32) | (q0 & 0xffff_ffff) << 32, (q1 >> 32) | (q1 & 0xffff_ffff) << 32, 0, 0]
}

pub fn top_up(g: &Game) -> String {
    let cached = KEYS.lock().unwrap().clone();
    match fill_held(cached) {
        Ok(done) => done,
        Err(held) if held != 0 => {
            let Ok(ped) = crate::game::player_ped(g) else { return "no player".into() };
            let keys: Vec<[u8; 16]> = crate::garage::items(g, ped).into_iter().filter(|i| i.hash == held).map(|i| i.key).collect();
            *KEYS.lock().unwrap() = (held, keys.clone());
            fill_held((held, keys)).unwrap_or_else(|h| format!("{h:08x}: no item fills"))
        }
        Err(_) => "no weapon in hand".into(),
    }
}

static KEYS: std::sync::Mutex<(u32, Vec<[u8; 16]>)> = std::sync::Mutex::new((0, Vec::new()));

fn fill_held((cached, keys): (u32, Vec<[u8; 16]>)) -> Result<String, u32> {
    crate::scriptthread::call(move || {
        use crate::scriptthread::{native, PLAYER_PED_ID};
        let Some(p) = native(PLAYER_PED_ID, &[]) else { return Err(0) };
        let mut w = [0u64; 4];
        let held = native(GET_CURRENT_PED_WEAPON, &[p[0], p[1], w.as_mut_ptr() as u64, 0, 0]).filter(|r| r[0] & 0xff != 0).map(|_| w[0] as u32).unwrap_or(0);
        if held == 0 || held != cached {
            return Err(held);
        }
        let clip = |r: &mut [u64; 4]| {
            let mut n = 0u64;
            native(GET_AMMO_IN_CLIP, &[p[0], p[1], &mut n as *mut u64 as u64, r.as_mut_ptr() as u64]).filter(|x| x[0] & 0xff != 0).map(|_| n & 0xffff_ffff)
        };
        let mut out = Vec::new();
        for k in &keys {
            let mut r = weapon_ref(k);
            let Some(before) = clip(&mut r) else { continue };
            native(SET_AMMO_IN_CLIP, &[p[0], p[1], r.as_mut_ptr() as u64, 9999]);
            out.push(format!("{before} -> {:?}", clip(&mut r)));
        }
        if out.is_empty() {
            return Err(held);
        }
        Ok(format!("{held:08x}: {}", out.join(", ")))
    })
    .unwrap_or(Err(0))
}

pub fn set_ammo(g: &Game, ped: u64, on: bool) {
    if entity_cmd(g.base, ped, SET_PED_INFINITE_AMMO_ALL_WEAPONS, &[u64::from(on)]).is_some() {
        return;
    }
    let (base, id) = (g.base, read::<u32>(ped + crate::gd::PED_ENTITY_ID).unwrap_or(0));
    on_game(move || unsafe {
        let inv_of: unsafe extern "system" fn(u32) -> u64 = std::mem::transmute(base + crate::gd::INVENTORY_GET);
        let inv = inv_of(id);
        if inv == 0 {
            return;
        }
        let ammo: unsafe extern "system" fn(u64, u8) = std::mem::transmute(base + crate::gd::PED_REFILL_AMMO);
        ammo(inv + crate::gd::INVENTORY_QUERY, u8::from(on));
    });
}

pub fn set_stamina(g: &Game, ped: u64, on: bool) {
    if entity_cmd(g.base, ped, SET_PED_CONFIG_FLAG, &[u64::from(INFINITE_STAMINA_FLAG), u64::from(on)]).is_some() {
        return;
    }
    let base = g.base;
    on_game(move || unsafe {
        let f: unsafe extern "system" fn(u64, u32, u8) = std::mem::transmute(base + crate::gd::PED_SET_STAMINA);
        f(ped, INFINITE_STAMINA_FLAG, u8::from(on));
    });
}

pub fn heal(g: &Game, ped: u64) -> bool {
    let base = g.base;
    let by_cmd = crate::scriptthread::call(move || {
        let h = crate::scriptthread::handle_of(base, ped);
        let max = crate::scriptthread::native(GET_PED_MAX_HEALTH, &h)?[0] as u32;
        crate::scriptthread::native(SET_ENTITY_HEALTH, &[h[0], h[1], u64::from(max), 0, 0, 1, 1])
    })
    .flatten();
    if by_cmd.is_some() {
        return true;
    }
    let base = g.base;
    on_game(move || unsafe {
        let max: unsafe extern "system" fn(u64) -> f32 = std::mem::transmute(base + crate::gd::PED_MAX_HEALTH);
        let set: unsafe extern "system" fn(u64, f32, u8) = std::mem::transmute(base + crate::gd::PED_SET_HEALTH);
        set(ped, max(ped), 0);
    })
    .is_some()
}

pub fn fix_car(g: &Game, veh: u64) -> bool {
    if entity_cmd(g.base, veh, SET_VEHICLE_FIXED, &[]).is_some() {
        entity_cmd(g.base, veh, SET_VEHICLE_DIRT_LEVEL, &[u64::from(0.0f32.to_bits())]);
        return true;
    }
    let base = g.base;
    on_game(move || unsafe {
        let f: unsafe extern "system" fn(u64) = std::mem::transmute(base + crate::gd::VEHICLE_FIX);
        f(veh);
    })
    .is_some()
}

pub fn set_time(g: &Game, hour: i32) {
    if cmd(SET_CLOCK_TIME, &[hour as u32 as u64, 0, 0, 0]).is_some() {
        return;
    }
    let base = g.base;
    on_game(move || unsafe {
        let f: unsafe extern "system" fn(i32, i32, i32) = std::mem::transmute(base + crate::gd::CLOCK_SET_TIME);
        f(hour, 0, 0);
    });
}

pub fn tick(g: &Game) {
    static LAST: AtomicU64 = AtomicU64::new(0);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    if now < LAST.load(Ordering::Relaxed) + 2 {
        return;
    }
    LAST.store(now, Ordering::Relaxed);
    let (god, ammo, stamina) = (GOD.load(Ordering::Relaxed), AMMO.load(Ordering::Relaxed), STAMINA.load(Ordering::Relaxed));
    if !(god || ammo || stamina) {
        return;
    }
    let Ok(ped) = crate::game::player_ped(g) else { return };
    if god {
        set_god(g, ped, true);
    }
    if ammo {
        set_ammo(g, ped, true);
    }
    if stamina {
        set_stamina(g, ped, true);
    }
}
