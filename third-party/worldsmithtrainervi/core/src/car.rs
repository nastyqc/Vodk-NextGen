// worldsmith by worldsmithh and the worldsmith contributors (GPL-3.0-or-later). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "worldsmith by worldsmithh": see NOTICE.md.
use crate::lang::tr;

use crate::scriptthread::{PLAYER_PED_ID, native};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

const GET_VEHICLE_PED_IS_USING: u64 = crate::gd::GET_VEHICLE_PED_IS_USING;
const SET_VEHICLE_ENGINE_ON: u64 = crate::gd::SET_VEHICLE_ENGINE_ON;
const IS_VEHICLE_ENGINE_ON: u64 = crate::gd::IS_VEHICLE_ENGINE_ON;
const SET_VEHICLE_LIGHTS: u64 = crate::gd::SET_VEHICLE_LIGHTS;
const SET_VEHICLE_INDICATOR_LIGHTS: u64 = crate::gd::SET_VEHICLE_INDICATOR_LIGHTS;
const SET_VEHICLE_DOOR_OPEN: u64 = crate::gd::SET_VEHICLE_DOOR_OPEN;
const SET_VEHICLE_DOORS_SHUT: u64 = crate::gd::SET_VEHICLE_DOORS_SHUT;
const GET_VEHICLE_DOOR_ANGLE_RATIO: u64 = crate::gd::GET_VEHICLE_DOOR_ANGLE_RATIO;

pub const LIGHTS: [(&str, u64); 3] = [("game", 0), ("on", 2), ("off", 1)];
pub static LIGHT: AtomicUsize = AtomicUsize::new(0);
pub static HAZARDS: AtomicBool = AtomicBool::new(false);

fn with_car<R: Send + 'static>(f: impl FnOnce([u64; 2]) -> R + Send + 'static) -> Option<R> {
    crate::scriptthread::call(move || {
        let p = native(PLAYER_PED_ID, &[])?;
        let v = native(GET_VEHICLE_PED_IS_USING, &[p[0], p[1], 0]).filter(|r| r[0] != 0)?;
        Some(f([v[0], v[1]]))
    })
    .flatten()
}

fn no_car() -> &'static str {
    tr("get in a car first")
}

pub fn engine() -> String {
    with_car(|v| {
        let on = native(IS_VEHICLE_ENGINE_ON, &v).is_some_and(|r| r[0] & 0xff != 0);
        native(SET_VEHICLE_ENGINE_ON, &[v[0], v[1], u64::from(!on), 1, u64::from(on)]);
        if on { tr("engine off") } else { tr("engine on") }
    })
    .unwrap_or(no_car())
    .into()
}

pub fn lights_label() -> String {
    format!("{}: {}", tr("Lights"), match LIGHTS[LIGHT.load(Ordering::Relaxed) % LIGHTS.len()].0 { "game" => tr("game"), v => v })
}

pub fn lights() -> String {
    let k = (LIGHT.load(Ordering::Relaxed) + 1) % LIGHTS.len();
    match with_car(move |v| native(SET_VEHICLE_LIGHTS, &[v[0], v[1], LIGHTS[k].1])) {
        Some(_) => {
            LIGHT.store(k, Ordering::Relaxed);
            lights_label()
        }
        None => no_car().into(),
    }
}

pub fn doors() -> String {
    with_car(|v| {
        let open = (0..6).any(|d| native(GET_VEHICLE_DOOR_ANGLE_RATIO, &[v[0], v[1], d]).is_some_and(|r| f32::from_bits(r[0] as u32) > 0.1));
        if open {
            native(SET_VEHICLE_DOORS_SHUT, &[v[0], v[1], 0]);
            tr("doors shut")
        } else {
            for d in 0..6 {
                native(SET_VEHICLE_DOOR_OPEN, &[v[0], v[1], d, 0, 0]);
            }
            tr("doors open")
        }
    })
    .unwrap_or(no_car())
    .into()
}

pub fn hazards() -> String {
    let on = !HAZARDS.load(Ordering::Relaxed);
    match with_car(move |v| {
        for side in [0, 1] {
            native(SET_VEHICLE_INDICATOR_LIGHTS, &[v[0], v[1], side, u64::from(on)]);
        }
    }) {
        Some(()) => {
            HAZARDS.store(on, Ordering::Relaxed);
            format!("{} {}", tr("hazard lights"), if on { tr("on") } else { tr("off") })
        }
        None => no_car().into(),
    }
}

const SET_VEHICLE_ON_GROUND_PROPERLY: u64 = crate::gd::SET_VEHICLE_ON_GROUND_PROPERLY;
