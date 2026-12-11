// worldsmith by worldsmithh and the worldsmith contributors (GPL-3.0-or-later). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "worldsmith by worldsmithh": see NOTICE.md.

use crate::lang::tr;
use crate::character::{APPLY_INVENTORY_ITEM_TO_PED, OUTFIT_TASK, RELEASE_OUTFIT};
use crate::locate::Game;
use crate::mem::read;
use crate::scriptthread::{PLAYER_PED_ID, native};
use std::sync::Mutex;

const MODEL_OUTFITS: u64 = crate::gd::MODEL_OUTFITS;
const APPEARANCE: u64 = crate::gd::APPEARANCE;
const KIT_DEF: u64 = crate::gd::KIT_DEF;
const PED_TONE: u64 = crate::gd::PED_TONE;
const TONE: u32 = 0x0e56_e910;
const BODY_PART: u32 = 0xfcef_23e3;
const REQUEST_OUTFIT_FROM_PED: u64 = crate::gd::REQUEST_OUTFIT_FROM_PED;
const REQUEST_OUTFIT_FOR_PED_FROM_KIT: u64 = crate::gd::REQUEST_OUTFIT_FOR_PED_FROM_KIT;
const GET_EQUIPPED_OUTFIT_FOR_PED: u64 = crate::gd::GET_EQUIPPED_OUTFIT_FOR_PED;
const REQUEST_OUTFIT_FROM_MODEL: u64 = crate::gd::REQUEST_OUTFIT_FROM_MODEL;
const REMOVE_OUTFIT_KIT_FROM_PED: u64 = crate::gd::REMOVE_OUTFIT_KIT_FROM_PED;
const LAST_NEAR: f32 = 10.0;
const NEAR: f32 = 3.0;

static OFF: Mutex<Vec<([u64; 2], u32, u32)>> = Mutex::new(Vec::new());

fn call(g: &Game, rva: u64, a: u64, b: u64) -> u64 {
    let f = g.base + rva;
    crate::gamethread::call(move || unsafe {
        let f: unsafe extern "system" fn(u64, u64) -> u64 = std::mem::transmute(f);
        f(a, b)
    })
    .unwrap_or(0)
}

pub(crate) fn model_of(e: u64) -> u64 {
    read::<u64>(e + crate::gd::ENTITY_MODEL_INFO).filter(|&m| crate::mem::ptr_ok(m)).and_then(|m| read::<u64>(m + crate::gd::MODEL_INFO_KEY)).unwrap_or(0)
}

fn outfits(g: &Game, model: u64) -> Vec<u32> {
    let l = call(g, MODEL_OUTFITS, model, 0);
    let (Some(n), Some(at)) = (read::<u32>(l + crate::gd::MODEL_OUTFITS_COUNT), read::<u64>(l + crate::gd::MODEL_OUTFITS_ARRAY)) else { return Vec::new() };
    (0..u64::from(n.min(256))).filter_map(|i| read::<u32>(at + i * crate::gd::MODEL_OUTFIT_SIZE)).collect()
}

fn garments(g: &Game, e: u64) -> Vec<(u32, u32)> {
    worn(g, e, false).into_iter().map(|(k, v, _)| (k, v)).collect()
}

fn worn(g: &Game, e: u64, all: bool) -> Vec<(u32, u32, u32)> {
    let base = g.base;
    let listed = listed_clothing();
    crate::gamethread::call(move || {
        let f = |rva: u64, a: u64, b: u64| unsafe { std::mem::transmute::<u64, unsafe extern "system" fn(u64, u64) -> u64>(base + rva)(a, b) };
        let comp = f(APPEARANCE, u64::from(read::<u32>(e + crate::gd::PED_ENTITY_ID)?), 0);
        if !crate::mem::ptr_ok(comp) {
            return None;
        }
        let n = read::<i32>(comp + crate::gd::APPEARANCE_WORN_COUNT)?.clamp(0, 256) as u64;
        Some(
            (0..n)
                .filter_map(|i| {
                    let chunk = read::<u64>(comp + crate::gd::APPEARANCE_WORN_CHUNKS + (i / 3) * 8).filter(|&c| crate::mem::ptr_ok(c))?;
                    let it = read::<u64>(chunk + (i % 3) * crate::gd::WORN_ENTRY_SIZE + crate::gd::WORN_ENTRY_ITEM).filter(|&c| crate::mem::ptr_ok(c))?;
                    let (kit, var) = (read::<u32>(it)?, read::<u32>(it + crate::gd::WORN_ITEM_VARIANT)?);
                    let d = f(KIT_DEF, 0, u64::from(kit));
                    let (item, tag) = (read::<u32>(d + crate::gd::KIT_DEF_ITEM)?, read::<u32>(d + crate::gd::KIT_DEF_BODY_TAG)?);
                    (all || (item != 0 && (tag != BODY_PART || listed.contains(&kit)))).then_some((kit, var, item))
                })
                .collect(),
        )
    })
    .flatten()
    .unwrap_or_default()
}

pub(crate) fn target(g: &Game, me_only: bool) -> Option<(u64, [u64; 2], bool)> {
    let me = crate::game::player_ped(g).ok()?;
    let p = crate::game::world_position(me)?;
    let near = crate::people::peds_near(g, me, p, 50.0);
    let last = *crate::people::LAST.lock().unwrap();
    let base = g.base;
    let dist = move |e: u64| crate::game::world_position(e).map_or(f32::MAX, |q| (q[0] - p[0]).hypot(q[1] - p[1]));
    let closest = near.iter().copied().filter(|&e| dist(e) < NEAR).min_by(|a, b| dist(*a).total_cmp(&dist(*b)));
    crate::scriptthread::call(move || {
        let alive = |h: [u64; 2]| native(crate::gd::IS_PED_DEAD_OR_DYING, &[h[0], h[1], 1]).is_some_and(|r| r[0] & 0xff == 0);
        if !me_only
            && let Some(l) = last
            && let Some(e) = near.iter().copied().find(|&e| crate::scriptthread::handle_of(base, e) == l && dist(e) < LAST_NEAR)
            && alive(l)
        {
            return Some((e, l, false));
        }
        if !me_only && let Some(e) = closest {
            let h = crate::scriptthread::handle_of(base, e);
            if alive(h) {
                return Some((e, h, false));
            }
        }
        let r = native(PLAYER_PED_ID, &[])?;
        Some((me, [r[0], r[1]], true))
    })
    .flatten()
}

fn label(g: &Game, e: u64, player: bool) -> String {
    if player { "you".into() } else { crate::people::name_of(g, model_of(e)) }
}

fn put_on(g: &Game, ped: [u64; 2], id: u64, flags: u64, cells: impl FnOnce(u32) -> Vec<u64> + Send + 'static) -> bool {
    let want = || crate::scriptspawn::owns(OUTFIT_TASK);
    let Some((o, thread)) = crate::scriptspawn::run_task(g, want, OUTFIT_TASK, id, cells).filter(|(o, _)| o[0] as u32 != 0) else { return false };
    crate::scriptthread::call_in(thread, want, std::time::Duration::from_secs(5), move || {
        let r = native(APPLY_INVENTORY_ITEM_TO_PED, &[ped[0], ped[1], o[0], o[1], flags]).is_some_and(|r| r[0] & 0xff != 0);
        native(RELEASE_OUTFIT, &[o[0], o[1]]);
        r
    })
    .is_some_and(|(r, _)| r)
}

pub fn next_outfit(g: &Game) -> String {
    let Some((e, ped, player)) = target(g, false) else { return tr("nobody").into() };
    if player {
        return tr("outfits: spawn a person or stand within 3 m of one (yours come from the wardrobe)").into();
    }
    let list = outfits(g, model_of(e));
    if list.len() < 2 {
        return tr("{who}: {n} outfit(s), nothing to change").replacen("{who}", &label(g, e, false), 1).replacen("{n}", &list.len().to_string(), 1);
    }
    let now = crate::scriptthread::call(move || native(GET_EQUIPPED_OUTFIT_FOR_PED, &ped).map_or(0, |r| r[0] as u32)).unwrap_or(0);
    let i = list.iter().position(|&o| o == now).map_or(0, |i| (i + 1) % list.len());
    let o = u64::from(list[i]);
    OFF.lock().unwrap().retain(|x| x.0 != ped);
    let ok = put_on(g, ped, REQUEST_OUTFIT_FROM_PED, 0, move |t| vec![ped[0], ped[1], o, 0, u64::from(t)]);
    let text = if ok { tr("{who}: outfit {i} of {n}") } else { tr("{who}: outfit {i} of {n} (not applied)") };
    text.replacen("{who}", &label(g, e, false), 1).replacen("{i}", &(i + 1).to_string(), 1).replacen("{n}", &list.len().to_string(), 1)
}

const COLLECTION_TASK: u64 = 0xAF22_FD63_D109_E336;
const FETCH_COLLECTION: u64 = crate::gd::FETCH_COLLECTION;
const ADD_INVENTORY_ITEM_TO_PED: u64 = crate::gd::ADD_INVENTORY_ITEM_TO_PED;
const GET_HANDLE_OF_PERSCHAR_OUTFIT: u64 = crate::gd::GET_HANDLE_OF_PERSCHAR_OUTFIT;
const GET_ACTIVE_PERSCHAR_OUTFIT_HASH: u64 = crate::gd::GET_ACTIVE_PERSCHAR_OUTFIT_HASH;

fn wear_collection(g: &Game, ped: [u64; 2], c: u32) -> bool {
    let want = || crate::scriptspawn::owns(COLLECTION_TASK);
    let c = u64::from(c);
    crate::scriptspawn::run_task(g, want, COLLECTION_TASK, FETCH_COLLECTION, move |t| vec![c, 0, u64::from(t)]).is_some()
        && crate::scriptspawn::run_task(g, want, COLLECTION_TASK, ADD_INVENTORY_ITEM_TO_PED, move |t| vec![ped[0], ped[1], c, 0, u64::from(t)]).is_some()
}

const REQUEST_COLLECTION: u64 = crate::gd::REQUEST_COLLECTION;
const COPY_PED_OUTFIT_TO_COLLECTION: u64 = crate::gd::COPY_PED_OUTFIT_TO_COLLECTION;
const RELEASE_COLLECTION: u64 = crate::gd::RELEASE_COLLECTION;

static NOW: Mutex<(u64, usize)> = Mutex::new((0, 0));
static BEFORE: Mutex<Option<(u64, u32)>> = Mutex::new(None);

pub fn my_outfits(g: &Game) -> Vec<(u64, String)> {
    let Ok(me) = crate::game::player_ped(g) else { return Vec::new() };
    let m = model_of(me);
    if NOW.lock().unwrap().0 != m {
        *NOW.lock().unwrap() = (m, 0);
    }
    std::iter::once((0, crate::lang::tr("What you wore before").to_string()))
        .chain(outfits(g, m).into_iter().enumerate().map(|(i, o)| (u64::from(o), format!("{} {}", crate::lang::tr("Outfit"), i + 1))))
        .collect()
}

pub fn step_mine(g: &Game, d: isize) -> String {
    let Ok(me) = crate::game::player_ped(g) else { return tr("no player").into() };
    let m = model_of(me);
    let n = outfits(g, m).len();
    if n == 0 {
        return tr("no such outfit").into();
    }
    let (nm, k) = *NOW.lock().unwrap();
    let at = if nm == m && k > 0 { k as isize - 1 } else if d > 0 { -1 } else { n as isize };
    wear_mine(g, (at + d).rem_euclid(n as isize) as usize + 1)
}

pub fn is_now(k: usize) -> bool {
    k > 0 && NOW.lock().unwrap().1 == k
}

pub fn wear_mine(g: &Game, k: usize) -> String {
    let Some((e, ped, _)) = target(g, true) else { return tr("no player").into() };
    let m = model_of(e);
    let old = BEFORE.lock().unwrap().take_if(|b| b.0 != m);
    if let Some((_, c)) = old {
        release_collection(c);
    }
    if k == 0 {
        let Some((_, c)) = BEFORE.lock().unwrap().take() else { return tr("nothing to put back: nothing changed here yet").into() };
        let ok = wear_collection(g, ped, c);
        release_collection(c);
        *NOW.lock().unwrap() = (m, 0);
        return if ok { tr("back in what you wore before").into() } else { tr("could not put it back").into() };
    }
    let list = outfits(g, m);
    let Some(&o) = list.get(k - 1) else { return tr("no such outfit").into() };
    keep_before(ped, m);
    let ok = put_on(g, ped, REQUEST_OUTFIT_FROM_PED, 0, move |t| vec![ped[0], ped[1], u64::from(o), 0, u64::from(t)]);
    if ok {
        *NOW.lock().unwrap() = (m, k);
    }
    format!("{} {k}/{}{}", tr("Outfit"), list.len(), if ok { String::new() } else { format!(" ({})", tr("not put on")) })
}

const INSERT_COLLECTION_ITEM: u64 = crate::gd::INSERT_COLLECTION_ITEM;

pub fn put_item(g: &Game, ped: [u64; 2], kit: u32, var: u32) -> Result<(), &'static str> {
    let c = crate::scriptthread::call(move || {
        let c = native(REQUEST_COLLECTION, &[])?[0] as u32;
        if c & 0xffff == 0xffff {
            return Some(Err(tr("no free outfit collection")));
        }
        native(COPY_PED_OUTFIT_TO_COLLECTION, &[ped[0], ped[1], u64::from(c)]);
        let ok = native(INSERT_COLLECTION_ITEM, &[u64::from(c), u64::from(kit) | u64::from(var) << 32]).is_some_and(|r| r[0] & 0xff != 0);
        if !ok {
            native(RELEASE_COLLECTION, &[u64::from(c)]);
            return Some(Err(tr("the game does not know this piece now (its wardrobe is not loaded)")));
        }
        Some(Ok(c))
    })
    .flatten()
    .ok_or(tr("no script thread"))??;
    let ok = wear_collection(g, ped, c);
    release_collection(c);
    if ok { Ok(()) } else { Err(tr("the game refused it")) }
}

fn slot_of(g: &Game, kit: u32) -> u32 {
    let base = g.base;
    crate::gamethread::call(move || {
        let d = unsafe { std::mem::transmute::<u64, unsafe extern "system" fn(u64, u64) -> u64>(base + KIT_DEF)(0, u64::from(kit)) };
        if crate::mem::ptr_ok(d) { read::<u32>(d + crate::gd::KIT_DEF_SLOT) } else { None }
    })
    .flatten()
    .unwrap_or(0)
}

const BASE_VARIANT: u32 = 0x44e2_1c90;
static WARDROBES: Mutex<Vec<(u64, [u64; 2])>> = Mutex::new(Vec::new());
pub const WARDROBES_MAX: usize = 6;

pub fn items(look: bool) -> &'static [(u32, &'static str, &'static str, &'static str, u64)] {
    static L: [std::sync::OnceLock<Vec<(u32, &'static str, &'static str, &'static str, u64)>>; 2] = [std::sync::OnceLock::new(), std::sync::OnceLock::new()];
    L[usize::from(look)].get_or_init(|| {
        let text: &'static str = crate::props::data_text(if look { "appearance.txt" } else { "wardrobe.txt" }).unwrap_or_default().leak();
        text.lines()
            .filter_map(|l| {
                let mut w = l.split('\t');
                let kit = u32::from_str_radix(w.next()?, 16).ok()?;
                let (cat, sub, fits) = (w.next()?, w.next()?, w.next()?);
                Some((kit, cat, sub, fits, u64::from_str_radix(w.next()?, 16).unwrap_or(0)))
            })
            .collect()
    })
}

fn listed_clothing() -> &'static std::collections::HashSet<u32> {
    static S: std::sync::OnceLock<std::collections::HashSet<u32>> = std::sync::OnceLock::new();
    S.get_or_init(|| items(false).iter().map(|x| x.0).collect())
}

fn owner_of(kit: u32) -> u64 {
    [false, true].iter().flat_map(|&l| items(l)).find(|x| x.0 == kit).map_or(0, |x| x.4)
}

static WORN: Mutex<Vec<u32>> = Mutex::new(Vec::new());

pub fn is_worn(kit: u32) -> bool {
    WORN.lock().unwrap().contains(&kit)
}

pub fn note_worn(g: &Game) -> Option<&'static str> {
    let (e, _, _) = target(g, true)?;
    let all = worn(g, e, true);
    *WORN.lock().unwrap() = all.iter().map(|x| x.0).collect();
    let slots = parts(g, e).1;
    *SLOTS.lock().unwrap() = slots.iter().map(|x| x.2).collect();
    let m = model_of(e);
    let cover = all.iter().filter(|x| x.2 != 0).count() as u32;
    let mut sk = SKIN.lock().unwrap();
    if sk.0 != m {
        *sk = (m, load_skin(m));
    }
    let mut changed = false;
    for x in all.iter().filter(|x| (x.2 == 0 || x.2 == LOWER_ITEM) && owner_of(x.0) == 0 && !items(false).iter().chain(items(true)).any(|i| i.0 == x.0)) {
        let slot = slots.iter().find(|p| p.0 == x.0).map_or(0, |p| p.2);
        match sk.1.iter_mut().find(|s| s.2 == slot) {
            Some(s) if s.3 < cover || (s.0, s.1, s.3) == (x.0, x.1, cover) => {}
            Some(s) => {
                *s = (x.0, x.1, slot, cover);
                changed = true;
            }
            None => {
                sk.1.push((x.0, x.1, slot, cover));
                changed = true;
            }
        }
    }
    if changed && let Some(p) = crate::log::beside(&format!("skin-{m:016x}.txt")) {
        let _ = std::fs::write(p, sk.1.iter().map(|s| format!("{:08x} {:08x} {:08x} {:x}
", s.0, s.1, s.2, s.3)).collect::<String>());
    }
    drop(sk);
    if !grown(g, e) {
        return None;
    }
    Some(match parts(g, e).0 {
        FEMALE_UPPER => "w",
        MALE_UPPER => "m",
        _ => "wm",
    })
}

pub(crate) fn grown(g: &Game, e: u64) -> bool {
    crate::people::adult(g, model_of(e)) || crate::scriptthread::call(crate::character::lead).flatten().is_some()
}

fn hold_wardrobe(g: &Game, model: u64) -> Result<(), &'static str> {
    if WARDROBES.lock().unwrap().iter().any(|x| x.0 == model) {
        return Ok(());
    }
    if WARDROBES.lock().unwrap().len() >= WARDROBES_MAX {
        let worn: Vec<u64> = WORN.lock().unwrap().iter().map(|&k| owner_of(k)).collect();
        let mut w = WARDROBES.lock().unwrap();
        let Some(i) = w.iter().position(|x| !worn.contains(&x.0)) else { return Err(tr("too many wardrobes held: take a piece off first")) };
        let (_, o) = w.remove(i);
        drop(w);
        release_all(vec![o]);
    }
    let Some(&o) = outfits(g, model).first() else { return Err(tr("its wardrobe was not found")) };
    let want = || crate::scriptspawn::owns(OUTFIT_TASK);
    let (h, _) = crate::scriptspawn::run_task(g, want, OUTFIT_TASK, REQUEST_OUTFIT_FROM_MODEL, move |t| vec![model, u64::from(o), 0, u64::from(t)])
        .filter(|(h, _)| h[0] as u32 != 0)
        .ok_or(tr("the item's wardrobe did not load"))?;
    WARDROBES.lock().unwrap().push((model, h));
    Ok(())
}

pub fn toggle_item(g: &Game, kit: u32) -> String {
    toggle_variant(g, kit, BASE_VARIANT)
}

pub fn worn_pieces(g: &Game) -> Vec<(u64, String)> {
    let Some(fits) = note_worn(g) else { return Vec::new() };
    let Some((e, _, _)) = target(g, true) else { return Vec::new() };
    let cloth = garments(g, e);
    let all = items(false);
    worn(g, e, true)
        .into_iter()
        .filter(|x| x.2 != 0 && (cloth.iter().any(|c| c.0 == x.0) || all.iter().any(|i| i.0 == x.0)))
        .map(|(kit, var, _)| {
            let label = all.iter().find(|x| x.0 == kit).and_then(|x| {
                let n = all.iter().filter(|y| y.1 == x.1 && y.2 == x.2 && y.3.chars().any(|c| fits.contains(c))).position(|y| y.0 == kit)?;
                Some(format!("{} {}", tr(x.2), n + 1))
            });
            (u64::from(kit) | u64::from(var) << 32, label.unwrap_or_else(|| format!("{} {kit:08x}", tr("Piece"))))
        })
        .collect()
}

pub fn toggle_variant(g: &Game, kit: u32, var: u32) -> String {
    let Some((e, ped, _)) = target(g, true) else { return tr("no player").into() };
    if !grown(g, e) {
        return tr("Not available for this character").into();
    }
    keep_before(ped, model_of(e));
    let before: Vec<(u32, u32)> = worn(g, e, true).into_iter().map(|x| (x.0, x.1)).collect();
    if before.iter().any(|x| x.0 == kit) {
        let back = {
            let mut d = DROPPED.lock().unwrap();
            d.iter().position(|x| x.0 == kit).map(|i| d.remove(i).1).unwrap_or_default()
        };
        let r = if back.is_empty() { Err("") } else { change(g, ped, &[kit], &back) };
        let r = r.or_else(|_| {
            take_off(ped, kit);
            Ok::<(), &'static str>(())
        });
        crate::nap(std::time::Duration::from_millis(300));
        note_worn(g);
        mend_skin(g, ped);
        return match r { Ok(()) => tr("Taken off").into(), Err(e) => format!("{}: {e}", tr("Not taken off")) };
    }
    let mut slot = slot_of(g, kit);
    let owner = owner_of(kit);
    if slot == 0 && owner != 0 {
        if let Err(e) = hold_wardrobe(g, owner) {
            return format!("{}: {e}", tr("Not put on"));
        }
        slot = slot_of(g, kit);
    }
    if slot == 0 {
        return format!("{}: {}", tr("Not put on"), tr("its wardrobe is not known"));
    }
    let same: Vec<u32> = parts(g, e).1.iter().filter(|p| p.2 == slot && p.0 != kit).map(|p| p.0).collect();
    let mut r = change(g, ped, &same, &[(kit, var)]);
    crate::nap(std::time::Duration::from_millis(300));
    note_worn(g);
    if r.is_ok() && !is_worn(kit) {
        r = Err(tr("the game refused it"));
    }
    mend_skin(g, ped);
    if r.is_ok() {
        let now = WORN.lock().unwrap().clone();
        let lost: Vec<(u32, u32)> = before.into_iter().filter(|x| !now.contains(&x.0)).collect();
        let mut d = DROPPED.lock().unwrap();
        d.retain(|x| x.0 != kit);
        d.push((kit, lost));
    }
    match r {
        Ok(()) => tr("Put on").into(),
        Err(e) => format!("{}: {e}", tr("Not put on")),
    }
}

static SKIN: Mutex<(u64, Vec<(u32, u32, u32, u32)>)> = Mutex::new((0, Vec::new()));

fn load_skin(m: u64) -> Vec<(u32, u32, u32, u32)> {
    let t = crate::log::beside(&format!("skin-{m:016x}.txt")).and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    t.lines()
        .filter_map(|l| {
            let mut w = l.split(' ');
            let mut h = || u32::from_str_radix(w.next()?, 16).ok();
            Some((h()?, h()?, h()?, h()?))
        })
        .collect()
}
static SLOTS: Mutex<Vec<u32>> = Mutex::new(Vec::new());

fn mend_skin(g: &Game, ped: [u64; 2]) {
    let now = SLOTS.lock().unwrap().clone();
    let gone: Vec<(u32, u32)> = SKIN.lock().unwrap().1.iter().filter(|s| s.2 != 0 && !now.contains(&s.2)).map(|s| (s.0, s.1)).collect();
    if !gone.is_empty() {
        crate::log!("outfit: {} skin layers back on: {gone:08x?}", gone.len());
        let _ = change(g, ped, &[], &gone);
        crate::nap(std::time::Duration::from_millis(300));
        note_worn(g);
    }
}

static DROPPED: Mutex<Vec<(u32, Vec<(u32, u32)>)>> = Mutex::new(Vec::new());
const REMOVE_COLLECTION_ITEM: u64 = crate::gd::REMOVE_COLLECTION_ITEM;

fn change(g: &Game, ped: [u64; 2], off: &[u32], on: &[(u32, u32)]) -> Result<(), &'static str> {
    let (off, on) = (off.to_vec(), on.to_vec());
    let c = crate::scriptthread::call(move || {
        let c = native(REQUEST_COLLECTION, &[])?[0] as u32;
        if c & 0xffff == 0xffff {
            return None;
        }
        native(COPY_PED_OUTFIT_TO_COLLECTION, &[ped[0], ped[1], u64::from(c)]);
        for k in off {
            native(REMOVE_COLLECTION_ITEM, &[u64::from(c), u64::from(k)]);
        }
        for (k, v) in on {
            native(INSERT_COLLECTION_ITEM, &[u64::from(c), u64::from(k) | u64::from(v) << 32]);
        }
        Some(c)
    })
    .flatten()
    .ok_or(tr("no free outfit collection"))?;
    let ok = wear_collection(g, ped, c);
    release_collection(c);
    if ok { Ok(()) } else { Err(tr("the game refused it")) }
}

pub fn wear_kits_dev(g: &Game, kits: &[(u32, u32)]) -> String {
    let Some((_, ped, _)) = target(g, true) else { return "no player".into() };
    format!("{:?}", change(g, ped, &[], kits))
}

pub fn put_item_dev(g: &Game, kit: u32, var: u32) -> String {
    let Some((_, ped, _)) = target(g, true) else { return "no player".into() };
    format!("{kit:08x}: {:?}", put_item(g, ped, kit, var))
}

fn keep_before(ped: [u64; 2], m: u64) {
    if let Some((_, c)) = BEFORE.lock().unwrap().take_if(|b| b.0 != m) {
        release_collection(c);
    }
    if BEFORE.lock().unwrap().is_none() {
        let c = crate::scriptthread::call(move || {
            let c = native(REQUEST_COLLECTION, &[])?[0] as u32;
            (c & 0xffff != 0xffff && native(COPY_PED_OUTFIT_TO_COLLECTION, &[ped[0], ped[1], u64::from(c)]).is_some()).then_some(c)
        })
        .flatten();
        *BEFORE.lock().unwrap() = c.map(|c| (m, c));
    }
}

pub fn forget() {
    if let Some((_, c)) = BEFORE.lock().unwrap().take() {
        release_collection(c);
    }
    if let Some((_, c)) = INVISIBLE.lock().unwrap().take() {
        release_collection(c);
    }
    let held: Vec<[u64; 2]> = WARDROBES.lock().unwrap().drain(..).map(|x| x.1).collect();
    if !held.is_empty() {
        release_all(held);
    }
}

fn release_collection(c: u32) {
    crate::scriptthread::call(move || native(RELEASE_COLLECTION, &[u64::from(c)]));
}

pub fn wear_coll_dev(g: &Game, c: u32) -> String {
    let Some((_, ped, _)) = target(g, true) else { return "no player".into() };
    format!("collection {c:x}: {}", wear_collection(g, ped, c))
}

pub fn wear_mine_dev(g: &Game, n: usize, flags: u64) -> String {
    let Some((e, ped, _)) = target(g, true) else { return "no player".into() };
    let list = outfits(g, model_of(e));
    let Some(&o) = list.get(n) else { return format!("{} outfits", list.len()) };
    let ok = put_on(g, ped, REQUEST_OUTFIT_FROM_PED, flags, move |t| vec![ped[0], ped[1], u64::from(o), 0, u64::from(t)]);
    format!("outfit {n}/{} {o:08x}: {ok}", list.len())
}

pub fn wear_outfit(g: &Game, ped: [u64; 2], model: u64, nth: usize) {
    let list = outfits(g, model);
    if nth == 0 || list.len() < 2 {
        return;
    }
    let o = u64::from(list[nth % list.len()]);
    put_on(g, ped, REQUEST_OUTFIT_FROM_PED, 0, move |t| vec![ped[0], ped[1], o, 0, u64::from(t)]);
}

pub fn remove_piece(g: &Game) -> String {
    let Some((e, ped, player)) = target(g, false) else { return tr("nobody").into() };
    if player {
        return nobody().into();
    }
    let who = label(g, e, false);
    if !crate::people::adult(g, model_of(e)) {
        return format!("{who}: {}", tr("not for this model"));
    }
    let worn = garments(g, e);
    let Some(&(kit, var)) = worn.last() else { return format!("{who}: {}", tr("no clothes left")) };
    let skin = skin_layers(g, e);
    take_off(ped, kit);
    crate::nap(std::time::Duration::from_millis(300));
    refill(g, e, ped, &skin);
    OFF.lock().unwrap().push((ped, kit, var));
    format!("{who}: {}", tr("{n} pieces left").replacen("{n}", &(worn.len() - 1).to_string(), 1))
}

fn nobody() -> &'static str {
    tr("clothes: spawn a person or stand within 3 m of one")
}

fn take_off(ped: [u64; 2], kit: u32) {
    crate::scriptthread::call(move || native(REMOVE_OUTFIT_KIT_FROM_PED, &[ped[0], ped[1], u64::from(kit)]));
}

fn dress(g: &Game, ped: [u64; 2], kits: &[(u32, u32)]) -> usize {
    kits.iter().rev().filter(|&&(kit, var)| put_on(g, ped, REQUEST_OUTFIT_FOR_PED_FROM_KIT, 1, move |t| vec![ped[0], ped[1], u64::from(kit), u64::from(var), 0, u64::from(t)])).count()
}

pub fn put_back(g: &Game) -> String {
    let Some((e, ped, player)) = target(g, false) else { return tr("nobody").into() };
    if player {
        return nobody().into();
    }
    let mine: Vec<(u32, u32)> = {
        let mut off = OFF.lock().unwrap();
        let (mine, rest): (Vec<_>, Vec<_>) = off.drain(..).partition(|x| x.0 == ped);
        *off = rest;
        mine.into_iter().map(|x| (x.1, x.2)).collect()
    };
    let n = dress(g, ped, &mine);
    format!("{}: {}", label(g, e, false), tr("{n}/{total} pieces back on").replacen("{n}", &n.to_string(), 1).replacen("{total}", &mine.len().to_string(), 1))
}

fn my_file() -> Option<std::path::PathBuf> {
    let m = PLAYER_MODEL.load(std::sync::atomic::Ordering::Relaxed);
    crate::log::beside(&format!("clothes-off-{m:016x}.txt"))
}

static PLAYER_MODEL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn note_player(g: &Game) {
    let Ok(me) = crate::game::player_ped(g) else { return };
    let m = model_of(me);
    if m != 0 {
        PLAYER_MODEL.store(m, std::sync::atomic::Ordering::Relaxed);
    }
}

fn pre_file() -> Option<std::path::PathBuf> {
    let m = PLAYER_MODEL.load(std::sync::atomic::Ordering::Relaxed);
    crate::log::beside(&format!("clothes-pre-{m:016x}.txt"))
}

pub fn active() -> bool {
    my_file().is_some_and(|p| p.exists())
}

fn my_off() -> Vec<(u32, u32)> {
    let t = my_file().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    t.lines().filter_map(|l| l.split_once(' ').and_then(|(a, b)| Some((u32::from_str_radix(a, 16).ok()?, u32::from_str_radix(b, 16).ok()?)))).collect()
}

pub fn undress(g: &Game, e: u64, ped: [u64; 2]) -> usize {
    if !crate::people::adult(g, model_of(e)) {
        return 0;
    }
    let worn = garments(g, e);
    let skin = skin_layers(g, e);
    let kits: Vec<u32> = worn.iter().rev().map(|x| x.0).collect();
    crate::scriptthread::call(move || kits.iter().for_each(|&k| {
        native(REMOVE_OUTFIT_KIT_FROM_PED, &[ped[0], ped[1], u64::from(k)]);
    }));
    OFF.lock().unwrap().extend(worn.iter().rev().map(|&(kit, var)| (ped, kit, var)));
    crate::nap(std::time::Duration::from_millis(300));
    refill(g, e, ped, &skin);
    add_detail(g, e, ped);
    worn.len()
}

pub fn dress_back(g: &Game, ped: [u64; 2]) -> usize {
    let mine: Vec<(u32, u32)> = {
        let mut all = OFF.lock().unwrap();
        let (mine, rest): (Vec<_>, Vec<_>) = all.drain(..).partition(|x| x.0 == ped);
        *all = rest;
        mine.into_iter().map(|x| (x.1, x.2)).collect()
    };
    JOBS.lock().unwrap().retain(|j| j.0 != ped);
    remove_detail(ped);
    dress(g, ped, &mine)
}

pub fn dress_default(g: &Game, ped: [u64; 2], model: u64) {
    let now = crate::scriptthread::call(move || native(GET_EQUIPPED_OUTFIT_FOR_PED, &ped).map_or(0, |r| r[0] as u32)).unwrap_or(0);
    if let Some(&o) = outfits(g, model).first().filter(|_| now == 0) {
        put_on(g, ped, REQUEST_OUTFIT_FROM_PED, 0, move |t| vec![ped[0], ped[1], u64::from(o), 0, u64::from(t)]);
    }
}

pub fn equipped(ped: [u64; 2]) -> u32 {
    crate::scriptthread::call(move || native(GET_EQUIPPED_OUTFIT_FOR_PED, &ped).map_or(0, |r| r[0] as u32)).unwrap_or(0)
}

pub fn wear_hash(g: &Game, ped: [u64; 2], o: u32) -> bool {
    o != 0 && put_on(g, ped, REQUEST_OUTFIT_FROM_PED, 0, move |t| vec![ped[0], ped[1], u64::from(o), 0, u64::from(t)])
}

fn entity_of(g: &Game, h: [u64; 2]) -> Option<u64> {
    let me = crate::game::player_ped(g).ok()?;
    let near = crate::people::peds_near(g, me, crate::game::world_position(me)?, 100.0);
    let base = g.base;
    crate::scriptthread::call(move || near.into_iter().find(|&e| crate::scriptthread::handle_of(base, e) == h)).flatten()
}

pub fn toggle(g: &Game) -> String {
    let Some((e, ped, _)) = target(g, true) else { return tr("no player").into() };
    note_player(g);
    note_worn(g);
    if active() {
        let off = my_off();
        remove_detail(ped);
        let pre: Vec<u32> = pre_file().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default().split_whitespace().filter_map(|x| u32::from_str_radix(x, 16).ok()).collect();
        let extra: Vec<u32> = if pre.is_empty() { Vec::new() } else { skin_layers(g, e).into_iter().map(|x| x.0).filter(|k| !pre.contains(k)).collect() };
        let n = if change(g, ped, &extra, &off).is_ok() { off.len() } else { dress(g, ped, &off) };
        if let Some(p) = pre_file() {
            let _ = std::fs::remove_file(p);
        }
        if let Some(p) = my_file() {
            let _ = std::fs::remove_file(p);
        }
        return tr("your clothes: {n}/{total} pieces back on").replacen("{n}", &n.to_string(), 1).replacen("{total}", &off.len().to_string(), 1);
    }
    note_worn(g);
    if let Some(p) = pre_file() {
        let _ = std::fs::write(p, worn(g, e, true).iter().map(|x| format!("{:08x} ", x.0)).collect::<String>());
    }
    let worn = strip_me(g, e, ped);
    note_worn(g);
    mend_skin(g, ped);
    add_detail(g, e, ped);
    if let Some(p) = my_file() {
        let _ = std::fs::write(p, worn.iter().map(|(k, v)| format!("{k:08x} {v:08x}
")).collect::<String>());
    }
    crate::log!("outfit: {} pieces off you {worn:08x?}", worn.len());
    format!("{}: {} {}", tr("your clothes"), worn.len(), tr("pieces off"))
}

fn strip_me(g: &Game, e: u64, ped: [u64; 2]) -> Vec<(u32, u32)> {
    let skin = skin_layers(g, e);
    let mut off: Vec<(u32, u32)> = Vec::new();
    for pass in 0..2 {
        let worn = garments(g, e);
        if worn.is_empty() {
            break;
        }
        if pass == 1 {
            crate::log!("outfit: still on you after the first pass: {worn:08x?}");
        }
        let kits: Vec<u32> = worn.iter().map(|x| x.0).collect();
        if change(g, ped, &kits, &[]).is_err() {
            crate::scriptthread::call(move || kits.iter().rev().for_each(|&k| {
                native(REMOVE_OUTFIT_KIT_FROM_PED, &[ped[0], ped[1], u64::from(k)]);
            }));
        }
        off.extend(worn.into_iter().filter(|w| !off.contains(w)).collect::<Vec<_>>());
        if !crate::nap(std::time::Duration::from_millis(600)) {
            break;
        }
    }
    let left: Vec<(u32, u32, u32)> = worn(g, e, true).into_iter().filter(|x| x.2 != 0).collect();
    let left_g = garments(g, e);
    if !left_g.is_empty() {
        crate::log!("outfit: garments still on you after two passes: {left_g:08x?}");
    }
    crate::log!("outfit: kits with an item left on you (body parts): {left:08x?}");
    refill(g, e, ped, &skin);
    off
}

fn skin_layers(g: &Game, e: u64) -> Vec<(u32, u32, u32)> {
    let cloth = garments(g, e);
    parts(g, e).1.into_iter().filter(|p| !cloth.iter().any(|c| c.0 == p.0)).map(|p| (p.0, p.1, p.2)).collect()
}

fn refill(g: &Game, e: u64, ped: [u64; 2], before: &[(u32, u32, u32)]) {
    let now: Vec<u32> = parts(g, e).1.iter().map(|p| p.2).collect();
    let off: Vec<u32> = OFF_SKIN.lock().unwrap().iter().map(|o| o.0).collect();
    let gone: Vec<(u32, u32)> = before.iter().filter(|b| b.2 != 0 && !now.contains(&b.2) && !off.contains(&b.0)).map(|b| (b.0, b.1)).collect();
    if !gone.is_empty() {
        crate::log!("outfit: {} skin layers back after undressing: {gone:08x?}", gone.len());
        let _ = change(g, ped, &[], &gone);
    }
}

pub fn undress_again(g: &Game) {
    let Some((e, ped, _)) = target(g, true) else { return };
    let worn = strip_me(g, e, ped);
    crate::log!("outfit: {} pieces off you again after the game dressed you", worn.len());
}

static GUARDS_BARE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn guards_bare() -> bool {
    GUARDS_BARE.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn toggle_guards(g: &Game) -> String {
    let bare = !GUARDS_BARE.fetch_xor(true, std::sync::atomic::Ordering::Relaxed);
    let mut n = 0;
    for h in crate::people::guards() {
        if bare {
            n += entity_of(g, h).map_or(0, |e| undress(g, e, h));
        } else {
            n += dress_back(g, h);
        }
    }
    (if bare { tr("bodyguards: {n} pieces off") } else { tr("bodyguards: {n} pieces back on") }).replacen("{n}", &n.to_string(), 1)
}

pub fn new_guard(g: &Game, h: [u64; 2]) {
    if guards_bare() && let Some(e) = entity_of(g, h) {
        undress(g, e, h);
    }
}

pub fn worn_dump(g: &Game, me: bool) -> String {
    let Some((e, _, player)) = target(g, me) else { return "nobody".into() };
    let l = worn(g, e, true);
    format!("{} ({:016x}): {} kits: {}", label(g, e, player), model_of(e), l.len(), l.iter().map(|(k, v, i)| format!("{k:08x}:{v:08x}:{i:08x}")).collect::<Vec<_>>().join(" "))
}

pub fn wear_near(g: &Game, kit: u32, var: u32, flags: u64) -> String {
    let Some((_, ped, player)) = target(g, false) else { return tr("nobody near").into() };
    if player {
        return tr("nearest is the player: use wear").into();
    }
    let ok = put_on(g, ped, REQUEST_OUTFIT_FOR_PED_FROM_KIT, flags, move |t| vec![ped[0], ped[1], u64::from(kit), u64::from(var), 0, u64::from(t)]);
    format!("{} on (flags {flags})", u8::from(ok))
}

pub fn near(g: &Game, what: &str, kit: u32) -> String {
    let Some((e, ped, false)) = target(g, false) else { return tr("nobody near").into() };
    match what {
        "undress" => format!("{} off, detail {:08x?}", undress(g, e, ped), ADDED.lock().unwrap().iter().filter(|x| x.0 == ped).map(|x| x.1).collect::<Vec<_>>()),
        "dress" => format!("{} back on", dress_back(g, ped)),
        _ => {
            take_off(ped, kit);
            "ok".into()
        }
    }
}

pub fn guard_entities(g: &Game) -> String {
    crate::people::guards().iter().map(|&h| entity_of(g, h).map_or("?".into(), |e| format!("{e:x} tone {:08x} {} kits", tone(g, e), worn(g, e, true).len()))).collect::<Vec<_>>().join("; ")
}

pub fn reown(g: &Game, i: usize, flags: u64) -> String {
    let Some(&h) = crate::people::guards().get(i) else { return tr("no such guard").into() };
    let Some(e) = entity_of(g, h) else { return tr("guard not near").into() };
    let list = outfits(g, model_of(e));
    crate::log!("outfit: guard {i} equipped {:08x}, model outfits {list:08x?}", equipped(h));
    let o = list.first().copied().unwrap_or(0);
    let ok = o != 0 && put_on(g, h, REQUEST_OUTFIT_FROM_PED, flags, move |t| vec![h[0], h[1], u64::from(o), 0, u64::from(t)]);
    format!("guard {i}: outfit {o:08x} flags {flags}: {ok}")
}

pub fn plain_guard(i: usize) -> String {
    let Some(&h) = crate::people::guards().get(i) else { return tr("no such guard").into() };
    let mut all = ADDED.lock().unwrap();
    let mine: Vec<u32> = all.iter().filter(|x| x.0 == h).map(|x| x.1).collect();
    all.retain(|x| x.0 != h);
    drop(all);
    mine.iter().for_each(|&k| take_off(h, k));
    format!("guard {i}: {:08x?} off", mine)
}

pub fn detail_guard(g: &Game, i: usize) -> String {
    let Some(&h) = crate::people::guards().get(i) else { return tr("no such guard").into() };
    let Some(e) = entity_of(g, h) else { return tr("guard not near").into() };
    add_detail(g, e, h);
    format!("guard {i}: {:08x?}", ADDED.lock().unwrap().iter().filter(|x| x.0 == h).map(|x| x.1).collect::<Vec<_>>())
}

pub fn wear_at(g: &Game, e: u64, kit: u32, var: u32, flags: u64) -> String {
    let base = g.base;
    let Some(ped) = crate::scriptthread::call(move || crate::scriptthread::handle_of(base, e)) else { return tr("no handle").into() };
    if kit == 0 {
        return "usage".into();
    }
    if flags == 0xff {
        take_off(ped, kit);
        return "off".into();
    }
    let ok = put_on(g, ped, REQUEST_OUTFIT_FOR_PED_FROM_KIT, flags, move |t| vec![ped[0], ped[1], u64::from(kit), u64::from(var), 0, u64::from(t)]);
    format!("{} on", u8::from(ok))
}

pub fn strip_at(g: &Game, e: u64, on: bool) -> String {
    let base = g.base;
    let Some(ped) = crate::scriptthread::call(move || crate::scriptthread::handle_of(base, e)) else { return tr("no handle").into() };
    if on {
        return format!("{} back on", dress_back(g, ped));
    }
    let n = undress(g, e, ped);
    format!("{n} off, detail {:08x?}", ADDED.lock().unwrap().iter().filter(|x| x.0 == ped).map(|x| x.1).collect::<Vec<_>>())
}

fn tone(g: &Game, e: u64) -> u32 {
    let base = g.base;
    crate::gamethread::call(move || {
        let comp = unsafe { std::mem::transmute::<u64, unsafe extern "system" fn(u64, u64) -> u64>(base + APPEARANCE)(u64::from(read::<u32>(e + crate::gd::PED_ENTITY_ID)?), 0) };
        if !crate::mem::ptr_ok(comp) {
            return None;
        }
        let mut out = 0u32;
        unsafe { std::mem::transmute::<u64, unsafe extern "system" fn(u64, *mut u32)>(base + PED_TONE)(comp, &mut out) };
        Some(out)
    })
    .flatten()
    .unwrap_or(0)
}

fn kit_tag(d: u64, key: u32) -> u32 {
    let (Some(at), Some(n)) = (read::<u64>(d + crate::gd::KIT_DEF_TAGS), read::<u16>(d + crate::gd::KIT_DEF_TAG_COUNT)) else { return 0 };
    (0..u64::from(n.min(16))).find(|i| read::<u32>(at + i * crate::gd::KIT_TAG_SIZE) == Some(key)).and_then(|i| read::<u64>(at + i * crate::gd::KIT_TAG_SIZE + crate::gd::KIT_TAG_VALUES)).and_then(read::<u32>).unwrap_or(0)
}

pub fn tone_dump(g: &Game, e: u64, kits: &[u32]) -> String {
    let base = g.base;
    let ks = kits.to_vec();
    let kt = crate::gamethread::call(move || ks.iter().map(|&k| {
        let d = unsafe { std::mem::transmute::<u64, unsafe extern "system" fn(u64, u64) -> u64>(base + KIT_DEF)(0, u64::from(k)) };
        (k, if d == 0 { u32::MAX } else { kit_tag(d, TONE) })
    }).collect::<Vec<_>>()).unwrap_or_default();
    format!("ped {:08x}; kits {:08x?}", tone(g, e), kt)
}

pub fn wear(g: &Game, kit: u32, var: u32) -> String {
    let Some((_, ped, _)) = target(g, true) else { return tr("no player").into() };
    format!("{} on", dress(g, ped, &[(kit, var)]))
}

static HELD: Mutex<Vec<(u64, [u64; 2])>> = Mutex::new(Vec::new());

pub fn hold_kits(g: &Game, model: u64) -> bool {
    if HELD.lock().unwrap().iter().any(|x| x.0 == model) {
        return true;
    }
    let Some(&o) = outfits(g, model).first() else { return false };
    let want = || crate::scriptspawn::owns(OUTFIT_TASK);
    let Some((h, _)) = crate::scriptspawn::run_task(g, want, OUTFIT_TASK, REQUEST_OUTFIT_FROM_MODEL, move |t| vec![model, u64::from(o), 0, u64::from(t)]).filter(|(h, _)| h[0] as u32 != 0) else { return false };
    HELD.lock().unwrap().push((model, h));
    true
}

pub fn release_kits() {
    if !crate::nap(std::time::Duration::ZERO) && let Some(t) = WORKER.lock().unwrap().take() {
        let _ = t.join();
    }
    let all: Vec<[u64; 2]> = HELD.lock().unwrap().drain(..).map(|x| x.1).collect();
    if !all.is_empty() {
        crate::scriptthread::call_in(0, || crate::scriptspawn::owns(OUTFIT_TASK), std::time::Duration::from_secs(5), move || all.iter().for_each(|o| {
            native(RELEASE_OUTFIT, &[o[0], o[1]]);
        }));
    }
}

const FEMALE_UPPER: u64 = 0x7818_9D04_8620_5147;
const MALE_UPPER: u64 = 0x84f9_e7fa_4e1f_616d;
const BODY_UPPERS: u32 = 0x3817_131d;
const DETAIL: [(u32, u32); 2] = [(0x768f_20fb, 0x560b_fb65), (0xb3ac_d627, 0x0458_b227)];
const BASE: u32 = 0x44e2_1c90;
const DETAIL_MODEL: u64 = 0x0c33_6006_df26_28f4;
type Donors = &'static [(u32, &'static [u64])];
const LOWER: [(u64, u32, Donors); 2] = [
    (FEMALE_UPPER, 0xc8bc_4e01, &[
        (0xbcd9_9747, &[0x7109_55af_aa45_4943, 0x72e5_748e_3c59_fcc6, 0x2c59_73b6_e4bb_3bc7]),
        (0x9311_440f, &[0x7109_55af_aa45_4943, 0x72e5_748e_3c59_fcc6, 0x34f5_b06d_cd02_00dc]),
        (0xa15a_e0a2, &[0x7109_55af_aa45_4943, 0x0c33_6006_df26_28f4, 0xd9db_513d_dd8d_9fab]),
        (0xc68a_aaa9, &[0x0c33_6006_df26_28f4]),
        (0xe9f4_717c, &[0x701b_45ec_e9ee_f895]),
    ]),
    (MALE_UPPER, 0x2a7a_13a4, &[
        (0xbcd9_9747, &[0xeff0_471e_cd97_c00e, 0xa254_0649_56bb_a3ab, 0xb25c_46f6_7532_7090]),
        (0x9311_440f, &[0xeff0_471e_cd97_c00e, 0x1ec7_0c86_25d4_561b, 0x4e94_7d8f_37c7_2613]),
        (0xa15a_e0a2, &[0xeff0_471e_cd97_c00e, 0x1ec7_0c86_25d4_561b, 0x0c33_6006_df26_28f4]),
        (0xe9f4_717c, &[0xeff0_471e_cd97_c00e, 0xa254_0649_56bb_a3ab, 0xaad4_3d8d_f26b_46e4]),
    ]),
];
const BUDGET: std::time::Duration = std::time::Duration::from_secs(3);
static ADDED: Mutex<Vec<([u64; 2], u32)>> = Mutex::new(Vec::new());
static LEARNT: Mutex<Vec<(u64, u32, u32)>> = Mutex::new(Vec::new());

fn parts(g: &Game, e: u64) -> (u64, Vec<(u32, u32, u32, u32)>) {
    let kits: Vec<(u32, u32)> = worn(g, e, true).into_iter().map(|x| (x.0, x.1)).collect();
    let base = g.base;
    crate::gamethread::call(move || {
        let def = |k: u32| unsafe { std::mem::transmute::<u64, unsafe extern "system" fn(u64, u64) -> u64>(base + KIT_DEF)(0, u64::from(k)) };
        let mut mesh = 0;
        let l = kits.iter().filter_map(|&(k, v)| {
            let d = def(k);
            let slot = read::<u32>(d + crate::gd::KIT_DEF_SLOT)?;
            if slot == BODY_UPPERS {
                mesh = read::<u64>(d + crate::gd::KIT_DEF_VARIANTS).filter(|&v| crate::mem::ptr_ok(v)).and_then(|v| read::<u64>(v + crate::gd::KIT_VARIANT_DRAWABLE)).unwrap_or(0);
            }
            Some((k, v, slot, kit_tag(d, TONE)))
        }).collect();
        (mesh, l)
    })
    .unwrap_or_default()
}

fn add_detail(g: &Game, e: u64, ped: [u64; 2]) {
    if !crate::people::adult(g, model_of(e)) {
        return;
    }
    let (mesh, worn) = parts(g, e);
    let has = |s: u32| worn.iter().any(|x| x.2 == s);
    if mesh == FEMALE_UPPER && hold_kits(g, DETAIL_MODEL) {
        for (kit, slot) in DETAIL {
            if !has(slot) && dress(g, ped, &[(kit, BASE)]) == 1 {
                ADDED.lock().unwrap().push((ped, kit));
            }
        }
    }
    if LOWER_ON.load(std::sync::atomic::Ordering::Relaxed)
        && let Some(&(_, slot, donors)) = LOWER.iter().find(|x| x.0 == mesh)
        && !has(slot)
    {
        queue_lower(g, ped, slot, donors);
    }
}

pub static LOWER_ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

static JOBS: Mutex<Vec<([u64; 2], u32, Donors)>> = Mutex::new(Vec::new());
static WORKER: Mutex<Option<std::thread::JoinHandle<()>>> = Mutex::new(None);

fn queue_lower(g: &Game, ped: [u64; 2], slot: u32, donors: Donors) {
    JOBS.lock().unwrap().push((ped, slot, donors));
    let mut w = WORKER.lock().unwrap();
    if w.as_ref().is_some_and(|t| !t.is_finished()) {
        return;
    }
    let g = *g;
    *w = Some(std::thread::spawn(move || {
        loop {
            let job = {
                let mut j = JOBS.lock().unwrap();
                if j.is_empty() { None } else { Some(j.remove(0)) }
            };
            let Some((ped, slot, donors)) = job else { break };
            if !crate::nap(std::time::Duration::ZERO) {
                break;
            }
            lower_detail(&g, ped, slot, donors);
        }
    }));
}

fn tags(g: &Game, e: u64) -> Option<(u32, u64, Vec<u8>)> {
    let base = g.base;
    crate::gamethread::call(move || {
        let comp = unsafe { std::mem::transmute::<u64, unsafe extern "system" fn(u64, u64) -> u64>(base + APPEARANCE)(u64::from(read::<u32>(e + crate::gd::PED_ENTITY_ID)?), 0) };
        if !crate::mem::ptr_ok(comp) {
            return None;
        }
        let (n, at) = (read::<u32>(comp + crate::gd::APPEARANCE_TAG_COUNT)?, read::<u64>(comp + crate::gd::APPEARANCE_TAG_TABLE)?);
        if n == 0 || n > 64 || !crate::mem::ptr_ok(at) {
            return None;
        }
        Some((n, at, crate::mem::read_bytes(at, n as usize * crate::gd::STATE_SET_GROUP_SIZE as usize)?))
    })
    .flatten()
}

fn tag_pairs(t: &(u32, u64, Vec<u8>)) -> Vec<(u32, u32)> {
    let u = |b: &[u8], i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
    let mut v: Vec<(u32, u32)> = t.2.chunks(crate::gd::STATE_SET_GROUP_SIZE as usize).flat_map(|gr| (0..16).filter(|&i| gr[i] < 0x80).map(move |i| (u(gr, crate::gd::STATE_SET_GROUP_KEYS as usize + i * 8), u(gr, crate::gd::TAG_GROUP_VALUES as usize + i * 8)))).collect();
    v.sort_unstable();
    v
}

fn set_tags(g: &Game, e: u64, t: &(u32, u64, Vec<u8>)) -> bool {
    let (n, at, bytes) = t.clone();
    let base = g.base;
    crate::gamethread::call(move || {
        let comp = unsafe { std::mem::transmute::<u64, unsafe extern "system" fn(u64, u64) -> u64>(base + APPEARANCE)(u64::from(read::<u32>(e + crate::gd::PED_ENTITY_ID)?), 0) };
        if !crate::mem::ptr_ok(comp) || read::<u32>(comp + crate::gd::APPEARANCE_TAG_COUNT)? != n || read::<u64>(comp + crate::gd::APPEARANCE_TAG_TABLE)? != at {
            return Some(false);
        }
        crate::mem::read_bytes(at, bytes.len())?;
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), at as *mut u8, bytes.len()) };
        Some(true)
    })
    .flatten()
    .unwrap_or(false)
}

fn lower_detail(g: &Game, ped: [u64; 2], slot: u32, donors: Donors) {
    let t0 = std::time::Instant::now();
    let Some(e) = entity_of(g, ped) else { return };
    let tone = tone(g, e);
    let Some(&(_, models)) = donors.iter().find(|d| d.0 == tone) else {
        crate::log!("outfit: no lower piece of tone {tone:08x} known");
        return;
    };
    let before = parts(g, e).1;
    let Some(her_tags) = tags(g, e) else { return };
    if before.is_empty() || before.iter().any(|x| x.2 == slot) {
        return;
    }
    let want = || crate::scriptspawn::owns(OUTFIT_TASK);
    let reqs = before.iter().map(|&(kit, var, _, _)| Box::new(move |t: u32| vec![ped[0], ped[1], u64::from(kit), u64::from(var), 0, u64::from(t)]) as Box<dyn FnOnce(u32) -> Vec<u64> + Send>).collect();
    let mut own: Vec<[u64; 2]> = crate::scriptspawn::run_tasks(g, want, OUTFIT_TASK, REQUEST_OUTFIT_FOR_PED_FROM_KIT, reqs).0.into_iter().flatten().filter(|o| o[0] as u32 != 0).collect();
    let her = equipped(ped);
    let Some((whole, _)) = crate::scriptspawn::run_task(g, want, OUTFIT_TASK, REQUEST_OUTFIT_FROM_PED, move |t| vec![ped[0], ped[1], u64::from(her), 0, u64::from(t)]).filter(|(o, _)| o[0] as u32 != 0) else {
        crate::log!("outfit: lower: her outfit {her:08x} not requested, left out");
        release_all(own);
        return;
    };
    own.insert(0, whole);
    if own.len() < before.len() + 1 {
        crate::log!("outfit: lower: only {}/{} own kits held, left out", own.len(), before.len());
    }
    crate::log!("outfit: lower: {} own kits held in {} ms", own.len(), t0.elapsed().as_millis());
    let t0 = std::time::Instant::now();
    let mut keep = None;
    let mut tries = 0;
    let mut cands: Vec<(u64, u32)> = models.iter().flat_map(|&m| outfits(g, m).into_iter().map(move |o| (m, o))).collect();
    {
        let l = LEARNT.lock().unwrap();
        let seen = |c: &(u64, u32), t: u32| l.iter().any(|x| x.0 == c.0 && x.1 == c.1 && x.2 == t);
        cands.retain(|c| seen(c, tone) || !l.iter().any(|x| x.0 == c.0 && x.1 == c.1));
        cands.sort_by_key(|c| !seen(c, tone));
    }
    for (model, o) in cands {
        if own.len() < before.len() + 1 || t0.elapsed() > BUDGET + std::time::Duration::from_secs(2) || tries > 0 && t0.elapsed() > BUDGET || !crate::nap(std::time::Duration::ZERO) {
            break;
        }
        tries += 1;
        let Some((d, thread)) = crate::scriptspawn::run_task(g, want, OUTFIT_TASK, REQUEST_OUTFIT_FROM_MODEL, move |t| vec![model, u64::from(o), 0, u64::from(t)]).filter(|(d, _)| d[0] as u32 != 0) else { continue };
        let mine = own.clone();
        crate::scriptthread::call_in(thread, want, std::time::Duration::from_secs(5), move || {
            for x in std::iter::once(d).chain(mine) {
                native(APPLY_INVENTORY_ITEM_TO_PED, &[ped[0], ped[1], x[0], x[1], 1]);
            }
            native(RELEASE_OUTFIT, &[d[0], d[1]]);
        });
        let mut after = before.clone();
        for _ in 0..12 {
            after = parts(g, e).1;
            if after.iter().any(|x| x.2 == slot) || !crate::nap(std::time::Duration::from_millis(100)) {
                break;
            }
        }
        let piece = after.iter().find(|x| x.2 == slot).copied();
        let got = piece.map_or(0, |x| x.3);
        LEARNT.lock().unwrap().push((model, o, got));
        let r = restore(g, e, ped, &before, &her_tags, &own, piece.filter(|x| x.3 == tone).map(|x| x.0));
        crate::log!("outfit: donor {model:016x}/{o:08x} lower {:08x?} tone {got:08x} (hers {tone:08x}), {}", piece.map(|x| x.0), if r.is_some() { "her look kept" } else { "NOT restored" });
        let Some(k) = r else { break };
        keep = k;
        if keep.is_some() {
            break;
        }
    }
    release_all(own);
    crate::log!("outfit: lower {:08x?} after {tries} tries, {} ms", keep, t0.elapsed().as_millis());
    if let Some(k) = keep {
        ADDED.lock().unwrap().push((ped, k));
    }
}

fn release_all(l: Vec<[u64; 2]>) {
    crate::scriptthread::call_in(0, || crate::scriptspawn::owns(OUTFIT_TASK), std::time::Duration::from_secs(5), move || l.iter().for_each(|o| {
        native(RELEASE_OUTFIT, &[o[0], o[1]]);
    }));
}

fn restore(g: &Game, e: u64, ped: [u64; 2], before: &[(u32, u32, u32, u32)], her_tags: &(u32, u64, Vec<u8>), own: &[[u64; 2]], keep: Option<u32>) -> Option<Option<u32>> {
    let mut keep = keep;
    for round in 0..2 {
        let mine = own.to_vec();
        crate::scriptthread::call_in(0, || crate::scriptspawn::owns(OUTFIT_TASK), std::time::Duration::from_secs(5), move || mine.iter().for_each(|x| {
            native(APPLY_INVENTORY_ITEM_TO_PED, &[ped[0], ped[1], x[0], x[1], 1]);
        }));
        crate::nap(std::time::Duration::from_millis(150));
        let now = parts(g, e).1;
        let new: Vec<u32> = now.iter().map(|x| x.0).filter(|k| Some(*k) != keep && !before.iter().any(|b| b.0 == *k)).collect();
        crate::scriptthread::call(move || new.iter().for_each(|&k| {
            native(REMOVE_OUTFIT_KIT_FROM_PED, &[ped[0], ped[1], u64::from(k)]);
        }));
        let lost: Vec<(u32, u32)> = before.iter().filter(|b| !now.iter().any(|a| a.0 == b.0 && a.1 == b.1)).map(|b| (b.0, b.1)).collect();
        dress(g, ped, &lost);
        let tags_back = set_tags(g, e, her_tags);
        crate::nap(std::time::Duration::from_millis(150));
        let now = parts(g, e).1;
        let kits_ok = before.iter().all(|b| now.iter().any(|a| a.0 == b.0 && a.1 == b.1)) && now.iter().all(|a| Some(a.0) == keep || before.iter().any(|b| b.0 == a.0));
        let mine = tag_pairs(her_tags);
        let t = tags(g, e).map(|t| tag_pairs(&t)).unwrap_or_default();
        let tags_ok = t == mine;
        if kits_ok && tags_ok {
            return Some(keep);
        }
        crate::log!("outfit: tags now {:08x?} / hers {:08x?}", t.iter().filter(|x| !mine.contains(x)).collect::<Vec<_>>(), mine.iter().filter(|x| !t.contains(x)).collect::<Vec<_>>());
        crate::log!("outfit: lower check failed (round {round}): kits {kits_ok}, tags {tags_ok} (written {tags_back}), {} lost, {} new", lost.len(), now.len());
        keep = None;
    }
    None
}

fn remove_detail(ped: [u64; 2]) {
    let mine: Vec<u32> = {
        let mut all = ADDED.lock().unwrap();
        let (mine, rest): (Vec<_>, Vec<_>) = all.drain(..).partition(|x| x.0 == ped);
        *all = rest;
        mine.into_iter().map(|x| x.1).collect()
    };
    for k in mine {
        take_off(ped, k);
    }
    if ADDED.lock().unwrap().is_empty() {
        release_kits();
    }
}

pub const WORDS: [&str; 131] = [
    "Bags & belts", "Belt bags & pouches", "Belt buckles", "Suspenders", "Bottoms", "Jeans",
    "Leggings", "Pants", "Shorts", "Skirts", "Track pants", "Costumes & uniforms",
    "Body armour", "Costumes", "Holsters", "Medical", "Dresses & one-pieces", "Dresses",
    "Jumpsuits & overalls", "Glasses", "Goggles", "Sunglasses", "Gloves", "Hats & helmets",
    "Bandanas", "Caps", "Hats", "Helmets", "Jewellery", "Anklets",
    "Body chains", "Bracelets", "Necklaces", "Piercings", "Rings", "Watches",
    "Masks & neckwear", "Masks", "Ties & neckwear", "Wraps & balaclavas", "Other", "Aprons",
    "Badges", "Headphones", "Towels", "Shoes", "Boots", "Heels & courts",
    "Sandals & flip-flops", "Sneakers", "Swimwear", "Bikini bottoms & trunks", "Bikini tops", "One-piece swimsuits",
    "Swim & board shorts", "Tops", "Blouses", "Coats", "Crop tops", "Hoodies",
    "Jackets", "Polo shirts", "Shirts", "Sweatshirts", "T-shirts", "Tank tops",
    "Vests & gilets", "Underwear", "Base layer bottoms", "Base layer tops", "Bodices", "Bodysuits",
    "Boxers", "Bras", "Briefs", "Lingerie", "Other underwear", "Socks",
    "Thongs & G-strings", "Body hair", "Armpit hair", "Armpit hair colour", "Body hair colour", "Chest hair",
    "Chest hair colour", "Leg hair", "Leg hair colour", "Pubic hair colour", "Brows & lashes", "Eyebrow colour",
    "Eyebrows", "Eyelash colour", "Eyelashes", "Facial hair", "Beard colour", "Beards",
    "Moustache colour", "Moustaches", "Hair", "Hair accessories", "Hair colour", "Hair styles",
    "Makeup", "Blush", "Brow makeup", "Eye shadow", "Eyeliner", "Lash makeup",
    "Lash makeup colour", "Lipstick", "Nails", "Fingernails", "Toenails", "Skin details",
    "Acne", "Blood", "Body paint", "Bruises", "Cellulite", "Dirt",
    "Fine body hair", "Scars", "Skin detail", "Stretch marks", "Tattoos", "Back tattoos",
    "Chest tattoos", "Face tattoos", "Stomach tattoos", "Teeth", "Grills",
];

pub const LOOKS: usize = 20;

fn looks() -> std::sync::MutexGuard<'static, Vec<Option<(u64, Vec<(u32, u32, bool)>)>>> {
    static L: Mutex<Vec<Option<(u64, Vec<(u32, u32, bool)>)>>> = Mutex::new(Vec::new());
    let mut l = L.lock().unwrap();
    if l.is_empty() {
        *l = vec![None; LOOKS];
        let text = crate::log::beside("looks.txt").and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
        for line in text.lines() {
            let mut w = line.split(' ');
            let (Some(k), Some(m)) = (w.next().and_then(|x| x.parse::<usize>().ok()), w.next().and_then(|x| u64::from_str_radix(x, 16).ok())) else { continue };
            let kits = w.filter_map(|x| {
                let mut p = x.split(':');
                Some((u32::from_str_radix(p.next()?, 16).ok()?, u32::from_str_radix(p.next()?, 16).ok()?, p.next()? == "c"))
            });
            if k < LOOKS {
                l[k] = Some((m, kits.collect()));
            }
        }
    }
    l
}

fn save_looks(l: &[Option<(u64, Vec<(u32, u32, bool)>)>]) {
    let text: String = l.iter().enumerate().filter_map(|(k, x)| {
        let (m, kits) = x.as_ref()?;
        Some(format!("{k} {m:016x} {}\n", kits.iter().map(|(a, b, c)| format!("{a:08x}:{b:08x}:{}", if *c { "c" } else { "b" })).collect::<Vec<_>>().join(" ")))
    }).collect();
    if let Some(p) = crate::log::beside("looks.txt") {
        let _ = std::fs::write(p, text);
    }
}

static LOOK_NOW: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub fn look_is_now(k: usize) -> bool {
    LOOK_NOW.load(std::sync::atomic::Ordering::Relaxed) == k + 1
}

pub fn step_look(g: &Game, d: isize) -> String {
    let filled: Vec<usize> = looks().iter().enumerate().filter(|x| x.1.is_some()).map(|x| x.0).collect();
    if filled.is_empty() {
        return tr("no saved looks yet").into();
    }
    let now = LOOK_NOW.load(std::sync::atomic::Ordering::Relaxed);
    let at = filled.iter().position(|&k| k + 1 == now).map_or(if d > 0 { -1 } else { filled.len() as isize }, |i| i as isize);
    look_activate(g, filled[(at + d).rem_euclid(filled.len() as isize) as usize], false)
}

pub fn look_label(k: usize) -> String {
    if looks().get(k).is_some_and(Option::is_some) { format!("{} {}", tr("Look"), k + 1) } else { format!("{} {}: {}", tr("Look"), k + 1, tr("empty")) }
}

pub fn look_activate(g: &Game, k: usize, over: bool) -> String {
    let Some((e, ped, _)) = target(g, true) else { return tr("no player").into() };
    let m = model_of(e);
    let saved = looks().get(k).cloned().flatten();
    match saved {
        Some((sm, kits)) if !over => {
            if !grown(g, e) {
                return tr("Not available for this character").into();
            }
            keep_before(ped, m);
            let whole = sm == m;
            let want: Vec<(u32, u32)> = kits.iter().filter(|x| whole || x.2).map(|x| (x.0, x.1)).collect();
            let mut owners: Vec<u64> = want.iter().map(|x| owner_of(x.0)).filter(|&o| o != 0 && o != m).collect();
            owners.dedup();
            for o in owners.into_iter().take(WARDROBES_MAX) {
                let _ = hold_wardrobe(g, o);
            }
            note_worn(g);
            let now = worn(g, e, true);
            let off: Vec<u32> = now.iter().filter(|x| (whole || x.2 != 0) && !want.iter().any(|w| w.0 == x.0)).map(|x| x.0).collect();
            let r = change(g, ped, &off, &want);
            crate::nap(std::time::Duration::from_millis(300));
            note_worn(g);
            if !whole {
                mend_skin(g, ped);
            }
            if r.is_ok() {
                LOOK_NOW.store(k + 1, std::sync::atomic::Ordering::Relaxed);
            }
            match r {
                Ok(()) => format!("{} {}{}", tr("Look"), k + 1, if whole { String::new() } else { format!(" ({})", tr("clothes only: saved on someone else")) }),
                Err(e) => format!("{}: {e}", tr("Not put on")),
            }
        }
        _ => {
            let kits: Vec<(u32, u32, bool)> = worn(g, e, true).into_iter().map(|x| (x.0, x.1, x.2 != 0)).collect();
            if kits.is_empty() {
                return tr("nothing worn to save").into();
            }
            let mut l = looks();
            l[k] = Some((m, kits));
            save_looks(&l);
            format!("{} {} {}", tr("Look"), k + 1, tr("saved"))
        }
    }
}

static INVISIBLE: Mutex<Option<(u64, u32)>> = Mutex::new(None);

pub fn invisible() -> bool {
    INVISIBLE.lock().unwrap().is_some()
}

pub fn toggle_invisible(g: &Game) -> String {
    let Some((e, ped, _)) = target(g, true) else { return tr("no player").into() };
    let kept = INVISIBLE.lock().unwrap().take();
    if let Some((_, c)) = kept {
        let ok = wear_collection(g, ped, c);
        release_collection(c);
        note_worn(g);
        return if ok { format!("{}: {}", tr("Invisible body"), tr("off")) } else { tr("could not put it back").into() };
    }
    let all = worn(g, e, true);
    let clothes: Vec<(u32, u32)> = all.iter().filter(|x| x.2 != 0).map(|x| (x.0, x.1)).collect();
    if clothes.is_empty() {
        return tr("nothing worn to save").into();
    }
    let made = crate::scriptthread::call(move || {
        let keep = native(REQUEST_COLLECTION, &[])?[0] as u32;
        let only = native(REQUEST_COLLECTION, &[])?[0] as u32;
        if keep & 0xffff == 0xffff || only & 0xffff == 0xffff {
            return None;
        }
        native(COPY_PED_OUTFIT_TO_COLLECTION, &[ped[0], ped[1], u64::from(keep)]);
        for (k, v) in clothes {
            native(INSERT_COLLECTION_ITEM, &[u64::from(only), u64::from(k) | u64::from(v) << 32]);
        }
        Some((keep, only))
    })
    .flatten();
    let Some((keep, only)) = made else { return tr("no free outfit collection").into() };
    let ok = wear_collection(g, ped, only);
    release_collection(only);
    if !ok {
        release_collection(keep);
        return tr("the game refused it").into();
    }
    *INVISIBLE.lock().unwrap() = Some((model_of(e), keep));
    format!("{}: {}", tr("Invisible body"), tr("on"))
}

const LOWER_ITEM: u32 = 0x886c_025c;

const PUBIC_HAIR: [u32; 8] = [0x1058_a252, 0x3abe_d547, 0x5a0a_328b, 0x7697_8833, 0x7e84_3f4d, 0x87f5_8d72, 0xab81_1a72, 0xd3d9_803d];
static OFF_SKIN: Mutex<Vec<(u32, u32, u32)>> = Mutex::new(Vec::new());

pub fn skin_pieces(g: &Game) -> Vec<(u64, String)> {
    if note_worn(g).is_none() {
        return Vec::new();
    }
    let Some((e, _, _)) = target(g, true) else { return Vec::new() };
    let cloth = garments(g, e);
    let label = |kit: u32| {
        if PUBIC_HAIR.contains(&kit) {
            return tr("Pubic hair").to_string();
        }
        items(true).iter().find(|x| x.0 == kit).map_or_else(|| format!("{} {kit:08x}", tr("Skin")), |x| format!("{} {kit:08x}", tr(x.2)))
    };
    let mut v: Vec<(u64, String)> = worn(g, e, true)
        .into_iter()
        .filter(|x| !cloth.iter().any(|c| c.0 == x.0) && !items(false).iter().any(|i| i.0 == x.0))
        .map(|(k, var, _)| (u64::from(k) | u64::from(var) << 32, label(k)))
        .collect();
    let off: Vec<(u64, String)> = OFF_SKIN.lock().unwrap().iter().filter(|o| !v.iter().any(|x| x.0 as u32 == o.0)).map(|o| (u64::from(o.0) | u64::from(o.1) << 32, label(o.0))).collect();
    v.extend(off);
    v
}

pub fn toggle_skin(g: &Game, kit: u32, var: u32) -> String {
    let Some((e, ped, _)) = target(g, true) else { return tr("no player").into() };
    if !grown(g, e) {
        return tr("Not available for this character").into();
    }
    keep_before(ped, model_of(e));
    let r = if is_worn(kit) {
        let slot = parts(g, e).1.iter().find(|p| p.0 == kit).map_or(0, |p| p.2);
        OFF_SKIN.lock().unwrap().push((kit, var, slot));
        change(g, ped, &[kit], &[]).map(|()| tr("Taken off"))
    } else {
        OFF_SKIN.lock().unwrap().retain(|o| o.0 != kit);
        change(g, ped, &[], &[(kit, var)]).map(|()| tr("Put on"))
    };
    crate::nap(std::time::Duration::from_millis(300));
    note_worn(g);
    r.map_or_else(|e| format!("{}: {e}", tr("the game refused it")), String::from)
}
