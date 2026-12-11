// worldsmith by worldsmithh and the worldsmith contributors (GPL-3.0-or-later). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "worldsmith by worldsmithh": see NOTICE.md.
use crate::lang::tr;
use crate::locate::Game;
use crate::log;
use crate::scriptthread::{PLAYER_PED_ID, native};
use std::sync::Mutex;

const GET_PLAYER_INDEX: u64 = crate::gd::GET_PLAYER_INDEX;
const CHANGE_PLAYER_TO_PED: u64 = crate::gd::CHANGE_PLAYER_TO_PED;
const GET_PARTNER_CHARACTER_HASH: u64 = crate::gd::GET_PARTNER_CHARACTER_HASH;
const QUERY_PERSCHAR_INDEX_FROM_HASH: u64 = crate::gd::QUERY_PERSCHAR_INDEX_FROM_HASH;
const GET_PERSCHAR_PED_INDEX: u64 = crate::gd::GET_PERSCHAR_PED_INDEX;
const GET_PERSCHAR_INDEX_FROM_PED_INDEX: u64 = crate::gd::GET_PERSCHAR_INDEX_FROM_PED_INDEX;
const GET_PERSCHAR_INFO_HASH: u64 = crate::gd::GET_PERSCHAR_INFO_HASH;
const IS_PLAYER_SWITCH_IN_PROGRESS: u64 = crate::gd::IS_PLAYER_SWITCH_IN_PROGRESS;
const CHARACTER_IS_SWITCHING: u64 = crate::gd::CHARACTER_IS_SWITCHING;
const IS_CUTSCENE_PLAYING: u64 = crate::gd::IS_CUTSCENE_PLAYING;
const IS_SCREEN_FADED_OUT: u64 = crate::gd::IS_SCREEN_FADED_OUT;
const HAS_ROUTE_IN_GPS_SLOT: u64 = crate::gd::HAS_ROUTE_IN_GPS_SLOT;
const GET_VEHICLE_PED_IS_USING: u64 = crate::gd::GET_VEHICLE_PED_IS_USING;
const DOES_ENTITY_EXIST: u64 = crate::gd::DOES_ENTITY_EXIST;
const IS_PED_DEAD_OR_DYING: u64 = crate::gd::IS_PED_DEAD_OR_DYING;
const IS_PED_HUMAN: u64 = crate::gd::IS_PED_HUMAN;
const SET_ENTITY_INVINCIBLE: u64 = crate::gd::SET_ENTITY_INVINCIBLE;
const GET_OFFSET_FROM_ENTITY_IN_WORLD_COORDS: u64 = crate::gd::GET_OFFSET_FROM_ENTITY_IN_WORLD_COORDS;
const SET_ENTITY_COORDS: u64 = crate::scriptthread::SET_ENTITY_COORDS;

static ORIGINAL: Mutex<Option<[u64; 2]>> = Mutex::new(None);
static BORROWED: Mutex<Option<[u64; 2]>> = Mutex::new(None);

fn yes(id: u64, args: &[u64]) -> bool {
    native(id, args).is_some_and(|r| r[0] & 0xff != 0)
}

pub(crate) fn busy(me: [u64; 2]) -> Option<&'static str> {
    if yes(IS_PLAYER_SWITCH_IN_PROGRESS, &[]) || yes(CHARACTER_IS_SWITCHING, &[]) {
        Some(tr("a switch is already going on"))
    } else if yes(IS_CUTSCENE_PLAYING, &[]) || yes(IS_SCREEN_FADED_OUT, &[]) {
        Some(tr("not during a cutscene"))
    } else if crate::spawn::MISSION_GPS_SLOTS.iter().any(|&s| yes(HAS_ROUTE_IN_GPS_SLOT, &[s])) {
        Some(tr("not during a mission"))
    } else if native(GET_VEHICLE_PED_IS_USING, &[me[0], me[1], 0]).is_some_and(|r| r[0] != 0) {
        Some(tr("get out of the car first"))
    } else {
        None
    }
}

pub(crate) fn played_character() -> u32 {
    crate::scriptthread::call(|| {
        let me = native(PLAYER_PED_ID, &[])?;
        let i = native(GET_PERSCHAR_INDEX_FROM_PED_INDEX, &[me[0], me[1]]).filter(|r| r[0] != 0)?;
        native(GET_PERSCHAR_INFO_HASH, &[i[0], i[1]]).map(|r| r[0] as u32)
    })
    .flatten()
    .unwrap_or(0)
}

fn story_character(p: [u64; 2]) -> bool {
    native(GET_PERSCHAR_INDEX_FROM_PED_INDEX, &p).filter(|r| r[0] != 0).and_then(|i| native(GET_PERSCHAR_INFO_HASH, &[i[0], i[1]])).is_some_and(|r| r[0] as u32 != 0)
}

fn become_ped(me: [u64; 2], p: [u64; 2]) -> bool {
    let side = crate::scriptthread::v3([1.5, 0.0, 0.0]);
    if let Some(w) = native(GET_OFFSET_FROM_ENTITY_IN_WORLD_COORDS, &[me[0], me[1], side[0], side[1]]) {
        native(SET_ENTITY_COORDS, &[p[0], p[1], w[0], w[1], 0, 1, 1, 0, u64::from((-1.0f32).to_bits())]);
    }
    let player = native(GET_PLAYER_INDEX, &[]).map_or(0, |r| r[0]);
    native(CHANGE_PLAYER_TO_PED, &[player, p[0], p[1], 0, 0, 0]);
    native(PLAYER_PED_ID, &[]).is_some_and(|r| [r[0], r[1]] == p)
}

pub fn switch_lead() -> String {
    if ORIGINAL.lock().unwrap().is_some() {
        return tr("go back to yourself first").into();
    }
    crate::scriptthread::call(|| {
        let me = native(PLAYER_PED_ID, &[]).map(|r| [r[0], r[1]])?;
        if let Some(why) = busy(me) {
            return Some(why.to_string());
        }
        let partner = native(GET_PARTNER_CHARACTER_HASH, &[])?[0] as u32;
        let e = native(QUERY_PERSCHAR_INDEX_FROM_HASH, &[u64::from(partner)]).filter(|r| r[0] != 0)?;
        let p = native(GET_PERSCHAR_PED_INDEX, &[e[0], e[1]]).map(|r| [r[0], r[1]]).filter(|p| p[0] != 0 && yes(DOES_ENTITY_EXIST, p))?;
        let ok = become_ped(me, p);
        log!("swap: lead switch to {partner:#x}: {ok}");
        Some(if ok { tr("switched").to_string() } else { tr("the game did not switch").to_string() })
    })
    .flatten()
    .unwrap_or_else(|| tr("your partner is not available here").into())
}

pub fn play_nearest(g: &Game) -> String {
    let Ok(me_e) = crate::game::player_ped(g) else { return tr("no player").into() };
    let Some(at) = crate::game::world_position(me_e) else { return tr("no player").into() };
    let mut near: Vec<(f32, u64)> = crate::people::peds_near(g, me_e, at, 10.0).into_iter().filter_map(|e| crate::game::world_position(e).map(|q| ((q[0] - at[0]).hypot(q[1] - at[1]), e))).collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    play_from(g, near.into_iter().map(|x| x.1).collect(), tr("nobody within 10 m"))
}

pub fn play_from(g: &Game, near: Vec<u64>, none: &str) -> String {
    let base = g.base;
    let r = crate::scriptthread::call(move || {
        let me = native(PLAYER_PED_ID, &[]).map(|r| [r[0], r[1]])?;
        if let Some(why) = busy(me) {
            return Some(Err(why.to_string()));
        }
        let p = near.into_iter().map(|e| crate::scriptthread::handle_of(base, e)).find(|&p| {
            p[0] != 0 && yes(DOES_ENTITY_EXIST, &p) && !yes(IS_PED_DEAD_OR_DYING, &[p[0], p[1], 1]) && yes(IS_PED_HUMAN, &p) && !story_character(p)
        })?;
        Some(if become_ped(me, p) { Ok(me) } else { Err(tr("the game did not switch").to_string()) })
    })
    .flatten();
    match r {
        Some(Ok(me)) => {
            ORIGINAL.lock().unwrap().get_or_insert(me);
            log!("swap: playing as a nearby person");
            tr("you are them now (Back to yourself to return)").into()
        }
        Some(Err(e)) => e,
        None => none.into(),
    }
}

pub fn play_as(g: &Game, key: u64, name: &str) -> String {
    if ORIGINAL.lock().unwrap().is_some() {
        return tr("go back to yourself first").into();
    }
    play_spawned(g, name, |g| crate::people::spawn_story(g, key))
}

pub fn play_animal(g: &Game, key: u64, name: &str) -> String {
    if is_borrowed() {
        let r = back_to_me();
        if is_borrowed() {
            return r;
        }
    }
    play_spawned(g, name, |g| {
        crate::people::spawn_beside(g, key).inspect(|&p| {
            crate::scriptthread::call(move || native(SET_ENTITY_INVINCIBLE, &[p[0], p[1], 1]));
        })
    })
}

fn play_spawned(g: &Game, name: &str, spawn: impl FnOnce(&Game) -> Result<[u64; 2], String>) -> String {
    let why = crate::scriptthread::call(|| native(PLAYER_PED_ID, &[]).and_then(|r| busy([r[0], r[1]]))).flatten();
    if let Some(why) = why {
        return why.into();
    }
    let p = match spawn(g) {
        Ok(p) => p,
        Err(e) => return format!("{name}: {e}"),
    };
    let r = crate::scriptthread::call(move || {
        let me = native(PLAYER_PED_ID, &[]).map(|r| [r[0], r[1]])?;
        if let Some(why) = busy(me) {
            return Some(Err(why));
        }
        Some(if become_ped(me, p) { Ok(me) } else { Err(tr("the game did not switch")) })
    })
    .flatten();
    match r {
        Some(Ok(me)) => {
            *ORIGINAL.lock().unwrap() = Some(me);
            *BORROWED.lock().unwrap() = Some(p);
            log!("swap: playing as {name} {p:x?}");
            tr("you are {name} now (Back to yourself to return)").replacen("{name}", name, 1)
        }
        other => {
            crate::people::delete(p);
            other.map_or("script thread not ready", |e| e.err().unwrap_or("")).into()
        }
    }
}

pub fn is_borrowed() -> bool {
    ORIGINAL.lock().unwrap().is_some()
}

pub fn not_human() -> bool {
    crate::scriptthread::call(|| native(PLAYER_PED_ID, &[]).is_some_and(|r| !yes(IS_PED_HUMAN, &[r[0], r[1]]))) == Some(true)
}

pub fn back_to_me() -> String {
    let Some(own) = *ORIGINAL.lock().unwrap() else { return tr("you are yourself").into() };
    let r = crate::scriptthread::call(move || {
        let me = native(PLAYER_PED_ID, &[]).map(|r| [r[0], r[1]])?;
        if !yes(DOES_ENTITY_EXIST, &own) {
            return Some(Err(tr("your own ped is gone")));
        }
        if let Some(why) = busy(me) {
            return Some(Err(why));
        }
        Some(if become_ped(me, own) { Ok(()) } else { Err(tr("the game did not switch")) })
    })
    .flatten();
    match r {
        Some(Ok(())) => {
            *ORIGINAL.lock().unwrap() = None;
            if let Some(b) = BORROWED.lock().unwrap().take() {
                crate::people::delete(b);
            }
            tr("back to yourself").into()
        }
        Some(Err(e)) => {
            if e == tr("your own ped is gone") {
                *ORIGINAL.lock().unwrap() = None;
                *BORROWED.lock().unwrap() = None;
            }
            e.into()
        }
        None => "script thread not ready".into(),
    }
}
