// worldsmith by worldsmithh and the worldsmith contributors (GPL-3.0-or-later). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "worldsmith by worldsmithh": see NOTICE.md.

use crate::locate::Game;
use std::sync::Mutex;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Event {
    InventoryChanged,
    VehicleCreated,
    VehicleChanged,
    PlayerShot,
    BodyParam,
}

const SOURCES: &[(Event, u64, u64, usize, Option<u32>)] = &[
    (Event::InventoryChanged, crate::gd::INV_SUBMIT_TXN, u64::from_le_bytes(crate::gd::INV_SUBMIT_TXN_CODE), 7, None),
    (Event::VehicleCreated, crate::gd::VEHICLE_FACTORY, u64::from_le_bytes(crate::gd::VEHICLE_FACTORY_CODE), 8, None),
    (Event::VehicleChanged, crate::gd::PED_STATE_BIT_SET, u64::from_le_bytes(crate::gd::PED_STATE_BIT_SET_CODE), 5, Some(5)),
    (Event::PlayerShot, crate::gd::GUN_SHOT_PLAYER_SPREAD, u64::from_le_bytes(crate::gd::GUN_SHOT_PLAYER_SPREAD_CODE), 7, None),
    (Event::BodyParam, crate::gd::SET_FLOAT_PARAM, u64::from_le_bytes(crate::gd::SET_FLOAT_PARAM_CODE), 8, None),
];

type Listener = fn(&Game);

struct Hook {
    event: Event,
    site: u64,
    expect: u64,
    flag: u64,
}

static LISTENERS: Mutex<Vec<(Event, Listener)>> = Mutex::new(Vec::new());
static HOOKS: Mutex<Vec<Hook>> = Mutex::new(Vec::new());

#[track_caller]
pub fn on(g: &Game, event: Event, f: Listener) {
    if !crate::gd::here() {
        return ;
    }
    LISTENERS.lock().unwrap().push((event, f));
    let mut hooks = HOOKS.lock().unwrap();
    if !hooks.iter().any(|h| h.event == event) {
        if let Some(h) = install(g, event) {
            crate::log!("events: {event:?} hooked at {:#x}", h.site - g.base);
            hooks.push(h);
        }
    }
    drop(hooks);
    f(g);
}

fn install(g: &Game, event: Event) -> Option<Hook> {
    let &(_, rva, expect, cover, only) = SOURCES.iter().find(|s| s.0 == event)?;
    let site = g.base + rva;
    let mut flag = 0;
    let ok = crate::vmhook::patch_with(site, expect, |t, back| {
        flag = t + 0x80;
        let mut c = Vec::new();
        if let Some(v) = only {
            c.extend([0x81, 0xfa]);
            c.extend(v.to_le_bytes());
            c.extend([0x75, 0x07]);
        }
        let at = t + c.len() as u64;
        c.extend([0xc6, 0x05]);
        c.extend(((flag as i64 - (at as i64 + 7)) as i32).to_le_bytes());
        c.push(1);
        c.extend(&expect.to_le_bytes()[..cover]);
        c.extend([0xff, 0x25, 0, 0, 0, 0]);
        c.extend(back.to_le_bytes());
        c
    }, cover - 5);
    ok.then_some(Hook { event, site, expect, flag })
}

pub fn dispatch(g: &Game) {
    let fired: Vec<Event> = HOOKS.lock().unwrap().iter().filter(|h| unsafe { std::ptr::replace(h.flag as *mut u8, 0) } != 0).map(|h| h.event).collect();
    if fired.is_empty() {
        return;
    }
    let listeners: Vec<(Event, Listener)> = LISTENERS.lock().unwrap().clone();
    for (e, f) in listeners {
        if fired.contains(&e) {
            f(g);
        }
    }
}

pub fn remove() {
    for h in HOOKS.lock().unwrap().drain(..) {
        unsafe { crate::vmhook::store_code(h.site, h.expect) };
    }
    LISTENERS.lock().unwrap().clear();
}

#[cfg(test)]
mod tests {
    #[test]
    #[cfg_attr(gd_withheld, ignore)]
    fn sources_cover_whole_instructions() {
        for &(e, _, expect, cover, _) in super::SOURCES {
            assert!((5..=8).contains(&cover), "{e:?}");
            assert_ne!(expect, 0, "{e:?}");
        }
    }
}
