// worldsmith by worldsmithh and the worldsmith contributors (GPL-3.0-or-later). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "worldsmith by worldsmithh": see NOTICE.md.

use crate::lang::tr;
use crate::game::{player_ped, world_position};
use crate::locate::Game;
use crate::log;
use crate::mem::{ptr_ok, read};
use std::sync::Mutex;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;

const OBJECT_POOL: u64 = 4;
const DESC_INIT: u64 = crate::gd::DESC_INIT;
const DESC_PREP: u64 = crate::gd::DESC_PREP;
const CREATE: u64 = crate::gd::OBJECT_CREATE;
const PLACE: u64 = crate::gd::ENTITY_PLACE;

const SOURCE: u32 = 0x1b;
const AHEAD_M: [f32; 5] = [3.0, 5.0, 7.0, 9.0, 11.0];
const MIN_DONOR_M: f32 = 2.0;
const DONOR_REACH_M: f32 = 120.0;
const DONOR_KIND: u16 = 0xa;
const DONOR_RADIUS: std::ops::Range<f32> = 0.4..3.0;
const GROUND_BELOW_PLAYER_M: f32 = 1.0;

fn radius(ent: u64) -> Option<f32> {
    let mi: u64 = read(ent + crate::gd::ENTITY_MODEL_INFO).filter(|&p| ptr_ok(p))?;
    read::<f32>(mi + crate::gd::MODEL_INFO_RADIUS).filter(|r| r.is_finite())
}

pub struct Plan {
    base: u64,
    donor: u64,
    model: u32,
    kind: u16,
    matrices: Vec<[[f32; 4]; 4]>,
}

static PENDING: Mutex<Option<Plan>> = Mutex::new(None);
static LAST: Mutex<Option<(u64, u64)>> = Mutex::new(None);

#[repr(C, align(16))]
struct Desc([u8; 0x100]);

pub fn model_index(ent: u64) -> Option<u32> {
    let mi: u64 = read(ent + crate::gd::ENTITY_MODEL_INFO).filter(|&p| ptr_ok(p))?;
    read::<u32>(mi + crate::gd::MODEL_INFO_INDEX).map(|m| m & 0x3f_ffff).filter(|&m| m != 0x3f_ffff)
}

fn nearest_object(g: &Game, at: [f32; 3], skip_model: u32) -> Option<(u64, u32, f32, f32)> {
    let pool: u64 = read(g.base + g.build.offsets.entity_pools + OBJECT_POOL * 8).filter(|&p| ptr_ok(p))?;
    let storage: u64 = read(pool)?;
    let elem = u64::from(read::<u32>(pool + crate::gd::POOL_ELEM_SIZE)?);
    let cap = read::<u32>(pool + crate::gd::POOL_CAPACITY)?;
    let flags: u64 = read(pool + crate::gd::POOL_FLAGS)?;
    let occ = read::<u32>(pool + crate::gd::POOL_OCCUPIED)?;
    let mut best: Option<(u64, u32, f32, f32)> = None;
    for i in 0..u64::from(cap) {
        if read::<u32>(flags + i * 4).unwrap_or(0) & occ != occ {
            continue;
        }
        let ent = storage + i * elem;
        if read::<u16>(ent + crate::gd::ENTITY_KIND) != Some(DONOR_KIND) {
            continue;
        }
        let (Some(p), Some(m), Some(r)) = (world_position(ent), model_index(ent), radius(ent)) else { continue };
        if m == skip_model {
            continue;
        }
        let d = ((p[0] - at[0]).powi(2) + (p[1] - at[1]).powi(2) + (p[2] - at[2]).powi(2)).sqrt();
        if DONOR_RADIUS.contains(&r) && (MIN_DONOR_M..DONOR_REACH_M).contains(&d) && best.is_none_or(|b| d < b.3) {
            best = Some((ent, m, r, d));
        }
    }
    best
}

pub fn plan(g: &Game) {
    let ped = match player_ped(g) {
        Ok(p) => p,
        Err(why) => return log!("F11: no player ped: {why}"),
    };
    let (Some(pos), Some(rot)) = (world_position(ped), read::<[[f32; 4]; 3]>(ped + crate::gd::ENTITY_MATRIX)) else {
        return log!("F11: player transform unreadable");
    };
    let Some((donor, model, rad, dist)) = nearest_object(g, pos, u32::MAX) else {
        return log!("F11: no plain prop within {DONOR_REACH_M} m");
    };
    let dp = world_position(donor).unwrap_or([f32::NAN; 3]);
    let fwd = rot[1];
    let flat = |r: [f32; 4]| [r[0], r[1], r[2], 0.0];
    let matrices = AHEAD_M
        .iter()
        .map(|a| {
            let at = [pos[0] + fwd[0] * a, pos[1] + fwd[1] * a, pos[2] - GROUND_BELOW_PLAYER_M, 0.0];
            [flat(rot[0]), flat(rot[1]), flat(rot[2]), at]
        })
        .collect();
    log!(
        "F11: 5 copies of model {model:#x} (prop {donor:#x}, radius {rad:.1} m, {dist:.0} m away at ({:.1}, {:.1}, {:.1})),          3..11 m ahead of the player at ({:.1}, {:.1}, {:.1})",
        dp[0], dp[1], dp[2], pos[0], pos[1], pos[2]
    );
    *PENDING.lock().unwrap() = Some(Plan { base: g.base, donor, model, kind: DONOR_KIND, matrices });
    run_pending();
}

pub fn cancel() {
    PENDING.lock().unwrap().take();
}

pub fn run_pending() {
    let Some(p) = PENDING.try_lock().ok().and_then(|mut g| g.take()) else { return };
    for matrix in &p.matrices {
        let obj = unsafe { build(&p, matrix) };
        let tid = unsafe { GetCurrentThreadId() };
        if obj == 0 {
            log!("spawn: create returned null (thread {tid}); model not loaded or budget full");
            continue;
        }
        let w = world_position(obj).unwrap_or([f32::NAN; 3]);
        log!("spawn: object {obj:#x} at ({:.2}, {:.2}, {:.2}) (thread {tid})", w[0], w[1], w[2]);
        *LAST.lock().unwrap() = Some((obj, p.donor));
    }
}

unsafe fn build(p: &Plan, matrix: &[[f32; 4]; 4]) -> u64 {
    type Init = unsafe extern "system" fn(*mut u8, u32, u32) -> *mut u8;
    type Prep = unsafe extern "system" fn(*mut u8);
    type Create = unsafe extern "system" fn(*mut u8, u32) -> u64;
    type Place = unsafe extern "system" fn(u64, *const u8, u32, u32, u32);
    let mut d = Desc([0; 0x100]);
    let desc = d.0.as_mut_ptr();
    unsafe {
        let init: Init = std::mem::transmute(p.base + DESC_INIT);
        let prep: Prep = std::mem::transmute(p.base + DESC_PREP);
        let create: Create = std::mem::transmute(p.base + CREATE);
        init(desc, p.model, SOURCE);
        std::ptr::copy_nonoverlapping(matrix.as_ptr().cast::<u8>(), desc, 64);
        desc.add(crate::gd::DESC_KIND as usize).cast::<u16>().write_unaligned(p.kind);
        prep(desc.add(crate::gd::DESC_PREP_OFFSET as usize));
        let obj = create(desc, 0);
        if obj != 0 {
            let place: Place = std::mem::transmute(p.base + PLACE);
            let mut m = Desc([0; 0x100]);
            std::ptr::copy_nonoverlapping((obj + crate::gd::ENTITY_MATRIX) as *const u8, m.0.as_mut_ptr(), 64);
            place(obj, m.0.as_ptr(), 1, 1, 0);
        }
        obj
    }
}

pub fn compare() {
    let Some((obj, donor)) = *LAST.lock().unwrap() else { return };
    let (Some(a), Some(b)) = (crate::mem::read_bytes(obj, crate::gd::ENTITY_SIZE as usize), crate::mem::read_bytes(donor, crate::gd::ENTITY_SIZE as usize)) else {
        return log!("F6: spawned {obj:#x} or donor {donor:#x} unreadable");
    };
    log!("F6: spawned {obj:#x} vs donor {donor:#x}, differing dwords:");
    for off in (0..crate::gd::ENTITY_SIZE as usize).step_by(4) {
        let x = u32::from_le_bytes(a[off..off + 4].try_into().unwrap());
        let y = u32::from_le_bytes(b[off..off + 4].try_into().unwrap());
        if x != y {
            log!("  +{off:#05x}: ours {x:#010x}  donor {y:#010x}");
        }
    }
}

pub fn copy_one(g: &Game, skip_model: u32) -> Option<(u64, u64)> {
    let ped = player_ped(g).map_err(|e| log!("copy_one: no player: {e}")).ok()?;
    let (pos, rot) = (world_position(ped)?, read::<[[f32; 4]; 3]>(ped + crate::gd::ENTITY_MATRIX)?);
    let Some((donor, model, _, _)) = nearest_object(g, pos, skip_model) else {
        log!("copy_one: no plain prop within {DONOR_REACH_M} m of ({:.0}, {:.0})", pos[0], pos[1]);
        return None;
    };
    let fwd = rot[1];
    let flat = |r: [f32; 4]| [r[0], r[1], r[2], 0.0];
    let at = [pos[0] + fwd[0] * 3.0, pos[1] + fwd[1] * 3.0, pos[2] - GROUND_BELOW_PLAYER_M, 0.0];
    let m = [flat(rot[0]), flat(rot[1]), flat(rot[2]), at];
    let p = Plan { base: g.base, donor, model, kind: DONOR_KIND, matrices: vec![m] };
    let obj = unsafe { build(&p, &m) };
    (obj != 0).then_some((donor, obj))
}

pub fn copy_in_place(g: &Game, donor: u64) -> Option<u64> {
    let model = model_index(donor)?;
    let kind = read::<u16>(donor + crate::gd::ENTITY_KIND)?;
    let pos = world_position(donor)?;
    let rot = read::<[[f32; 4]; 3]>(donor + crate::gd::ENTITY_MATRIX)?;
    let flat = |r: [f32; 4]| [r[0], r[1], r[2], 0.0];
    let m = [flat(rot[0]), flat(rot[1]), flat(rot[2]), [pos[0], pos[1], pos[2], 0.0]];
    let p = Plan { base: g.base, donor, model, kind, matrices: vec![m] };
    let obj = unsafe { build(&p, &m) };
    (obj != 0).then_some(obj)
}

pub fn ours() -> Vec<u64> {
    records().into_iter().filter(|r| !r.released).map(|r| r.obj).collect()
}

pub fn remember(obj: u64) {
    note(&format!("{obj:#x} {:#x} {:#x}", read::<u32>(obj + crate::gd::ENTITY_OWNER_BITS).unwrap_or(0), model_of(obj).unwrap_or(0)));
}

pub fn copy_offset(g: &Game, donor: u64, d: [f32; 3]) -> Option<u64> {
    copy_offset_kind(g, donor, d, read::<u16>(donor + crate::gd::ENTITY_KIND)?)
}

pub fn copy_offset_kind(g: &Game, donor: u64, d: [f32; 3], kind: u16) -> Option<u64> {
    let model = model_index(donor)?;
    let pos = world_position(donor)?;
    let rot = read::<[[f32; 4]; 3]>(donor + crate::gd::ENTITY_MATRIX)?;
    let flat = |r: [f32; 4]| [r[0], r[1], r[2], 0.0];
    let m = [flat(rot[0]), flat(rot[1]), flat(rot[2]), [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2], 0.0]];
    let p = Plan { base: g.base, donor, model, kind, matrices: vec![m] };
    let obj = unsafe { build(&p, &m) };
    (obj != 0).then(|| {
        remember(obj);
        obj
    })
}

pub fn radius_of(ent: u64) -> f32 {
    radius(ent).unwrap_or(0.0)
}

pub fn bring_ahead(g: &Game, ahead: f32, skip: &[u64]) -> Option<u64> {
    let ped = player_ped(g).ok()?;
    let me = world_position(ped)?;
    let rot = read::<[[f32; 4]; 3]>(ped + crate::gd::ENTITY_MATRIX)?;
    let pool: u64 = read(g.base + g.build.offsets.entity_pools + OBJECT_POOL * 8).filter(|&p| ptr_ok(p))?;
    let (s, cap, flags, occ) = (read::<u64>(pool)?, read::<u32>(pool + crate::gd::POOL_CAPACITY)?, read::<u64>(pool + crate::gd::POOL_FLAGS)?, read::<u32>(pool + crate::gd::POOL_OCCUPIED)?);
    let ours = ours();
    let obj = (0..u64::from(cap))
        .filter(|i| read::<u32>(flags + i * 4).unwrap_or(0) & occ == occ)
        .map(|i| s + i * crate::gd::ENTITY_SIZE)
        .filter(|e| !ours.contains(e) && !skip.contains(e) && read::<u64>(e + crate::gd::ENTITY_PTR_38).unwrap_or(0) == 0)
        .filter(|&e| (0.5..3.0).contains(&radius_of(e)))
        .find(|&e| world_position(e).is_some_and(|p| (80.0..400.0).contains(&(p[0] - me[0]).hypot(p[1] - me[1]))))?;
    #[repr(C, align(16))]
    struct M([[f32; 4]; 4]);
    let mut m = M(read::<[[f32; 4]; 4]>(obj + crate::gd::ENTITY_MATRIX)?);
    let fwd = rot[1];
    m.0[3] = pack([me[0] + fwd[0] * ahead, me[1] + fwd[1] * ahead, me[2] - GROUND_BELOW_PLAYER_M]);
    type PlaceFn = unsafe extern "system" fn(u64, *const u8, u32, u32, u32);
    unsafe {
        let place: PlaceFn = std::mem::transmute(g.base + PLACE);
        place(obj, m.0.as_ptr().cast(), 1, 1, 0);
    }
    let p = world_position(obj)?;
    log!("F11: brought object {obj:#x} (radius {:.1}) to ({:.1}, {:.1}, {:.1})", radius_of(obj), p[0], p[1], p[2]);
    Some(obj)
}

pub fn pack(world: [f32; 3]) -> [f32; 4] {
    let (cx, cy) = ((world[0] / 32.0).round(), (world[1] / 32.0).round());
    let cell = u32::from(cx as i16 as u16) | (u32::from(cy as i16 as u16) << 16);
    [world[0] - cx * 32.0, world[1] - cy * 32.0, world[2], f32::from_bits(cell)]
}

const WORLD_ADD: u64 = crate::gd::WORLD_ADD;
const PHYSICS_ADD: u64 = crate::gd::PHYSICS_ADD;
pub static PHYS_MODE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
const OUTDOORS: u32 = 0xfffc_ffff;

pub fn release(obj: u64) {
    let Some(r) = records().into_iter().rev().find(|r| r.obj == obj) else { return };
    if r.released || model_of(obj) != Some(r.model) {
        return;
    }
    unsafe { *((obj + crate::gd::ENTITY_OWNER_BITS) as *mut u32) = r.fresh };
    note(&format!("{obj:#x} released"));
}

pub fn release_all() {
    let n = ours().into_iter().map(release).count();
    if n > 0 {
        log!("spawn: released {n} spawns on unload");
    }
}

struct Record { obj: u64, fresh: u32, model: u32, released: bool }

fn model_of(obj: u64) -> Option<u32> {
    read::<u64>(obj + crate::gd::ENTITY_MODEL_INFO).filter(|&p| ptr_ok(p)).and_then(|mi| read::<u32>(mi + crate::gd::MODEL_INFO_INDEX)).map(|v| v & 0x3f_ffff)
}

fn records() -> Vec<Record> {
    let pid = std::process::id().to_string();
    let text = crate::log::beside("spawned.txt").and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    let mut out: Vec<Record> = vec![];
    let hex = |w: &str| u64::from_str_radix(w.trim_start_matches("0x"), 16).ok();
    for l in text.lines() {
        let w: Vec<&str> = l.split(' ').collect();
        if w.first() != Some(&pid.as_str()) || w.len() < 3 { continue }
        let Some(obj) = hex(w[1]) else { continue };
        if w[2] == "released" {
            if let Some(r) = out.iter_mut().rev().find(|r| r.obj == obj) { r.released = true }
        } else if w.len() >= 4 {
            out.push(Record { obj, fresh: hex(w[2]).unwrap_or(0) as u32, model: hex(w[3]).unwrap_or(0) as u32, released: false });
        }
    }
    out
}

fn note(line: &str) {
    use std::io::Write;
    if let Some(p) = crate::log::beside("spawned.txt")
        && let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p)
    {
        let _ = writeln!(f, "{} {line}", std::process::id());
    }
}

fn keep_alive(g: &Game) -> Option<u32> {
    let pool: u64 = read(g.base + g.build.offsets.entity_pools + OBJECT_POOL * 8).filter(|&p| ptr_ok(p))?;
    let (s, cap, flags, occ) = (read::<u64>(pool)?, read::<u32>(pool + crate::gd::POOL_CAPACITY)?, read::<u64>(pool + crate::gd::POOL_FLAGS)?, read::<u32>(pool + crate::gd::POOL_OCCUPIED)?);
    let ours = ours();
    (0..u64::from(cap))
        .filter(|i| read::<u32>(flags + i * 4).unwrap_or(0) & occ == occ)
        .map(|i| s + i * crate::gd::ENTITY_SIZE)
        .find(|&e| !ours.contains(&e) && read::<u16>(e + crate::gd::ENTITY_STATE) == Some(0xd) && read::<u64>(e + crate::gd::ENTITY_PTR_28).unwrap_or(0) != 0 && read::<u64>(e + crate::gd::ENTITY_REF_80) == Some(0))
        .and_then(|e| read::<u32>(e + crate::gd::ENTITY_OWNER_BITS))
}

pub fn model_info(g: &Game, model: u32) -> Option<u64> {
    let bits: u64 = read(g.base + crate::gd::MODEL_INFO_VALID_BITS)?;
    (read::<u8>(bits + u64::from(model >> 3))? >> (model & 7) & 1 == 1).then_some(())?;
    read::<u64>(read::<u64>(g.base + crate::gd::MODEL_INFO_TABLE)? + u64::from(model) * 8).filter(|&p| ptr_ok(p))
}

pub fn vehicle_class(g: &Game, model: u32) -> Option<u8> {
    model_info(g, model).and_then(|mi| read::<u8>(mi + crate::gd::MODEL_INFO_CLASS)).map(|c| c & 0x1f)
}

pub fn model_by_hash(g: &Game, hash: u64) -> Option<u32> {
    let lookup: unsafe extern "system" fn(u64, *mut u32, u32) -> u64 = unsafe { std::mem::transmute(g.base + crate::gd::MODEL_INDEX_LOOKUP) };
    let mut out = 0x3f_ffffu32;
    let mi = unsafe { lookup(hash, &mut out, 0) };
    (mi != 0 && out & 0x3f_ffff != 0x3f_ffff).then_some(out & 0x3f_ffff)
}

pub fn special_model(g: &Game, model: u32) -> bool {
    model_info(g, model).and_then(|mi| read::<u32>(mi + crate::gd::MODEL_INFO_FLAGS)).is_some_and(|v| v & 0x4000 != 0)
}

pub fn spawn_model(g: &Game, model: u32, world: [f32; 3], dir: [f32; 2]) -> Option<u64> {
    let g = *g;
    let hash = model_info(&g, model).and_then(|mi| read::<u64>(mi + crate::gd::MODEL_INFO_MODEL_HASH)).unwrap_or(0);
    if crashed_before(hash) {
        log!("spawn: model {model:#x} ({hash:#018x}) crashed the game before; not spawned");
        return None;
    }
    if special_model(&g, model) {
        log!("spawn: model {model:#x} has special-class bits (+0x18 = {:#x}, & 0x4000); not spawned",
            model_info(&g, model).and_then(|mi| read::<u32>(mi + crate::gd::MODEL_INFO_FLAGS)).unwrap_or(0));
        return None;
    }
    if !model_loaded(&g, model) {
        crate::gamethread::call(move || request_model_full(&g, model, 5, 1))?;
        let t = std::time::Instant::now();
        while !model_loaded(&g, model) {
            if t.elapsed() > std::time::Duration::from_secs(5) || !crate::nap(std::time::Duration::from_millis(50)) {
                log!("spawn: model {model:#x} did not load in 5 s");
                return None;
            }
        }
    }
    journal(&format!("try {hash:016x}"));
    let o = crate::gamethread::call(move || spawn_model_now(&g, model, world, dir)).flatten();
    journal(&format!("ok {hash:016x}"));
    o
}

fn journal(line: &str) {
    use std::io::Write;
    if let Some(p) = crate::log::beside("spawn-journal.txt")
        && let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p)
    {
        let _ = writeln!(f, "{line}");
        let _ = f.sync_all();
    }
}

static CRASHED: std::sync::Mutex<Option<std::collections::HashSet<u64>>> = std::sync::Mutex::new(None);

pub fn forget_crash(hash: u64) {
    journal(&format!("ok {hash:016x}"));
    if let Some(set) = CRASHED.lock().unwrap().as_mut() {
        set.remove(&hash);
    }
}

fn crashed_before(hash: u64) -> bool {
    let mut c = CRASHED.lock().unwrap();
    let set = c.get_or_insert_with(|| {
        let hex = |w: &str| u64::from_str_radix(w, 16).ok();
        let mut set: std::collections::HashSet<u64> = crate::log::beside("crash-models.txt")
            .and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default()
            .lines().filter_map(|l| hex(l.split(' ').next()?)).collect();
        let jp = crate::log::beside("spawn-journal.txt");
        let mut open: Option<u64> = None;
        for l in jp.as_ref().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default().lines() {
            match l.split_once(' ') {
                Some(("try", h)) => open = hex(h),
                Some(("ok", _)) => open = None,
                _ => {}
            }
        }
        if let Some(h) = open {
            log!("spawn: model {h:016x} was being spawned when the game died; refused from now on");
            set.insert(h);
            if let Some(p) = crate::log::beside("crash-models.txt") {
                use std::io::Write;
                if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
                    let _ = writeln!(f, "{h:016x} journal");
                }
            }
        }
        if let Some(p) = jp { let _ = std::fs::remove_file(p); }
        set
    });
    set.contains(&hash)
}

pub fn model_loaded(g: &Game, model: u32) -> bool {
    let Some(mi) = model_info(g, model) else { return false };
    let (Some(kind), Some(asset)) = (read::<u8>(mi + crate::gd::MODEL_INFO_KIND), read::<u32>(mi + crate::gd::MODEL_INFO_ASSET)) else { return false };
    let store = match kind & 7 { 1 => crate::gd::STORE_KIND_1, 2 => crate::gd::STORE_KIND_2, 3 => crate::gd::DWD_STORE, _ => return kind & 8 != 0 };
    if asset & 0x3f_ffff == 0x3f_ffff {
        return false;
    }
    let slot: unsafe extern "system" fn(u64, u32) -> u64 = unsafe { std::mem::transmute(g.base + crate::gd::STORE_SLOT) };
    let e = unsafe { slot(g.base + store, asset) };
    ptr_ok(e) && read::<u64>(e).is_some_and(|p| p != 0)
}

pub fn drawable(g: &Game, model: u32) -> u64 {
    let Some(mi) = model_info(g, model) else { return 0 };
    let (Some(kind), Some(asset)) = (read::<u8>(mi + crate::gd::MODEL_INFO_KIND), read::<u32>(mi + crate::gd::MODEL_INFO_ASSET)) else { return 0 };
    if kind & 7 != 1 || asset & 0x3f_ffff == 0x3f_ffff { return 0 }
    let slot: unsafe extern "system" fn(u64, u32) -> u64 = unsafe { std::mem::transmute(g.base + crate::gd::STORE_SLOT) };
    let e = unsafe { slot(g.base + crate::gd::STORE_KIND_1, asset) };
    if ptr_ok(e) { read::<u64>(e).unwrap_or(0) } else { 0 }
}

pub fn request_model(g: &Game, model: u32) -> bool {
    request_model_flags(g, model, 0xa)
}

pub fn request_model_flags(g: &Game, model: u32, flags: u16) -> bool {
    request_model_full(g, model, flags, 0)
}

pub fn request_model_full(g: &Game, model: u32, flags: u16, requester: u32) -> bool {
    let Some(mi) = model_info(g, model) else { return false };
    let (Some(kind), Some(asset)) = (read::<u8>(mi + crate::gd::MODEL_INFO_KIND), read::<u32>(mi + crate::gd::MODEL_INFO_ASSET)) else { return false };
    let store = match kind & 7 { 1 => crate::gd::STORE_KIND_1, 2 => crate::gd::STORE_KIND_2, 3 => crate::gd::DWD_STORE, _ => return false };
    let (Some(base), Some(mgr)) = (read::<u32>(g.base + store + 8), read::<u64>(g.base + crate::gd::STREAMING_MANAGER)) else { return false };
    if asset & 0x3f_ffff == 0x3f_ffff || !ptr_ok(mgr) {
        return false;
    }
    #[repr(C)]
    struct List { items: *const u32, count: u32 }
    let idx = [base + (asset & 0x3f_ffff)];
    let list = List { items: idx.as_ptr(), count: 1 };
    let request: unsafe extern "system" fn(u64, *const List, u16, u32) = unsafe { std::mem::transmute(g.base + crate::gd::STREAMING_REQUEST_LIST) };
    unsafe { request(mgr, &list, flags, requester) };
    static LOGGED: std::sync::Mutex<Option<std::collections::HashSet<u32>>> = std::sync::Mutex::new(None);
    if LOGGED.lock().is_ok_and(|mut s| s.get_or_insert_with(Default::default).insert(model)) {
        log!("spawn: requested model {model:#x} (stream index {:#x}, flags {flags:#x})", idx[0]);
    }
    true
}

pub static TRACE_COMPONENTS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn component_count(g: &Game, ent: u64) -> (usize, u32) {
    let h = read::<u32>(ent + crate::gd::ENTITY_HANDLE).unwrap_or(0);
    let rec = g.base + crate::gd::ENTITY_POOL_RECORDS + u64::from((h >> 17) & 0x1f) * crate::gd::COMPONENT_TABLE_RECORD_SIZE;
    let cnt = read::<u32>(rec + crate::gd::COMPONENT_TABLE_COLUMNS).unwrap_or(0);
    let map = read::<u64>(rec + crate::gd::COMPONENT_TABLE_SLOT_MAP).unwrap_or(0);
    ((0..cnt).filter(|&c| read::<u16>(map + u64::from((h & 0x1ffff) * cnt + c) * 2).is_some_and(|w| w != 0xffff)).count(), cnt)
}

fn spawn_model_now(g: &Game, model: u32, world: [f32; 3], dir: [f32; 2]) -> Option<u64> {
    if !model_loaded(g, model) {
        log!("spawn: model {model:#x} is not loaded; not spawned");
        return None;
    }
    let keep = keep_alive(g)?;
    let fl = dir[0].hypot(dir[1]).max(1e-3);
    let d = [-dir[0] / fl, -dir[1] / fl];
    let rows = [[d[1], -d[0], 0.0, 0.0], [d[0], d[1], 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [world[0], world[1], world[2], 0.0]];
    let p = Plan { base: g.base, donor: 0, model, kind: 0xd, matrices: vec![rows] };
    let obj = unsafe { build(&p, &rows) };
    if obj == 0 {
        log!("spawn: create of model {model:#x} returned null");
        return None;
    }
    remember(obj);
    let trace = |step: &str| if TRACE_COMPONENTS.load(std::sync::atomic::Ordering::Relaxed) { log!("spawn: components after {step}: {:?}", component_count(g, obj)) };
    trace("create");
    #[repr(C, align(16))]
    struct M([[f32; 4]; 4]);
    let m = M([rows[0], rows[1], rows[2], pack(world)]);
    type PlaceFn = unsafe extern "system" fn(u64, *const u8, u32, u32, u32);
    unsafe {
        let place: PlaceFn = std::mem::transmute(g.base + PLACE);
        let add: unsafe extern "system" fn(u64, u32, u32, u32) = std::mem::transmute(g.base + WORLD_ADD);
        let phys: unsafe extern "system" fn(u64, u32) = std::mem::transmute(g.base + PHYSICS_ADD);
        place(obj, m.0.as_ptr().cast(), 1, 0, 0);
        if read::<u32>(obj + crate::gd::ENTITY_WORLD_LOCATION)? & 0xfffe != 0x7ffe {
            log!("spawn: {obj:#x} was already in the world; left alone");
            return None;
        }
        trace("place");
        add(obj, OUTDOORS, 1, 1);
        trace("world add");
        phys(obj, 4);
        trace("physics");
        place(obj, m.0.as_ptr().cast(), 1, 1, 1);
        *((obj + crate::gd::ENTITY_OWNER_BITS) as *mut u32) = keep;
    }
    Some(obj)
}

pub fn spawn_ahead(g: &Game, ahead: f32) -> Option<u64> {
    let ped = player_ped(g).ok()?;
    let me = world_position(ped)?;
    let rot = read::<[[f32; 4]; 3]>(ped + crate::gd::ENTITY_MATRIX)?;
    let pool: u64 = read(g.base + g.build.offsets.entity_pools + OBJECT_POOL * 8).filter(|&p| ptr_ok(p))?;
    let (s, cap, flags, occ) = (read::<u64>(pool)?, read::<u32>(pool + crate::gd::POOL_CAPACITY)?, read::<u64>(pool + crate::gd::POOL_FLAGS)?, read::<u32>(pool + crate::gd::POOL_OCCUPIED)?);
    let ours = ours();
    let dist = |e: u64| world_position(e).map_or(f32::MAX, |p| (p[0] - me[0]).hypot(p[1] - me[1]));
    let donor = (0..u64::from(cap))
        .filter(|i| read::<u32>(flags + i * 4).unwrap_or(0) & occ == occ)
        .map(|i| s + i * crate::gd::ENTITY_SIZE)
        .filter(|&e| !ours.contains(&e) && read::<u16>(e + crate::gd::ENTITY_STATE) != Some(0xa) && read::<u64>(e + crate::gd::ENTITY_PTR_38).unwrap_or(0) != 0 && read::<u64>(e + crate::gd::ENTITY_PTR_28).unwrap_or(0) != 0)
        .filter(|&e| (0.3..2.5).contains(&radius_of(e)) && dist(e) > 1.0)
        .min_by(|&a, &b| dist(a).total_cmp(&dist(b)))?;
    let model = model_index(donor)?;
    let at = [me[0] + rot[1][0] * ahead, me[1] + rot[1][1] * ahead, me[2] - GROUND_BELOW_PLAYER_M];
    let obj = spawn_model(g, model, at, [-rot[1][0], -rot[1][1]])?;
    log!("F11: spawned {obj:#x} (model {model:#x} of {donor:#x}, radius {:.1}) at ({:.1}, {:.1}, {:.1})", radius_of(donor), at[0], at[1], at[2]);
    Some(obj)
}

pub fn teleport(g: &Game, ent: u64, world: [f32; 3]) -> bool {
    let at = crate::scriptthread::v3(world);
    if crate::scriptthread::entity_cmd(g.base, ent, crate::gd::SET_ENTITY_COORDS, &[at[0], at[1], 0, 1, 1, 0, u64::from((-1.0f32).to_bits())]).is_some() {
        return true;
    }
    let Some(rot) = read::<[[f32; 4]; 3]>(ent + crate::gd::ENTITY_MATRIX) else { return false };
    let g = *g;
    crate::gamethread::call(move || {
        #[repr(C, align(16))]
        struct M([[f32; 4]; 4]);
        let m = M([rot[0], rot[1], rot[2], pack(world)]);
        type PlaceFn = unsafe extern "system" fn(u64, *const u8, u32, u32, u32);
        let place: PlaceFn = unsafe { std::mem::transmute(g.base + PLACE) };
        unsafe { place(ent, m.0.as_ptr().cast(), 1, 1, 1) };
    })
    .is_some()
}

pub fn spawn_centered(g: &Game, model: u32, centre: [f32; 2], bottom: f32, dir: [f32; 2]) -> Option<u64> {
    let mi = model_info(g, model)?;
    let (lo, hi) = (read::<[f32; 3]>(mi + crate::gd::MODEL_INFO_BOX_MIN)?, read::<[f32; 3]>(mi + crate::gd::MODEL_INFO_BOX_MAX)?);
    let n = dir[0].hypot(dir[1]).max(1e-3);
    let d = [-dir[0] / n, -dir[1] / n];
    let (cx, cy) = ((lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0);
    let off = [cx * d[1] + cy * d[0], -cx * d[0] + cy * d[1]];
    spawn_model(g, model, [centre[0] - off[0], centre[1] - off[1], bottom - lo[2]], dir)
}

pub fn ensure_loaded(g: &Game, model: u32) -> bool {
    if model_loaded(g, model) {
        return true;
    }
    let gg = *g;
    let t = std::time::Instant::now();
    while !model_loaded(g, model) {
        crate::gamethread::call(move || request_model_full(&gg, model, 5, 1));
        if t.elapsed() > std::time::Duration::from_secs(5) || !crate::nap(std::time::Duration::from_millis(100)) {
            return false;
        }
    }
    true
}

pub fn spawn_vehicle(g: &Game, model: u32, world: [f32; 3], dir: [f32; 2], owner: u32) -> Option<u64> {
    if !ensure_loaded(g, model) {
        log!("spawn: vehicle model {model:#x} did not load");
        return None;
    }
    let g = *g;
    let hash = model_info(&g, model).and_then(|mi| read::<u64>(mi + crate::gd::MODEL_INFO_MODEL_HASH)).unwrap_or(0);
    if crashed_before(hash) {
        return None;
    }
    journal(&format!("try {hash:016x}"));
    let v = crate::gamethread::call(move || unsafe {
        let factory: unsafe extern "system" fn(u32, u32) -> u64 = std::mem::transmute(g.base + crate::gd::VEHICLE_FACTORY);
        let veh = factory(model, owner);
        if veh == 0 {
            return 0;
        }
        let set_model: unsafe extern "system" fn(u64, u32) = std::mem::transmute(read::<u64>(read::<u64>(veh).unwrap_or(0) + crate::gd::ENTITY_VT_SET_MODEL).unwrap_or(0));
        set_model(veh, model);
        let mgr = read::<u64>(g.base + crate::gd::WORLD_ENTITY_MANAGER).unwrap_or(0);
        if ptr_ok(mgr) {
            let register: unsafe extern "system" fn(u64, u64) = std::mem::transmute(g.base + crate::gd::VEHICLE_REGISTER);
            register(mgr, veh);
        }
        let n = dir[0].hypot(dir[1]).max(1e-3);
        let d = [dir[0] / n, dir[1] / n];
        #[repr(C, align(16))]
        struct M([[f32; 4]; 4]);
        let m = M([[d[1], -d[0], 0.0, 0.0], [d[0], d[1], 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], pack(world)]);
        type PlaceFn = unsafe extern "system" fn(u64, *const u8, u32, u32, u32);
        let place: PlaceFn = std::mem::transmute(g.base + PLACE);
        let add: unsafe extern "system" fn(u64, u32, u32, u32) = std::mem::transmute(g.base + WORLD_ADD);
        let phys: unsafe extern "system" fn(u64, u32) = std::mem::transmute(g.base + PHYSICS_ADD);
        place(veh, m.0.as_ptr().cast(), 1, 0, 0);
        if read::<u32>(veh + crate::gd::ENTITY_WORLD_LOCATION).unwrap_or(0) & 0xfffe == 0x7ffe {
            add(veh, OUTDOORS, 1, 1);
        }
        let _ = phys;
        place(veh, m.0.as_ptr().cast(), 1, 0, 1);
        veh
    });
    journal(&format!("ok {hash:016x}"));
    v.filter(|&v| v != 0)
}

pub fn spawn_vehicle_desc(g: &Game, model: u32, world: [f32; 3], dir: [f32; 2], owner: u32, kind: u16) -> Option<u64> {
    if !ensure_loaded(g, model) {
        return None;
    }
    let g = *g;
    let hash = model_info(&g, model).and_then(|mi| read::<u64>(mi + crate::gd::MODEL_INFO_MODEL_HASH)).unwrap_or(0);
    journal(&format!("try {hash:016x}"));
    let v = crate::gamethread::call(move || unsafe {
        #[repr(C, align(16))]
        struct Desc([u8; 0x800]);
        let mut desc = Box::new(Desc([0; 0x800]));
        let p = desc.0.as_mut_ptr();
        *(p.add(crate::gd::VEHICLE_DESC_MODEL as usize) as *mut u32) = model;
        *(p.add(crate::gd::VEHICLE_DESC_OWNER as usize) as *mut u32) = owner;
        *(p.add(crate::gd::VEHICLE_DESC_KIND as usize) as *mut u16) = kind;
        let create: unsafe extern "system" fn(*mut u8) -> u64 = std::mem::transmute(g.base + crate::gd::VEHICLE_CREATE_FROM_DESC);
        let veh = create(p);
        log!("spawn: vehicle desc create -> {veh:#x}");
        if veh == 0 {
            return 0;
        }
        let n = dir[0].hypot(dir[1]).max(1e-3);
        let d = [dir[0] / n, dir[1] / n];
        #[repr(C, align(16))]
        struct M([[f32; 4]; 4]);
        let m = M([[d[1], -d[0], 0.0, 0.0], [d[0], d[1], 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], pack(world)]);
        type PlaceFn = unsafe extern "system" fn(u64, *const u8, u32, u32, u32);
        let place: PlaceFn = std::mem::transmute(g.base + PLACE);
        let add: unsafe extern "system" fn(u64, u32, u32, u32) = std::mem::transmute(g.base + WORLD_ADD);
        let phys: unsafe extern "system" fn(u64, u32) = std::mem::transmute(g.base + PHYSICS_ADD);
        place(veh, m.0.as_ptr().cast(), 1, 0, 0);
        if read::<u32>(veh + crate::gd::ENTITY_WORLD_LOCATION).unwrap_or(0) & 0xfffe == 0x7ffe {
            add(veh, OUTDOORS, 1, 1);
        }
        log!("spawn: vehicle in world, +0x28 {:#x} +0x38 {:#x}; physics next", read::<u64>(veh + crate::gd::ENTITY_PTR_28).unwrap_or(0), read::<u64>(veh + crate::gd::ENTITY_PTR_38).unwrap_or(0));
        phys(veh, 4);
        place(veh, m.0.as_ptr().cast(), 1, 1, 1);
        veh
    });
    journal(&format!("ok {hash:016x}"));
    v.filter(|&v| v != 0)
}

const ARCHETYPE_STREAM_BASE: u32 = 0x0012_ad14;

pub fn request_archetype(g: &Game, model: u32) -> bool {
    let Some(mi) = model_info(g, model) else { return false };
    let Some(id) = read::<u32>(mi + crate::gd::MODEL_INFO_INDEX) else { return false };
    let Some(mgr) = read::<u64>(g.base + crate::gd::STREAMING_MANAGER).filter(|&m| ptr_ok(m)) else { return false };
    #[repr(C)]
    struct List { items: *const u32, count: u32 }
    let idx = [ARCHETYPE_STREAM_BASE + (id & 0xffff)];
    let list = List { items: idx.as_ptr(), count: 1 };
    let request: unsafe extern "system" fn(u64, *const List, u16, u32) = unsafe { std::mem::transmute(g.base + crate::gd::STREAMING_REQUEST_LIST) };
    unsafe { request(mgr, &list, 0x23, 1) };
    log!("spawn: requested archetype of model {model:#x} (stream index {:#x})", idx[0]);
    true
}

pub fn vehicle_model_ready(g: &Game, model: u32) -> bool {
    let Some(mi) = model_info(g, model) else { return false };
    read::<u8>(mi + crate::gd::MODEL_INFO_KIND).is_some_and(|k| k & 8 != 0)
        && read::<u64>(mi + crate::gd::MODEL_INFO_VEHICLE_STRUCT).filter(|&p| ptr_ok(p)).and_then(read::<u64>).is_some_and(|p| p != 0)
}

pub static VEHICLE_KIND: std::sync::Mutex<(u64, u16)> = std::sync::Mutex::new((0x0000_0007_0000_0005, 6));

pub static SKIP_DEFAULT: std::sync::Mutex<Option<usize>> = std::sync::Mutex::new(None);

pub static OLD_PHYS_MODE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(4);
pub static OLD_PARAMS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
const VEHICLE_DESC_TAIL: [u32; 52] = [0x0b00aeca, 0x0000000a, 0x00000005, 0xfffcffff, 0x00000000, 0x00000009, 0x00000000, 0x00000000, 0xbf689fcf, 0xbed5bf40, 0x00000000, 0x00000000, 0x3ed53b57, 0xbf681040, 0xbd89707a, 0x00000000, 0x3ce58286, 0xbd79c775, 0x3f7f6203, 0x00000000, 0xc5076daa, 0xc59df941, 0x413299a2, 0x4083851f, 0x00000000, 0x00000000, 0x41f7b700, 0x00005756, 0x0001ffff, 0x00000001, 0x41e1620f, 0x00007ffb, 0xffffffff, 0xffffffff, 0xaa000000, 0xffffffff, 0x13709c00, 0x01000000, 0xa9000000, 0xffffffff, 0xffffffff, 0x00000000, 0x00000000, 0x00007ffb, 0xc397380e, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x000a001f, 0x000001ff];

pub static DESC_EXTRA: std::sync::Mutex<Vec<(usize, u32)>> = std::sync::Mutex::new(Vec::new());

const VEHICLE_PARAMS_DEFAULTS: &[(usize, u32, usize)] = &[
    (crate::gd::VEHICLE_DESC_DEFAULT_730 as usize, 0x10, 2), (crate::gd::VEHICLE_DESC_DEFAULT_691 as usize, 1, 1), (crate::gd::VEHICLE_DESC_DEFAULT_693 as usize, 0, 1), (crate::gd::VEHICLE_DESC_DEFAULT_694 as usize, 0, 1), (crate::gd::VEHICLE_DESC_DEFAULT_696 as usize, 1, 1), (crate::gd::VEHICLE_DESC_DEFAULT_6E0 as usize, 6, 1), (crate::gd::VEHICLE_DESC_DEFAULT_2D8 as usize, u32::MAX, 4), (crate::gd::VEHICLE_DESC_DEFAULT_2DC as usize, 0, 4),
    (crate::gd::VEHICLE_DESC_DEFAULT_098 as usize, 0, 4), (crate::gd::VEHICLE_DESC_DEFAULT_09D as usize, 0, 1), (crate::gd::VEHICLE_DESC_DEFAULT_6C4 as usize, 0, 1), (crate::gd::VEHICLE_DESC_DEFAULT_6C6 as usize, 1, 1), (crate::gd::VEHICLE_DESC_VARIATION_120 as usize, 0, 4), (crate::gd::VEHICLE_DESC_HOLDER as usize, 0, 4), (crate::gd::VEHICLE_DESC_DEFAULT_0DC as usize, 0, 4), (crate::gd::VEHICLE_DESC_DEFAULT_6D6 as usize, 0, 1),
    (crate::gd::VEHICLE_DESC_DEFAULT_6D8 as usize, 0, 4), (crate::gd::VEHICLE_DESC_DEFAULT_6D7 as usize, 0, 1), (crate::gd::VEHICLE_DESC_DEFAULT_695 as usize, 1, 1), (crate::gd::VEHICLE_DESC_DEFAULT_277 as usize, 1, 1),
];

pub fn spawn_vehicle_real(g: &Game, model: u32, world: [f32; 3], dir: [f32; 2]) -> Option<u64> {
    if !ensure_loaded(g, model) {
        return None;
    }
    let mi = model_info(g, model)?;
    let id = read::<u32>(mi + crate::gd::MODEL_INFO_INDEX)?;
    let hash = read::<u64>(mi + crate::gd::MODEL_INFO_MODEL_HASH).unwrap_or(0);
    let g = *g;
    journal(&format!("try {hash:016x}"));
    crate::gamethread::call(move || request_archetype(&g, model));
    if !vehicle_model_ready(&g, model) {
        let t = std::time::Instant::now();
        while !vehicle_model_ready(&g, model) && t.elapsed() < std::time::Duration::from_secs(20) {
            crate::gamethread::call(move || request_archetype(&g, model));
            if !crate::nap(std::time::Duration::from_millis(500)) {
                break;
            }
        }
        log!("spawn: vehicle model {model:#x} ready after archetype request: {}", vehicle_model_ready(&g, model));
        if !vehicle_model_ready(&g, model) {
            journal(&format!("ok {hash:016x}"));
            return None;
        }
    }
    let ready = |mi: u64| read::<u64>(mi + crate::gd::MODEL_INFO_VEHICLE_STRUCT).filter(|&p| ptr_ok(p)).and_then(read::<u64>).is_some_and(|p| p != 0);
    if !ready(mi) {
        crate::gamethread::call(move || unsafe {
            let setup: unsafe extern "system" fn(u64) = std::mem::transmute(read::<u64>(read::<u64>(mi).unwrap_or(0) + crate::gd::MODEL_INFO_VT_SETUP).unwrap_or(0));
            setup(mi);
        });
        log!("spawn: vehicle model {model:#x} set up: {}", ready(mi));
        if !ready(mi) {
            journal(&format!("ok {hash:016x}"));
            return None;
        }
    }
    #[repr(C, align(32))]
    struct Desc([u8; 0x800]);
    let desc_at = Box::leak(Box::new(Desc([0; 0x800]))).0.as_mut_ptr() as u64;
    let spawn_def = SPAWN_ITEM.lock().unwrap().take().and_then(|i| item_defs(&g).get(&i).copied());
    let chosen = PRESET.load(std::sync::atomic::Ordering::Relaxed);
    if chosen != 0 && !preset_hashes(&g).contains(&chosen) {
        PRESET.store(0, std::sync::atomic::Ordering::Relaxed);
        log!("spawn: preset {chosen:#x} is not in the preset registry; not used");
    }
    let v = crate::gamethread::call(move || unsafe {
        let pp = desc_at as *mut u8;
        let old = OLD_PARAMS.load(std::sync::atomic::Ordering::Relaxed);
        if old {
            std::ptr::copy_nonoverlapping(VEHICLE_DESC_TAIL.as_ptr().cast::<u8>(), pp.add(crate::gd::VEHICLE_DESC_MODEL as usize), crate::gd::VEHICLE_DESC_TAIL_SIZE as usize);
            *(pp.add(crate::gd::VEHICLE_DESC_MODEL as usize) as *mut u32) = id;
        } else {
        let ctor: unsafe extern "system" fn(*mut u8) = std::mem::transmute(g.base + crate::gd::VEH_PARAMS_CTOR);
        ctor(pp);
        let skip = *SKIP_DEFAULT.lock().unwrap();
        for &(off, v, len) in VEHICLE_PARAMS_DEFAULTS.iter().filter(|d| Some(d.0) != skip) {
            std::ptr::copy_nonoverlapping(v.to_le_bytes().as_ptr(), pp.add(off), len);
        }
        *(pp.add(crate::gd::VEHICLE_DESC_MODEL as usize) as *mut u32) = id;
        }
        for &(off, v) in DESC_EXTRA.lock().unwrap().iter() {
            *(pp.add(off) as *mut u32) = v;
        }
        for &(off, v) in DESC_EXTRA.lock().unwrap().iter() {
            *(pp.add(off) as *mut u32) = v;
        }
        let (kind, etype) = if old { (0x0000_0005_0000_000a, 9) } else { *VEHICLE_KIND.lock().unwrap() };
        *(pp.add(crate::gd::VEHICLE_DESC_OWNER as usize) as *mut u64) = kind;
        *(pp.add(crate::gd::VEHICLE_DESC_KIND as usize) as *mut u16) = etype;
        let n = dir[0].hypot(dir[1]).max(1e-3);
        let d = [dir[0] / n, dir[1] / n];
        let rows: [[f32; 4]; 4] = [[d[1], -d[0], 0.0, 0.0], [d[0], d[1], 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [world[0], world[1], world[2], 0.0]];
        std::ptr::copy_nonoverlapping(rows.as_ptr().cast::<u8>(), pp.add(crate::gd::VEHICLE_DESC_MATRIX as usize), 64);
        if old {
            *(pp.add(crate::gd::VEHICLE_DESC_POSITION as usize) as *mut [f32; 4]) = [world[0], world[1], world[2], 4.0];
        } else {
            let counter = (g.base + crate::gd::VEHICLE_COUNTER) as *mut u32;
            *counter = (*counter).wrapping_add(1);
            *(pp.add(crate::gd::VEHICLE_DESC_COUNTER as usize) as *mut u32) = *counter;
            if GEN_VARIATION.load(std::sync::atomic::Ordering::Relaxed) {
                *(pp.add(crate::gd::VEHICLE_DESC_POSITION as usize) as *mut [f32; 4]) = [world[0], world[1], world[2], 4.0];
                *(pp.add(crate::gd::VEHICLE_DESC_POP_69C as usize) as *mut u32) = 0x5756;
                *pp.add(crate::gd::VEHICLE_DESC_POP_6FD as usize) = 1;
                let generate: unsafe extern "system" fn(*mut u8) = std::mem::transmute(g.base + crate::gd::POPULATION_GENERATE);
                generate(pp);
                let preset = PRESET.swap(0, std::sync::atomic::Ordering::Relaxed);
                if preset != 0 {
                    *(pp.add(crate::gd::VEHICLE_DESC_HOLDER as usize) as *mut u32) = preset;
                }
                LAST_PRESET.store(*(pp.add(crate::gd::VEHICLE_DESC_HOLDER as usize) as *const u32), std::sync::atomic::Ordering::Relaxed);
                for (k, v) in HOLDER_SET.lock().unwrap().drain(..) {
                    *(pp.add(crate::gd::VEHICLE_DESC_HOLDER as usize + 8 * k) as *mut u64) = v;
                }
                let pairs: Vec<String> = (0..9).map(|k| format!("{:x}", *(pp.add(crate::gd::VEHICLE_DESC_HOLDER as usize + 8 * k) as *const u64))).collect();
                log!("spawn: holder {}", pairs.join(" "));
                let build: unsafe extern "system" fn(*mut u8, u32, f32, f32) -> u8 = std::mem::transmute(g.base + crate::gd::VARIATION_BUILD);
                let ok = build(pp.add(crate::gd::VEHICLE_DESC_HOLDER as usize), 0x21, 0.0, 0.0);
                log!("spawn: variation resource {ok} at +0x130 = {:#x}", *(pp.add(crate::gd::VEHICLE_DESC_RESOURCE as usize) as *const u64));
                let res = *(pp.add(crate::gd::VEHICLE_DESC_RESOURCE as usize) as *const u64);
                if let Some((from, to)) = RES_ITEM.lock().unwrap().take() {
                    let n = read::<u32>(res + crate::gd::RESOURCE_ARRAY_COUNT + crate::gd::RESOURCE_ARRAY_4_OFFSET).unwrap_or(0).min(256);
                    let a = read::<u64>(res + crate::gd::RESOURCE_ARRAY_DATA + crate::gd::RESOURCE_ARRAY_4_OFFSET).unwrap_or(0);
                    let mut hit = 0;
                    for i in (1..u64::from(n)).step_by(2) {
                        if read::<u32>(a + 8 * i) == Some(from) {
                            *((a + 8 * i) as *mut u32) = to;
                            hit += 1;
                        }
                    }
                    log!("spawn: resource item {from:#x} -> {to:#x}: {hit}");
                }
                for k in 0..4u64 {
                    let n = read::<u32>(res + crate::gd::RESOURCE_ARRAY_COUNT + crate::gd::RESOURCE_ARRAY_STRIDE * k).unwrap_or(0).min(48);
                    let a = read::<u64>(res + crate::gd::RESOURCE_ARRAY_DATA + crate::gd::RESOURCE_ARRAY_STRIDE * k).unwrap_or(0);
                    let v: Vec<String> = (0..u64::from(n)).map(|i| format!("{:x}", read::<u64>(a + 8 * i).unwrap_or(0))).collect();
                    log!("spawn: resource arr{k} n={n}: {}", v.join(" "));
                }
                log!("spawn: variation generated (+0xd8 {:#x}, +0x120 {:#x})", *(pp.add(crate::gd::VEHICLE_DESC_HOLDER as usize) as *const u32), *(pp.add(crate::gd::VEHICLE_DESC_VARIATION_120 as usize) as *const u32));
            } else {
                *pp.add(crate::gd::VEHICLE_DESC_FLAG_129 as usize) = 0;
            }
        }
        let p = pp;
        log!("spawn: params at {:#x}", p as u64);
        let create: unsafe extern "system" fn(*mut u8) -> u64 = std::mem::transmute(g.base + crate::gd::VEHICLE_CREATE_FROM_DESC);
        let veh = create(p);
        log!("spawn: real-path vehicle create -> {veh:#x}");
        if veh == 0 {
            return 0;
        }
        if let Some(def) = spawn_def {
            let comp_of: unsafe extern "system" fn(u32) -> u64 = std::mem::transmute(g.base + crate::gd::VEHICLE_APPEARANCE_COMPONENT);
            let comp = comp_of(read::<u32>(veh + crate::gd::ENTITY_HANDLE).unwrap_or(0));
            if ptr_ok(comp) {
                let install: unsafe extern "system" fn(u64, u64, u32, u32) -> u64 = std::mem::transmute(g.base + crate::gd::COMPONENT_INSTALL_DEF);
                install(comp, def, 0, 0);
            }
            log!("spawn: item def {def:#x} installed before setup (component {comp:#x})");
        }
        let mgr = read::<u64>(g.base + crate::gd::WORLD_ENTITY_MANAGER).unwrap_or(0);
        let queue: unsafe extern "system" fn(u64, u64, *mut u8, i32) -> u8 = std::mem::transmute(g.base + crate::gd::WORLD_QUEUE_ADD);
        let q = queue(mgr, veh, p, -1);
        log!("spawn: queued for setup: {q}");
        veh
    });
    if let Some(veh) = v.filter(|&v| v != 0)
        && WATCH_LIST.swap(false, std::sync::atomic::Ordering::Relaxed)
    {
        let gg = g;
        let comp = crate::gamethread::call(move || unsafe {
            let comp_of: unsafe extern "system" fn(u32) -> u64 = std::mem::transmute(gg.base + crate::gd::VEHICLE_APPEARANCE_COMPONENT);
            comp_of(read::<u32>(veh + crate::gd::ENTITY_HANDLE).unwrap_or(0))
        })
        .unwrap_or(0);
        log!("spawn: watching list of comp {comp:#x} (+0x300..+0x310)");
    }
    journal(&format!("ok {hash:016x}"));
    v.filter(|&v| v != 0)
}

pub fn vehicle_to_world(g: &Game, veh: u64, world: [f32; 3], dir: [f32; 2]) -> bool {
    let ok = to_world(g, veh, world, dir);
    let base = g.base;
    let before = crate::scriptthread::call(move || {
        let h = crate::scriptthread::handle_of(base, veh);
        let (mut cap, mut lvl) = (0f32, 0f32);
        crate::scriptthread::native(crate::toggles::GET_PETROL_CAPACITY_AND_LEVEL, &[h[0], h[1], &mut cap as *mut f32 as u64, &mut lvl as *mut f32 as u64]);
        crate::scriptthread::native(crate::gd::SET_PETROL_LEVEL_FRACTION, &[h[0], h[1], u64::from(1.0f32.to_bits())]);
        (lvl, cap)
    });
    log!("spawn: {veh:#x} tank before filling {before:?}");
    ok
}

fn to_world(g: &Game, veh: u64, _world: [f32; 3], _dir: [f32; 2]) -> bool {
    if OLD_PARAMS.load(std::sync::atomic::Ordering::Relaxed) {
        let g = *g;
        return crate::gamethread::call(move || unsafe {
            let n = _dir[0].hypot(_dir[1]).max(1e-3);
            let d = [_dir[0] / n, _dir[1] / n];
            #[repr(C, align(16))]
            struct M([[f32; 4]; 4]);
            let m = M([[d[1], -d[0], 0.0, 0.0], [d[0], d[1], 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], pack(_world)]);
            let place: unsafe extern "system" fn(u64, *const u8, u32, u32, u32) = std::mem::transmute(g.base + PLACE);
            let add: unsafe extern "system" fn(u64, u32, u32, u32) = std::mem::transmute(g.base + WORLD_ADD);
            let phys: unsafe extern "system" fn(u64, u32) = std::mem::transmute(g.base + PHYSICS_ADD);
            place(veh, m.0.as_ptr().cast(), 1, 0, 0);
            if read::<u32>(veh + crate::gd::ENTITY_WORLD_LOCATION).unwrap_or(0) & 0xfffe == 0x7ffe {
                add(veh, OUTDOORS, 1, 1);
            }
            phys(veh, OLD_PHYS_MODE.load(std::sync::atomic::Ordering::Relaxed));
            place(veh, m.0.as_ptr().cast(), 1, 1, 1);
            LAST_VEHICLE.store(veh, std::sync::atomic::Ordering::Relaxed);
        })
        .is_some();
    }
    let g = *g;
    crate::gamethread::call(move || unsafe {
        let loc = read::<u32>(g.base + crate::gd::WORLD_DEFAULT_LOCATION).unwrap_or(OUTDOORS);
        let add: unsafe extern "system" fn(u64, u32, u8, u8) -> u64 = std::mem::transmute(g.base + WORLD_ADD);
        add(veh, loc, 0, 0);
        let wake: unsafe extern "system" fn(u64, u64) = std::mem::transmute(g.base + crate::gd::PHYS_WAKE);
        wake(veh, g.base + crate::gd::PHYSICS_WORLD);
        log!("spawn: vehicle {veh:#x} in world {:#x}, woken", read::<u32>(veh + crate::gd::ENTITY_WORLD_LOCATION).unwrap_or(0));
        LAST_VEHICLE.store(veh, std::sync::atomic::Ordering::Relaxed);
        SPAWNED_VEHICLES.lock().unwrap().push(veh);
    })
    .is_some()
}

pub fn waypoint(_g: &Game) -> Option<[f32; 2]> {
    use crate::scriptthread::{GET_WAYPOINT_COORDS, IS_WAYPOINT_ACTIVE, native, to_v3};
    crate::scriptthread::call(|| {
        if native(IS_WAYPOINT_ACTIVE, &[])?[0] & 0xff == 0 {
            return None;
        }
        let v = to_v3(&native(GET_WAYPOINT_COORDS, &[])?);
        (v[0].is_finite() && v[1].is_finite()).then_some([v[0], v[1]])
    })
    .flatten()
}

pub const MISSION_GPS_SLOTS: [u64; 3] = [1, 2, 3];

pub fn route_end(slots: &[u64]) -> Option<[f32; 3]> {
    use crate::scriptthread::native;
    let slots = slots.to_vec();
    crate::scriptthread::call(move || {
        let slot = *slots.iter().find(|&&s| native(crate::gd::HAS_ROUTE_IN_GPS_SLOT, &[s]).is_some_and(|r| r[0] & 0xff != 0))?;
        let (mut dist, mut at, mut dir) = (u64::from((-0.001f32).to_bits()), [0u64; 4], [0u64; 4]);
        native(crate::gd::_GET_LAST_END_POINT_OF_ROUTE_IN_GPS_SLOT, &[slot, &raw mut dist as u64, at.as_mut_ptr() as u64, dir.as_mut_ptr() as u64, 1])?;
        let v = crate::scriptthread::to_v3(&at);
        (v.iter().all(|c| c.is_finite()) && v != [0.0; 3]).then_some(v)
    })
    .flatten()
}

pub fn ground_z(g: &Game, x: f32, y: f32, from_z: f32) -> Option<f32> {
    let at = crate::scriptthread::v3([x, y, from_z]);
    let probed = crate::scriptthread::call(move || {
        let (mut z, mut n) = (0u64, [0u64; 4]);
        let hit = crate::scriptthread::native(crate::gd::GET_GROUND_Z_AND_NORMAL, &[at[0], at[1], &raw mut z as u64, n.as_mut_ptr() as u64])?[0] & 0xff != 0;
        let z = f32::from_bits(z as u32);
        (hit && z.is_finite()).then_some(z)
    })
    .flatten();
    if probed.is_some() {
        return probed;
    }
    log!("ground ({x:.0}, {y:.0}): no ground from the command, engine probe");
    let g = *g;
    crate::gamethread::call(move || unsafe {
        #[repr(C, align(16))]
        struct F4([f32; 4]);
        let pos = F4([x, y, from_z, 0.0]);
        let (mut z, mut n) = (0.0f32, F4([0.0; 4]));
        let probe: unsafe extern "system" fn(*const F4, *mut f32, *mut F4) -> bool = std::mem::transmute(g.base + crate::gd::GROUND_PROBE);
        if probe(&pos, &mut z, &mut n) && z.is_finite() {
            return Some(z);
        }
        let height: unsafe extern "system" fn(f32, f32) -> f32 = std::mem::transmute(g.base + crate::gd::HEIGHTMAP_HEIGHT);
        let h = height(x, y);
        (h != 0.0 && h.is_finite()).then_some(h)
    })
    .flatten()
}

pub static WATCH_VARIATION: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub static WATCH_LIST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub static GEN_VARIATION: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

pub static PRESET: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub fn install_items(g: &Game, veh: u64, items: &[u32]) -> usize {
    let map = item_defs(g);
    let defs: Vec<u64> = items.iter().filter_map(|i| map.get(i).copied()).collect();
    let g = *g;
    let n = defs.len();
    crate::gamethread::call(move || unsafe {
        let comp_of: unsafe extern "system" fn(u32) -> u64 = std::mem::transmute(g.base + crate::gd::VEHICLE_APPEARANCE_COMPONENT);
        let comp = comp_of(read::<u32>(veh + crate::gd::ENTITY_HANDLE).unwrap_or(0));
        if !ptr_ok(comp) {
            return 0;
        }
        let install: unsafe extern "system" fn(u64, u64, u32, u32) -> u64 = std::mem::transmute(g.base + crate::gd::COMPONENT_INSTALL_DEF);
        for (k, &d) in defs.iter().enumerate() {
            install(comp, d, u32::from(k + 1 < defs.len()), 0);
        }
        log!("install_items: {} of {} items on {veh:#x}", defs.len(), n);
        defs.len()
    })
    .unwrap_or(0)
}

pub fn install_item(g: &Game, veh: u64, item: u32) -> bool {
    let Some(&def) = item_defs(g).get(&item) else {
        log!("install_item {item:#x}: not in the item registry");
        return false;
    };
    let g = *g;
    crate::gamethread::call(move || unsafe {
        let comp_of: unsafe extern "system" fn(u32) -> u64 = std::mem::transmute(g.base + crate::gd::VEHICLE_APPEARANCE_COMPONENT);
        let comp = comp_of(read::<u32>(veh + crate::gd::ENTITY_HANDLE).unwrap_or(0));
        if !ptr_ok(comp) {
            return false;
        }
        let (n, list) = (read::<u32>(comp + crate::gd::APPEARANCE_COUNT).unwrap_or(0), read::<u64>(comp + crate::gd::APPEARANCE_LIST).unwrap_or(0));
        if (0..u64::from(n.min(512))).any(|i| read::<u64>(list + 8 * i) == Some(def)) {
            log!("install_item {item:#x}: already on {veh:#x}");
            return true;
        }
        let install: unsafe extern "system" fn(u64, u64, u32, u32) -> u64 = std::mem::transmute(g.base + crate::gd::COMPONENT_INSTALL_DEF);
        install(comp, def, 0, 0);
        log!("install_item {item:#x}: def {def:#x} on {veh:#x}");
        true
    })
    .unwrap_or(false)
}

fn preset_hashes(g: &Game) -> &'static std::collections::HashSet<u32> {
    static SET: std::sync::OnceLock<std::collections::HashSet<u32>> = std::sync::OnceLock::new();
    SET.get_or_init(|| {
        let reg = read::<u64>(g.base + crate::gd::VARIATION_REGISTRY).unwrap_or(0);
        let (n, offs, pool) = (read::<u32>(reg + crate::gd::REGISTRY_COUNT).unwrap_or(0), read::<u64>(reg + crate::gd::REGISTRY_OFFSETS).unwrap_or(0), read::<u64>(g.base + crate::gd::ITEM_DEF_POOL).unwrap_or(0));
        (0..u64::from(n.min(100_000)))
            .filter_map(|i| read::<u32>(offs + 4 * i).filter(|&o| o != 0))
            .filter_map(|o| read::<u32>(pool + u64::from(o) + crate::gd::ITEM_DEF_HASH))
            .collect()
    })
}

pub(crate) fn item_defs(g: &Game) -> &'static std::collections::HashMap<u32, u64> {
    static MAP: std::sync::OnceLock<std::collections::HashMap<u32, u64>> = std::sync::OnceLock::new();
    MAP.get_or_init(|| {
        let reg = read::<u64>(g.base + crate::gd::ITEM_REGISTRY).unwrap_or(0);
        let (n, offs, pool) = (read::<u32>(reg + crate::gd::REGISTRY_COUNT).unwrap_or(0), read::<u64>(reg + crate::gd::REGISTRY_OFFSETS).unwrap_or(0), read::<u64>(g.base + crate::gd::ITEM_DEF_POOL).unwrap_or(0));
        let map: std::collections::HashMap<u32, u64> = (0..u64::from(n.min(200_000)))
            .filter_map(|i| read::<u32>(offs + 4 * i).filter(|&o| o != 0).map(|o| pool + u64::from(o)))
            .filter_map(|d| Some((read::<u32>(d + crate::gd::ITEM_DEF_HASH)?, d)))
            .collect();
        log!("item registry: {} items", map.len());
        map
    })
}

pub fn has_unique_variants(model_hash: u64) -> bool {
    static SET: std::sync::OnceLock<std::collections::HashSet<u64>> = std::sync::OnceLock::new();
    SET.get_or_init(|| {
        research_text("unique-variants.tsv").lines().chain(research_text("vehicle-presets.tsv").lines()).filter(|l| !l.starts_with('#')).filter_map(|l| u64::from_str_radix(l.split('\t').next()?, 16).ok()).collect()
    })
    .contains(&model_hash)
        || APPEARANCE.get().and_then(|m| m.get(&model_hash)).is_some_and(|l| l.iter().any(|&(_, s)| s == LIVERY_SLOT))
}

pub const LIVERY_SLOT: u32 = 0x805d_8f10;

pub const TRACKER_SLOT: u32 = 0x8c57_0222;

pub fn liveries(g: &Game, model_hash: u64) -> Vec<(u32, bool)> {
    let defs = item_defs(g);
    let Some(list) = appearance(g).get(&model_hash) else { return vec![] };
    let mut out: Vec<(u32, bool)> = Vec::new();
    for &(it, sl) in list {
        if sl != LIVERY_SLOT || out.iter().any(|x| x.0 == it) {
            continue;
        }
        let decal = defs.get(&it).is_some_and(|&d| {
            let (n, l) = (read::<u32>(d + crate::gd::APPEARANCE_DEF_ITEM_COUNT).unwrap_or(0), read::<u64>(d + crate::gd::APPEARANCE_DEF_ITEMS).unwrap_or(0));
            (0..u64::from(n.min(64))).any(|j| read::<u64>(l + 8 * j).and_then(|e| read::<u64>(e + crate::gd::APPEARANCE_ITEM_VALUE)).and_then(read::<u64>) == Some(g.base + crate::gd::DECAL_VTABLE))
        });
        out.push((it, decal));
    }
    out
}

fn research_text(name: &str) -> String {
    crate::props::data_text(name).unwrap_or_default()
}

pub fn unique_variants(g: &Game, model_hash: u64) -> Vec<(String, u32, bool)> {
    let want = format!("{model_hash:016x}");
    let rows = |file: &str, preset: bool| -> Vec<(String, u32, bool)> {
        research_text(file)
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| {
                let c: Vec<&str> = l.split('\t').collect();
                (c.len() >= 4 && c[0] == want).then(|| (c[2].to_string(), u32::from_str_radix(c[3], 16).unwrap_or(0), preset))
            })
            .collect()
    };
    let mut out = rows("vehicle-presets.tsv", true);
    preset_objects(g);
    let vs = VERSIONS.get().map_or(&[][..], |v| v.as_slice());
    out = out.into_iter().flat_map(|e| {
        let more: Vec<(String, u32, bool)> = vs.iter().filter(|v| v.0 == e.1).enumerate().map(|(k, v)| (format!("{} v{}", e.0, k + 2), v.1, true)).collect();
        std::iter::once(e).chain(more)
    }).collect();
    out.extend(street_looks(g, model_hash).into_iter().enumerate().map(|(k, id)| (format!("street: look {}", k + 1), id, true)));
    let names: std::collections::HashMap<u32, String> = research_text("liveries.tsv")
        .lines()
        .filter_map(|l| {
            let c: Vec<&str> = l.split('\t').collect();
            (c.len() >= 6 && c[0] == want && !c[5].starts_with("decal ") && !c[5].starts_with("paint ")).then(|| (u32::from_str_radix(c[2], 16).ok(), c[5].to_string())).and_then(|(i, n)| Some((i?, n)))
        })
        .collect();
    let lv = liveries(g, model_hash);
    for decal in [true, false] {
        let mut k = 0;
        for &(it, d) in lv.iter().filter(|x| x.1 == decal) {
            k += 1;
            let kind = if d { "decal" } else { "paint" };
            out.push((format!("{kind}: {}", names.get(&it).cloned().unwrap_or_else(|| format!("{kind} {k}"))), it, false));
        }
    }
    out.extend(rows("unique-variants.tsv", false));
    out
}

pub(crate) fn preset_objects(g: &Game) -> &'static std::collections::HashMap<u32, u64> {
    static MAP: std::sync::OnceLock<std::collections::HashMap<u32, u64>> = std::sync::OnceLock::new();
    MAP.get_or_init(|| {
        let vt = g.base + crate::gd::VEHICLE_PRESET_VTABLE;
        let mut map = std::collections::HashMap::new();
        let (mut street, mut versions) = (Vec::new(), Vec::new());
        scan_model_data(g, |o, q| {
            if q != vt {
                return;
            }
            match read::<u32>(o + crate::gd::PRESET_OBJ_NAME) {
                Some(0) => {
                    if let (Some(id), Some(spec), Some(n)) = (read::<u32>(o + crate::gd::PRESET_OBJ_ID), read::<u32>(o + crate::gd::PRESET_OBJ_SPEC), read::<u32>(o + crate::gd::PRESET_OBJ_ITEM_COUNT))
                        && spec != 0
                        && (1..512).contains(&n)
                    {
                        map.insert(id, o);
                        street.push((spec, id));
                    }
                }
                Some(name) => {
                    let parts = |o: u64| crate::mem::read_bytes(read::<u64>(o + crate::gd::PRESET_OBJ_ITEMS).unwrap_or(0), 4 * read::<u32>(o + crate::gd::PRESET_OBJ_ITEM_COUNT).unwrap_or(0).min(512) as usize);
                    match map.get(&name).copied() {
                        None => {
                            map.insert(name, o);
                        }
                        Some(first) if parts(first) != parts(o) => {
                            let seen: Vec<u64> = versions.iter().filter(|v: &&(u32, u32)| v.0 == name).filter_map(|v| map.get(&v.1).copied()).collect();
                            if !seen.iter().any(|&x| parts(x) == parts(o)) {
                                let key = name.wrapping_add((seen.len() as u32 + 1).wrapping_mul(0x9e37_79b9));
                                map.insert(key, o);
                                versions.push((name, key));
                            }
                        }
                        Some(_) => {}
                    }
                }
                None => {}
            }
        });
        street.sort_unstable();
        let _ = VERSIONS.set(versions);
        log!("vehicle presets: {} objects, {} unnamed", map.len(), street.len());
        let _ = STREET.set(street);
        map
    })
}

static VERSIONS: std::sync::OnceLock<Vec<(u32, u32)>> = std::sync::OnceLock::new();

static STREET: std::sync::OnceLock<Vec<(u32, u32)>> = std::sync::OnceLock::new();

pub fn street_looks(g: &Game, model_hash: u64) -> Vec<u32> {
    preset_objects(g);
    let specs: std::collections::HashSet<u32> = preset_values(g, model_hash).iter().filter_map(|(_, w)| w.get(3).copied()).collect();
    STREET.get().map_or_else(Vec::new, |l| l.iter().filter(|(s, _)| specs.contains(s)).map(|&(_, id)| id).collect())
}

fn model_data_ranges(g: &Game) -> Vec<(u64, u64)> {
    use windows_sys::Win32::System::Memory::{MEMORY_BASIC_INFORMATION, VirtualQuery};
    let query = |a: u64| {
        let mut mbi: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        (unsafe { VirtualQuery(a as *const _, &mut mbi, size_of::<MEMORY_BASIC_INFORMATION>()) } != 0).then_some(mbi)
    };
    let mut bases: Vec<u64> = Vec::new();
    for &d in item_defs(g).values() {
        let (n, l) = (read::<u32>(d + crate::gd::APPEARANCE_DEF_ITEM_COUNT).unwrap_or(0), read::<u64>(d + crate::gd::APPEARANCE_DEF_ITEMS).unwrap_or(0));
        for j in 0..u64::from(n.min(4)) {
            let Some(v) = read::<u64>(l + 8 * j).and_then(|e| read::<u64>(e + crate::gd::APPEARANCE_ITEM_VALUE)).filter(|&v| ptr_ok(v)) else { continue };
            if let Some(m) = query(v) {
                let ab = m.AllocationBase as u64;
                if !bases.contains(&ab) {
                    bases.push(ab);
                }
            }
        }
    }
    let mut out: Vec<(u64, u64)> = bases
        .into_iter()
        .filter_map(|ab| {
            let mut at = ab;
            while let Some(m) = query(at).filter(|m| m.AllocationBase as u64 == ab) {
                at = m.BaseAddress as u64 + (m.RegionSize as u64).max(0x1000);
            }
            (at > ab).then_some((ab, at))
        })
        .collect();
    out.sort_unstable();
    if out.is_empty() {
        out.push((0x1_0000_0000, 0x2_0000_0000));
    }
    let (lo, hi) = (out[0].0, out.iter().map(|r| r.1).max().unwrap_or(out[0].1));
    log!("model data: {} allocations with item values, span {:#x}..{:#x} ({} MB)", out.len(), lo, hi, (hi - lo) >> 20);
    vec![(lo, hi)]
}

fn scan_model_data(g: &Game, mut f: impl FnMut(u64, u64)) {
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_GUARD, PAGE_NOACCESS, VirtualQuery};
    static RANGES: std::sync::OnceLock<Vec<(u64, u64)>> = std::sync::OnceLock::new();
    for &(lo, hi) in RANGES.get_or_init(|| model_data_ranges(g)) {
        let mut at = lo;
        while at < hi {
            let mut mbi: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
            if unsafe { VirtualQuery(at as *const _, &mut mbi, size_of::<MEMORY_BASIC_INFORMATION>()) } == 0 {
                break;
            }
            let (rb, size) = (mbi.BaseAddress as u64, mbi.RegionSize as u64);
            if mbi.State == MEM_COMMIT && mbi.Protect & (PAGE_NOACCESS | PAGE_GUARD) == 0 {
                let mut off = 0;
                while off < size {
                    let len = (size - off).min(1 << 20) as usize;
                    if let Some(buf) = crate::mem::read_bytes(rb + off, len) {
                        for (k, w) in buf.chunks_exact(8).enumerate() {
                            f(rb + off + 8 * k as u64, u64::from_le_bytes(w.try_into().unwrap_or_default()));
                        }
                    }
                    off += len as u64;
                }
            }
            at = rb + size.max(0x1000);
        }
    }
}

pub(crate) const NO_RANDOM_SLOTS: [u32; 13] = [TRACKER_SLOT, 0xd418_625e, 0x57f3_c1f7, 0x5f82_6643, 0xa622_a940, 0x6e24_e5b7, 0x6bb9_5519, 0x080c_1e2a, 0x0000_0000, 0x93f5_716c, 0xd450_d996, 0x975a_c445, 0x6387_aedf];

static APPEARANCE: std::sync::OnceLock<std::collections::HashMap<u64, Vec<(u32, u32)>>> = std::sync::OnceLock::new();

static ITEM_SLOT: std::sync::OnceLock<std::collections::HashMap<u32, u32>> = std::sync::OnceLock::new();

pub fn item_slots(g: &Game) -> &'static std::collections::HashMap<u32, u32> {
    appearance(g);
    ITEM_SLOT.get_or_init(Default::default)
}

pub fn appearance(g: &Game) -> &'static std::collections::HashMap<u64, Vec<(u32, u32)>> {
    APPEARANCE.get_or_init(|| {
        let (vt_obj, vt_e1, vt_e2) = (g.base + crate::gd::APPEARANCE_OBJECT_VTABLE, g.base + crate::gd::APPEARANCE_ENTRY_VTABLE_1, g.base + crate::gd::APPEARANCE_ENTRY_VTABLE_2);
        let mut objs = Vec::new();
        let mut slot_of = std::collections::HashMap::new();
        scan_model_data(g, |o, q| {
            if q == vt_obj {
                objs.push(o);
            } else if (q == vt_e1 || q == vt_e2)
                && let (Some(it), Some(sl)) = (read::<u32>(o + crate::gd::CATALOG_ENTRY_ITEM), read::<u32>(o + crate::gd::CATALOG_ENTRY_SLOT))
            {
                slot_of.entry(it).or_insert(sl);
            }
        });
        let mut map = std::collections::HashMap::new();
        for o in objs {
            let (Some(mh), Some(n), Some(p)) = (read::<u64>(o + crate::gd::MODEL_PRESET_MODEL_HASH), read::<u32>(o + crate::gd::PRESET_OBJ_ITEMS), read::<u64>(o + crate::gd::MODEL_PRESET_ITEMS)) else { continue };
            if n == 0 || n > 4096 || !ptr_ok(p) {
                continue;
            }
            let list: Vec<(u32, u32)> = (0..u64::from(n)).filter_map(|i| read::<u32>(p + 4 * i)).map(|it| (it, slot_of.get(&it).copied().unwrap_or(0))).collect();
            map.entry(mh).or_insert(list);
        }
        log!("appearance: {} models, {} catalog entries", map.len(), slot_of.len());
        let _ = ITEM_SLOT.set(slot_of);
        map
    })
}

pub fn vehicle_model_hash(veh: u64) -> Option<u64> {
    read::<u64>(veh + crate::gd::ENTITY_MODEL_INFO).filter(|&mi| ptr_ok(mi)).and_then(|mi| read::<u64>(mi + crate::gd::MODEL_INFO_MODEL_HASH))
}

pub fn random() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static S: AtomicU64 = AtomicU64::new(0);
    let mut x = S.load(Ordering::Relaxed);
    if x == 0 {
        x = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0x9e37_79b9, |d| d.as_nanos() as u64) | 1;
    }
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    S.store(x, Ordering::Relaxed);
    x
}

pub fn randomize(g: &Game, veh: u64, full: bool) -> String {
    if !is_live_vehicle(g, veh) {
        return format!("{veh:#x}: not a live vehicle");
    }
    let Some(mh) = vehicle_model_hash(veh) else { return tr("no model").into() };
    let Some(list) = appearance(g).get(&mh) else { return format!("model {mh:016x}: {}", tr("no appearance data")) };
    let mut by_slot: std::collections::BTreeMap<u32, Vec<u32>> = std::collections::BTreeMap::new();
    for &(it, sl) in list {
        if !NO_RANDOM_SLOTS.contains(&sl) {
            by_slot.entry(sl).or_default().push(it);
        }
    }
    let mut pick = Vec::new();
    for its in by_slot.values() {
        let r = (random() % (its.len() as u64 + if full { 0 } else { 2 })) as usize;
        if let Some(&it) = its.get(r) {
            pick.push(it);
        } else if its.first().and_then(|i| item_slots(g).get(i)) == Some(&LIVERY_SLOT) {
            clear_slot(g, veh, LIVERY_SLOT);
        }
    }
    let n = install_items(g, veh, &pick);
    crate::nap(std::time::Duration::from_millis(300));
    let colour = random_respray(g, veh, crate::gd::VALUE_STRIDE_COLOUR);
    let finish = random_respray(g, veh, crate::gd::VALUE_STRIDE_FINISH);
    let dirt = random();
    set_dirt_colour(g, veh, [(dirt & 0xff) as f32 / 255.0, (dirt >> 8 & 0xff) as f32 / 255.0, (dirt >> 16 & 0xff) as f32 / 255.0]);
    log!("randomize {veh:#x} ({mh:016x}): {n} of {} items over {} slots, colour {colour:x?}, finish {finish:x?}: {pick:x?}", pick.len(), by_slot.len());
    tr("randomized: {n} parts in {s} slots, colour {colour}, finish {finish}")
        .replacen("{n}", &n.to_string(), 1)
        .replacen("{s}", &by_slot.len().to_string(), 1)
        .replacen("{colour}", &format!("{colour:x?}"), 1)
        .replacen("{finish}", &format!("{finish:x?}"), 1)
}

fn random_respray(g: &Game, veh: u64, vs: u64) -> Option<u32> {
    let all = palette(g, veh, vs);
    (0..8).find_map(|_| {
        let &c = all.get((random() % all.len().max(1) as u64) as usize)?;
        respray(g, veh, vs, Some(c))
    })
}

pub fn palette(g: &Game, veh: u64, vs: u64) -> Vec<u32> {
    let g = *g;
    crate::gamethread::call(move || unsafe {
        let comp_of: unsafe extern "system" fn(u32) -> u64 = std::mem::transmute(g.base + crate::gd::VEHICLE_APPEARANCE_COMPONENT);
        let comp = comp_of(read::<u32>(veh + crate::gd::ENTITY_HANDLE).unwrap_or(0));
        if !ptr_ok(comp) {
            return Vec::new();
        }
        let (n, list) = (read::<u32>(comp + crate::gd::APPEARANCE_COUNT).unwrap_or(0), read::<u64>(comp + crate::gd::APPEARANCE_LIST).unwrap_or(0));
        let value_of = |d: u64, j: u64| read::<u64>(d + crate::gd::APPEARANCE_DEF_ITEMS).and_then(|s| read::<u64>(s + 8 * j)).and_then(|it| read::<u64>(it + crate::gd::APPEARANCE_ITEM_VALUE)).filter(|&v| ptr_ok(v));
        let same = |x: u64, v: u64| read::<u64>(x) == read::<u64>(v) && read::<u32>(x + crate::gd::VALUE_SLOT) == read::<u32>(v + crate::gd::VALUE_SLOT);
        for i in 0..u64::from(n.min(512)) {
            let Some(d) = read::<u64>(list + 8 * i).filter(|&d| ptr_ok(d)) else { continue };
            for j in 0..u64::from(read::<u32>(d + crate::gd::APPEARANCE_DEF_ITEM_COUNT).unwrap_or(0).min(8)) {
                let Some(v) = value_of(d, j) else { continue };
                if !matches!(read::<u32>(v + crate::gd::VALUE_SLOT), Some(0xa161_30b6 | 0x7ed7_6b9f | 0x4c44_0679)) {
                    continue;
                }
                let mut lo = v;
                while v - lo < vs * 4096 && same(lo - vs, v) { lo -= vs; }
                let mut hi = v;
                while hi - v < vs * 4096 && same(hi + vs, v) { hi += vs; }
                if hi - lo >= vs * 16 {
                    return (0..=(hi - lo) / vs).filter_map(|k| read::<u32>(lo + k * vs + crate::gd::VALUE_COLOUR)).collect();
                }
            }
        }
        Vec::new()
    })
    .unwrap_or_default()
}

pub fn apply_vehicle_preset(g: &Game, veh: u64, name: u32) -> usize {
    let Some(&o) = preset_objects(g).get(&name) else {
        log!("vehicle preset {name:#x}: no object");
        return 0;
    };
    let n = read::<u32>(o + crate::gd::PRESET_OBJ_ITEM_COUNT).unwrap_or(0).min(512);
    let list = read::<u64>(o + crate::gd::PRESET_OBJ_ITEMS).unwrap_or(0);
    let items: Vec<u32> = (0..u64::from(n)).filter_map(|k| read::<u32>(list + 4 * k)).collect();
    install_items(g, veh, &items)
}

pub fn delete_one(g: &Game, veh: u64) {
    if is_live_vehicle(g, veh) && script_delete(g, veh) {
        return;
    }
    let g = *g;
    crate::gamethread::call(move || unsafe {
        if !is_live_vehicle(&g, veh) {
            log!("delete: {veh:#x} is not a live vehicle, left alone");
            return;
        }
        let del: unsafe extern "system" fn(u64, u32) = std::mem::transmute(g.base + crate::gd::VEHICLE_DELETE);
        del(veh, 0);
    });
}

pub fn script_delete(g: &Game, veh: u64) -> bool {
    let base = g.base;
    crate::scriptthread::call(move || {
        let n = crate::scriptthread::native;
        let h = crate::scriptthread::handle_of(base, veh);
        n(crate::gd::SET_ENTITY_AS_MISSION_ENTITY, &[h[0], h[1], 0, 1]);
        let ped = n(crate::gd::PLAYER_PED_ID, &[]).unwrap_or_default();
        let inv = n(crate::gd::_INVENTORY_GET_INVENTORY_ID_FROM_PED, &[ped[0], ped[1]]).map_or(u64::MAX, |r| r[0]);
        let zero = crate::scriptthread::Aligned([0u32; 4]);
        n(crate::gd::_SET_ITEM_FOR_ENTITY, &[inv, h[0], h[1], zero.0.as_ptr() as u64]);
        let mut cell = [h[0], h[1]];
        n(crate::gd::DELETE_VEHICLE, &[cell.as_mut_ptr() as u64]);
        !n(crate::gd::DOES_ENTITY_EXIST, &[h[0], h[1]]).is_some_and(|r| r[0] & 0xff != 0)
    })
    .unwrap_or(false)
}

pub fn presets_of(g: &Game, model_hash: u64) -> Vec<u32> {
    let all = presets_all(g, model_hash);
    let whole: Vec<u32> = all.iter().filter(|p| p.1).map(|p| p.0).collect();
    if whole.is_empty() { all.into_iter().map(|p| p.0).collect() } else { whole }
}

pub fn parts_of(g: &Game, model_hash: u64) -> Vec<u32> {
    presets_all(g, model_hash).into_iter().filter(|p| !p.1).map(|p| p.0).collect()
}

fn presets_all(g: &Game, model_hash: u64) -> Vec<(u32, bool)> {
    preset_values(g, model_hash)
        .into_iter()
        .map(|(h, w)| {
            let list = u64::from(w.get(14).copied().unwrap_or(0)) | u64::from(w.get(15).copied().unwrap_or(0)) << 32;
            (h, w.get(12).copied().unwrap_or(0) > 0 && read::<u32>(list) == Some(0xd418_625e))
        })
        .collect()
}

pub fn preset_values(g: &Game, model_hash: u64) -> Vec<(u32, Vec<u32>)> {
    static INDEX: std::sync::OnceLock<std::collections::HashMap<u64, Vec<(u32, u64)>>> = std::sync::OnceLock::new();
    let index = INDEX.get_or_init(|| {
        let mut map: std::collections::HashMap<u64, Vec<(u32, u64)>> = std::collections::HashMap::new();
        let Some(reg) = read::<u64>(g.base + crate::gd::VARIATION_REGISTRY).filter(|&r| ptr_ok(r)) else { return map };
        let (n, offs, pool) = (read::<u32>(reg + crate::gd::REGISTRY_COUNT).unwrap_or(0), read::<u64>(reg + crate::gd::REGISTRY_OFFSETS).unwrap_or(0), read::<u64>(g.base + crate::gd::ITEM_DEF_POOL).unwrap_or(0));
        for d in (0..u64::from(n.min(100_000))).filter_map(|i| read::<u32>(offs + 4 * i).filter(|&o| o != 0).map(|o| pool + u64::from(o))) {
            if let (Some(v), Some(h)) = (read::<u64>(d + crate::gd::ITEM_DEF_VALUE).filter(|&v| ptr_ok(v)), read::<u32>(d + crate::gd::ITEM_DEF_HASH))
                && let Some(m) = read::<u64>(v + crate::gd::VARIATION_VALUE_MODEL_HASH)
            {
                map.entry(m).or_default().push((h, v));
            }
        }
        map
    });
    index.get(&model_hash).map_or_else(Vec::new, |l| l.iter().map(|&(h, v)| (h, (0..32).filter_map(|k| read::<u32>(v + 4 * k)).collect())).collect())
}

fn registry_value(g: &Game, preset: u32) -> Option<u64> {
    static MAP: std::sync::OnceLock<std::collections::HashMap<u32, u64>> = std::sync::OnceLock::new();
    MAP.get_or_init(|| {
        let Some(reg) = read::<u64>(g.base + crate::gd::VARIATION_REGISTRY).filter(|&r| ptr_ok(r)) else { return Default::default() };
        let (n, offs, pool) = (read::<u32>(reg + crate::gd::REGISTRY_COUNT).unwrap_or(0), read::<u64>(reg + crate::gd::REGISTRY_OFFSETS).unwrap_or(0), read::<u64>(g.base + crate::gd::ITEM_DEF_POOL).unwrap_or(0));
        (0..u64::from(n.min(100_000)))
            .filter_map(|i| read::<u32>(offs + 4 * i).filter(|&o| o != 0).map(|o| pool + u64::from(o)))
            .filter_map(|d| Some((read::<u32>(d + crate::gd::ITEM_DEF_HASH)?, read::<u64>(d + crate::gd::ITEM_DEF_VALUE)?)))
            .collect()
    })
    .get(&preset)
    .copied()
}

pub fn look_spec(g: &Game, look: u32) -> Option<u32> {
    preset_objects(g).get(&look).and_then(|&o| read::<u32>(o + crate::gd::PRESET_OBJ_SPEC))
}

pub fn base_presets(g: &Game, model_hash: u64, spec: u32) -> Vec<u32> {
    let whole = presets_of(g, model_hash);
    preset_values(g, model_hash).into_iter().filter(|(h, w)| whole.contains(h) && w.get(3) == Some(&spec)).map(|(h, _)| h).collect()
}

pub fn prepare_look(g: &Game, model_hash: u64, look: u32) -> Option<u32> {
    let spec = look_spec(g, look)?;
    let list = base_presets(g, model_hash, spec);
    let pick = *list.get(random() as usize % list.len().max(1))?;
    PRESET.store(pick, std::sync::atomic::Ordering::Relaxed);
    Some(pick)
}

pub fn bodies(g: &Game, model_hash: u64) -> Vec<(String, Vec<u32>)> {
    static CACHE: std::sync::Mutex<Option<std::collections::HashMap<u64, Vec<(String, Vec<u32>)>>>> = std::sync::Mutex::new(None);
    if let Some(v) = CACHE.lock().unwrap().get_or_insert_with(Default::default).get(&model_hash) {
        return v.clone();
    }
    let whole = presets_of(g, model_hash);
    let mut by: Vec<(u32, Vec<u32>)> = Vec::new();
    for (p, v) in preset_values(g, model_hash).into_iter().filter(|(p, _)| whole.contains(p)) {
        let spec = v.get(3).copied().unwrap_or(0);
        match by.iter_mut().find(|x| x.0 == spec) {
            Some(x) => x.1.push(p),
            None => by.push((spec, vec![p])),
        }
    }
    let key = format!("{model_hash:016x}");
    let model = crate::props::data_text("vehicles.txt").unwrap_or_default().lines().find_map(|l| l.strip_prefix(key.as_str()).and_then(|r| r.split_whitespace().next()).map(str::to_string)).unwrap_or_default();
    let name = |spec: u32| {
        [("base", "Standard"), ("police", "Police"), ("taxi", "Taxi"), ("lifeguard", "Lifeguard")].iter().find(|k| crate::garage::joaat(&format!("{model}_{}_spec", k.0)) == spec).map_or("Other", |k| k.1).to_string()
    };
    by.sort_by_key(|(s, _)| *s != crate::garage::joaat(&format!("{model}_base_spec")));
    let lists: std::collections::HashMap<u32, std::collections::HashSet<u32>> = preset_values(g, model_hash)
        .into_iter()
        .filter_map(|(p, _)| {
            let v = registry_value(g, p)?;
            let (n, l) = (read::<u32>(v + crate::gd::VARIATION_VALUE_PART_COUNT)?.min(64), read::<u64>(v + crate::gd::VARIATION_VALUE_PARTS)?);
            Some((p, (0..u64::from(n)).filter_map(|k| read::<u32>(l + 4 * k)).collect()))
        })
        .collect();
    let inside = |a: &[u32], b: &[u32]| a.iter().all(|x| b.iter().any(|y| lists.get(x).zip(lists.get(y)).is_some_and(|(lx, ly)| lx.is_subset(ly))));
    let base = crate::garage::joaat(&format!("{model}_base_spec"));
    let keep: Vec<bool> = (0..by.len()).map(|i| by[i].0 != base || !(0..by.len()).any(|j| j != i && inside(&by[i].1, &by[j].1) && !(inside(&by[j].1, &by[i].1) && j > i))).collect();
    let out: Vec<(String, Vec<u32>)> = by.into_iter().zip(keep).filter(|(_, k)| *k).map(|((s, p), _)| (name(s), p)).collect();
    CACHE.lock().unwrap().get_or_insert_with(Default::default).insert(model_hash, out.clone());
    out
}

#[derive(Clone, Default)]
pub struct CarFacts {
    pub bodies: Vec<String>,
    pub looks: usize,
    pub own_body: Vec<(u32, String)>,
    pub notes: Vec<String>,
    pub unique: usize,
    pub categories: Vec<String>,
}

pub fn unique_categories(look: u32) -> &'static [String] {
    static MAP: std::sync::OnceLock<std::collections::HashMap<u32, Vec<String>>> = std::sync::OnceLock::new();
    MAP.get_or_init(|| {
        let mut m: std::collections::HashMap<u32, Vec<String>> = std::collections::HashMap::new();
        for l in crate::props::data_text("unique-vehicles.tsv").unwrap_or_default().lines().filter(|l| !l.starts_with('#')) {
            let mut w = l.split('\t');
            if let (Some(Ok(h)), Some(c)) = (w.next().map(|h| u32::from_str_radix(h, 16)), w.next()) {
                m.entry(h).or_default().push(c.to_string());
            }
        }
        m
    }).get(&look).map_or(&[], |v| v.as_slice())
}

pub fn car_facts(g: &Game) -> &'static std::collections::HashMap<u64, CarFacts> {
    static FACTS: std::sync::OnceLock<std::collections::HashMap<u64, CarFacts>> = std::sync::OnceLock::new();
    FACTS.get_or_init(|| {
        let t = std::time::Instant::now();
        preset_objects(g);
        let models: Vec<(u64, String)> = crate::props::data_text("vehicles.txt").unwrap_or_default().lines().filter_map(|l| {
            let mut w = l.split_whitespace();
            Some((u64::from_str_radix(w.next()?, 16).ok()?, w.next()?.to_string()))
        }).collect();
        let mut out: std::collections::HashMap<u64, CarFacts> = std::collections::HashMap::new();
        for (h, name) in &models {
            let bodies = bodies(g, *h);
            let base = crate::garage::joaat(&format!("{name}_base_spec"));
            let looks: Vec<(String, u32, bool)> = unique_variants(g, *h).into_iter().filter(|v| v.2 && !v.0.starts_with("street: ")).collect();
            let own_body = looks.iter().filter_map(|v| {
                let spec = look_spec(g, v.1)?;
                (spec != base && bodies.len() > 1).then(|| (v.1, [("police", "Police"), ("taxi", "Taxi"), ("lifeguard", "Lifeguard")].iter().find(|k| crate::garage::joaat(&format!("{name}_{}_spec", k.0)) == spec).map_or("Other", |k| k.1).to_string()))
            }).collect();
            let mut categories: Vec<String> = looks.iter().flat_map(|v| unique_categories(v.1).iter().cloned()).collect();
            categories.sort();
            categories.dedup();
            let unique = looks.iter().filter(|v| !unique_categories(v.1).is_empty()).count();
            out.insert(*h, CarFacts { bodies: bodies.into_iter().map(|b| b.0).collect(), looks: looks.len(), own_body, notes: Vec::new(), unique, categories });
        }
        for kind in ["Taxi", "Lifeguard", "Other", "Police"] {
            let with: Vec<u64> = out.iter().filter(|(_, f)| f.bodies.len() > 1 && f.bodies.iter().any(|b| b == kind)).map(|(h, _)| *h).collect();
            if with.len() == 1 && let Some(f) = out.get_mut(&with[0]) {
                f.notes.push(format!("only:{kind}"));
            }
        }
        if let Some(top) = out.values().map(|f| f.looks).max().filter(|&n| n > 0) {
            let with: Vec<u64> = out.iter().filter(|(_, f)| f.looks == top).map(|(h, _)| *h).collect();
            if with.len() == 1 && let Some(f) = out.get_mut(&with[0]) {
                f.notes.push("most-looks".into());
            }
        }
        log!("car facts: {} cars in {} ms", out.len(), t.elapsed().as_millis());
        FACTS_READY.store(true, std::sync::atomic::Ordering::Relaxed);
        out
    })
}

pub static FACTS_READY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub static BODY: std::sync::Mutex<Option<std::collections::HashMap<u64, usize>>> = std::sync::Mutex::new(None);

pub fn apply_body(g: &Game, model_hash: u64) {
    if PRESET.load(std::sync::atomic::Ordering::Relaxed) != 0 {
        return;
    }
    let all = bodies(g, model_hash);
    let mut k = BODY.lock().unwrap().get_or_insert_with(Default::default).get(&model_hash).copied().unwrap_or(0);
    if k == 0 && all.len() == 1 && preset_values(g, model_hash).iter().filter_map(|(_, w)| w.get(3)).collect::<std::collections::HashSet<_>>().len() > 1 {
        k = 1;
    }
    if k == 0 {
        return;
    }
    if let Some((_, list)) = all.get(k - 1) {
        PRESET.store(list[random() as usize % list.len()], std::sync::atomic::Ordering::Relaxed);
    }
}

pub static HOLDER_SET: std::sync::Mutex<Vec<(usize, u64)>> = std::sync::Mutex::new(Vec::new());

pub static LAST_PRESET: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub static RES_ITEM: std::sync::Mutex<Option<(u32, u32)>> = std::sync::Mutex::new(None);

pub static SPAWN_ITEM: std::sync::Mutex<Option<u32>> = std::sync::Mutex::new(None);

pub static LAST_VEHICLE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static SPAWNED_VEHICLES: std::sync::Mutex<Vec<u64>> = std::sync::Mutex::new(Vec::new());

pub fn delete_spawned_vehicles(g: &Game) -> usize {
    let cars = std::mem::take(&mut *SPAWNED_VEHICLES.lock().unwrap());
    let ours: Vec<u64> = cars.into_iter().filter(|&v| is_live_vehicle(g, v) && read::<u64>(v + crate::gd::ENTITY_REF_80) == Some(0)).collect();
    let n = ours.len();
    let g = *g;
    crate::gamethread::call(move || unsafe {
        let del: unsafe extern "system" fn(u64, u32) = std::mem::transmute(g.base + crate::gd::VEHICLE_DELETE);
        for v in ours {
            del(v, 0);
        }
    });
    LAST_VEHICLE.store(0, std::sync::atomic::Ordering::Relaxed);
    n
}

pub fn seat_driver(g: &Game, ped: u64, veh: u64) -> bool {
    let base = g.base;
    let by_cmd = crate::scriptthread::call(move || {
        let (p, v) = (crate::scriptthread::handle_of(base, ped), crate::scriptthread::handle_of(base, veh));
        crate::scriptthread::native(crate::gd::SET_PED_INTO_VEHICLE, &[p[0], p[1], v[0], v[1], u64::from(u32::MAX)])
    })
    .flatten();
    if by_cmd.is_some() {
        return true;
    }
    let g = *g;
    crate::gamethread::call(move || unsafe {
        let comp_of: unsafe extern "system" fn(u64) -> u64 = std::mem::transmute(g.base + crate::gd::PED_SEAT_COMPONENT);
        let seat: unsafe extern "system" fn(u64, u64, u32, u64, f32) = std::mem::transmute(g.base + crate::gd::SET_PED_IN_VEHICLE);
        let c = comp_of(ped);
        if c != 0 {
            seat(c, veh, 0, 0x10, 0.0);
        }
        c != 0
    })
    .unwrap_or(false)
}

pub fn set_dirt_colour(g: &Game, veh: u64, rgb: [f32; 3]) -> bool {
    let g = *g;
    crate::gamethread::call(move || unsafe {
        let Some(d) = read::<u64>(veh + crate::gd::ENTITY_PTR_28).filter(|&d| ptr_ok(d)) else { return false };
        let sp: unsafe extern "system" fn(u64) -> u64 = std::mem::transmute(g.base + crate::gd::ENTITY_SHADER_PARAMS);
        let p = sp(d);
        if !ptr_ok(p) {
            return false;
        }
        for off in [crate::gd::SHADER_PARAMS_RGB_A, crate::gd::SHADER_PARAMS_RGB_B] {
            *((p + off) as *mut [f32; 3]) = rgb;
        }
        true
    })
    .unwrap_or(false)
}

pub fn give_cash(g: &Game, ped: u64, amount: u32) -> bool {
    let g = *g;
    crate::gamethread::call(move || unsafe {
        let inv_of: unsafe extern "system" fn(u32) -> u64 = std::mem::transmute(g.base + crate::gd::INVENTORY_GET);
        let inv = inv_of(read::<u32>(ped + crate::gd::ENTITY_HANDLE).unwrap_or(0));
        let Some(query) = read::<u64>(inv + crate::gd::INVENTORY_QUERY + 8).filter(|&q| ptr_ok(q)) else { return false };
        let none = read::<u32>(g.base + crate::gd::INV_NO_TXN).unwrap_or(0);
        let mut txn = none;
        let flag = 0u8;
        let add: unsafe extern "system" fn(u64, *mut u32, u32, i64, u32, *const u8) = std::mem::transmute(g.base + crate::gd::INV_ADD_ITEMS_CHECKED);
        add(query, &mut txn, 0x7C40_7083, i64::from(amount), 0xBC94_03C8, &flag);
        txn != none
    })
    .unwrap_or(false)
}

pub fn fill_bank(g: &Game, ped: u64) -> Result<(i64, i64), String> {
    use crate::garage::{create_stack, items, Item};
    const CASH: u32 = 0x7C40_7083;
    let all = items(g, ped);
    let hash_of = |p: u64| all.iter().find(|i| i.ptr == p).map_or(0, |i| i.hash);
    let Some(acct) = all.iter().find(|i| i.hash == 0x00FC_0216 && hash_of(i.parent) == 0x33D9_3B8C).map(|i| i.ptr) else {
        return Err(tr("no bank account").into());
    };
    let balance = |all: &[Item]| all.iter().filter(|i| i.parent == acct && i.hash == CASH).filter_map(|i| read::<i64>(i.ptr + crate::gd::ITEM_AMOUNT)).sum::<i64>();
    let before = balance(&all);
    create_stack(g, ped, acct, 0x9E5F_7B71, CASH, 1_000_000)?;
    std::thread::sleep(std::time::Duration::from_millis(500));
    Ok((before, balance(&items(g, ped))))
}

pub fn paint_colours(g: &Game) -> Vec<(u16, u32, [u8; 3])> {
    let (Some(reg), Some(pool)) = (read::<u64>(g.base + crate::gd::PAINT_REGISTRY).filter(|&r| ptr_ok(r)), read::<u64>(g.base + crate::gd::ITEM_DEF_POOL)) else { return Vec::new() };
    let (Some(n), Some(arr)) = (read::<u32>(reg + crate::gd::REGISTRY_COUNT), read::<u64>(reg + crate::gd::REGISTRY_OFFSETS)) else { return Vec::new() };
    let mut all: Vec<(u16, u32, [u8; 3])> = Vec::new();
    for i in 0..n.min(4096) {
        let Some(o) = read::<u32>(arr + 4 * u64::from(i)) else { continue };
        let d = pool + u64::from(o);
        let (Some(h), Some(c)) = (read::<u32>(d + crate::gd::ITEM_DEF_HASH), read::<[u8; 4]>(d + crate::gd::ITEM_DEF_COLOUR)) else { continue };
        if c[3] == 0xff && read::<u16>(d + crate::gd::ITEM_DEF_COLOUR_INDEX) == Some(0xffff) {
            all.push((i as u16, h, [c[0], c[1], c[2]]));
        }
    }
    let mut out: Vec<(u16, u32, [u8; 3])> = Vec::new();
    for x in &all {
        if !out.iter().any(|y| y.2 == x.2) {
            out.push(*x);
        }
    }
    out
}

fn paint_defs_by_colour(g: &Game, rgba: [u8; 4]) -> Vec<u32> {
    let (Some(reg), Some(pool)) = (read::<u64>(g.base + crate::gd::PAINT_REGISTRY).filter(|&r| ptr_ok(r)), read::<u64>(g.base + crate::gd::ITEM_DEF_POOL)) else { return Vec::new() };
    let (Some(n), Some(arr)) = (read::<u32>(reg + crate::gd::REGISTRY_COUNT), read::<u64>(reg + crate::gd::REGISTRY_OFFSETS)) else { return Vec::new() };
    (0..n.min(4096))
        .filter_map(|i| read::<u32>(arr + 4 * u64::from(i)).map(|o| pool + u64::from(o)))
        .filter(|&d| read::<[u8; 4]>(d + crate::gd::ITEM_DEF_COLOUR) == Some(rgba))
        .filter_map(|d| read::<u32>(d + crate::gd::ITEM_DEF_HASH))
        .collect()
}

pub fn remove_part(g: &Game, veh: u64, name: u32) -> bool {
    let g = *g;
    crate::gamethread::call(move || unsafe {
        let comp_of: unsafe extern "system" fn(u32) -> u64 = std::mem::transmute(g.base + crate::gd::VEHICLE_APPEARANCE_COMPONENT);
        let comp = comp_of(read::<u32>(veh + crate::gd::ENTITY_HANDLE).unwrap_or(0));
        if !ptr_ok(comp) {
            return false;
        }
        let (n, list) = (read::<u32>(comp + crate::gd::APPEARANCE_COUNT).unwrap_or(0), read::<u64>(comp + crate::gd::APPEARANCE_LIST).unwrap_or(0));
        let Some(d) = (0..u64::from(n.min(512))).filter_map(|i| read::<u64>(list + 8 * i).filter(|&d| ptr_ok(d))).find(|&d| {
            (0..u64::from(read::<u32>(d + crate::gd::APPEARANCE_DEF_ITEM_COUNT).unwrap_or(0).min(8)))
                .any(|j| read::<u64>(d + crate::gd::APPEARANCE_DEF_ITEMS).and_then(|s| read::<u64>(s + 8 * j)).and_then(|it| read::<u64>(it + crate::gd::APPEARANCE_ITEM_VALUE)).and_then(|v| read::<u32>(v + crate::gd::VALUE_SLOT)) == Some(name))
        }) else {
            return false;
        };
        let Some(slot) = remove_def(&g, comp, d) else { return false };
        rebuild_look(&g, veh, comp);
        log!("remove_part {name:#x}: slot {slot:#x}, list {n} -> {}", read::<u32>(comp + crate::gd::APPEARANCE_COUNT).unwrap_or(0));
        true
    })
    .unwrap_or(false)
}

unsafe fn remove_def(g: &Game, comp: u64, d: u64) -> Option<u32> {
    let key = read::<u64>(d + crate::gd::ITEM_DEF_VALUE).and_then(|k| read::<u32>(k + crate::gd::ITEM_DEF_VALUE_KEY))?;
    let slot_of: unsafe extern "system" fn(u32, *mut u32) -> u64 = unsafe { std::mem::transmute(g.base + crate::gd::COMPONENT_SLOT_ID) };
    let mut slot = 0u32;
    unsafe { slot_of(key, &mut slot) };
    let remove: unsafe extern "system" fn(u64, u32) = unsafe { std::mem::transmute(g.base + crate::gd::COMPONENT_REMOVE_SLOT) };
    unsafe { remove(comp, slot) };
    Some(slot)
}

unsafe fn rebuild_look(g: &Game, veh: u64, comp: u64) {
    let rebuild: unsafe extern "system" fn(u64, u64, u32, u64) -> u64 = unsafe { std::mem::transmute(g.base + crate::gd::APPEARANCE_REBUILD) };
    unsafe { rebuild(comp + crate::gd::APPEARANCE_REBUILD_SELF, veh, 0xb, comp + crate::gd::APPEARANCE_REBUILD_SIDE) };
}

pub fn installed(g: &Game, veh: u64) -> Vec<(u32, u32)> {
    let slots = item_slots(g);
    let g2 = *g;
    let defs = crate::gamethread::call(move || unsafe {
        let comp_of: unsafe extern "system" fn(u32) -> u64 = std::mem::transmute(g2.base + crate::gd::VEHICLE_APPEARANCE_COMPONENT);
        let comp = comp_of(read::<u32>(veh + crate::gd::ENTITY_HANDLE).unwrap_or(0));
        if !ptr_ok(comp) {
            return Vec::new();
        }
        let (n, list) = (read::<u32>(comp + crate::gd::APPEARANCE_COUNT).unwrap_or(0), read::<u64>(comp + crate::gd::APPEARANCE_LIST).unwrap_or(0));
        (0..u64::from(n.min(512))).filter_map(|i| read::<u64>(list + 8 * i).filter(|&d| ptr_ok(d))).filter_map(|d| read::<u32>(d + crate::gd::ITEM_DEF_HASH)).collect::<Vec<_>>()
    })
    .unwrap_or_default();
    defs.into_iter().map(|it| (it, slots.get(&it).copied().unwrap_or(0))).collect()
}

pub fn has_item(g: &Game, veh: u64, item: u32) -> bool {
    let g = *g;
    crate::gamethread::call(move || has_item_here(&g, veh, item)).unwrap_or(false)
}

pub fn has_item_here(g: &Game, veh: u64, item: u32) -> bool {
    unsafe {
        let comp_of: unsafe extern "system" fn(u32) -> u64 = std::mem::transmute(g.base + crate::gd::VEHICLE_APPEARANCE_COMPONENT);
        let comp = comp_of(read::<u32>(veh + crate::gd::ENTITY_HANDLE).unwrap_or(0));
        if !ptr_ok(comp) {
            return false;
        }
        let (n, list) = (read::<u32>(comp + crate::gd::APPEARANCE_COUNT).unwrap_or(0), read::<u64>(comp + crate::gd::APPEARANCE_LIST).unwrap_or(0));
        (0..u64::from(n.min(512))).filter_map(|i| read::<u64>(list + 8 * i).filter(|&d| ptr_ok(d))).any(|d| read::<u32>(d + crate::gd::ITEM_DEF_HASH) == Some(item))
    }
}

pub const ADVANCED_TRACKER: u32 = 0xbcd8_a25f;

pub fn clear_slot(g: &Game, veh: u64, slot: u32) -> usize {
    let slots = item_slots(g);
    let g = *g;
    crate::gamethread::call(move || unsafe {
        let comp_of: unsafe extern "system" fn(u32) -> u64 = std::mem::transmute(g.base + crate::gd::VEHICLE_APPEARANCE_COMPONENT);
        let comp = comp_of(read::<u32>(veh + crate::gd::ENTITY_HANDLE).unwrap_or(0));
        if !ptr_ok(comp) {
            return 0;
        }
        let (n, list) = (read::<u32>(comp + crate::gd::APPEARANCE_COUNT).unwrap_or(0), read::<u64>(comp + crate::gd::APPEARANCE_LIST).unwrap_or(0));
        let hit: Vec<u64> = (0..u64::from(n.min(512)))
            .filter_map(|i| read::<u64>(list + 8 * i).filter(|&d| ptr_ok(d)))
            .filter(|&d| read::<u32>(d + crate::gd::ITEM_DEF_HASH).and_then(|it| slots.get(&it)) == Some(&slot))
            .collect();
        let k = hit.iter().filter(|&&d| remove_def(&g, comp, d).is_some()).count();
        if k > 0 {
            rebuild_look(&g, veh, comp);
        }
        log!("clear_slot {slot:#x} on {veh:#x}: {k} removed, list {n} -> {}", read::<u32>(comp + crate::gd::APPEARANCE_COUNT).unwrap_or(0));
        k
    })
    .unwrap_or(0)
}

pub fn set_paint(g: &Game, veh: u64, hash: Option<u32>) -> Option<u32> {
    respray(g, veh, crate::gd::VALUE_STRIDE_COLOUR, hash)
}

pub fn set_finish(g: &Game, veh: u64, hash: Option<u32>) -> Option<u32> {
    respray(g, veh, crate::gd::VALUE_STRIDE_FINISH, hash)
}

fn respray(g: &Game, veh: u64, vs: u64, hash: Option<u32>) -> Option<u32> {
    let g = *g;
    crate::gamethread::call(move || unsafe {
        let comp_of: unsafe extern "system" fn(u32) -> u64 = std::mem::transmute(g.base + crate::gd::VEHICLE_APPEARANCE_COMPONENT);
        let comp = comp_of(read::<u32>(veh + crate::gd::ENTITY_HANDLE).unwrap_or(0));
        if !ptr_ok(comp) {
            return None;
        }
        let (n, list) = (read::<u32>(comp + crate::gd::APPEARANCE_COUNT).unwrap_or(0), read::<u64>(comp + crate::gd::APPEARANCE_LIST).unwrap_or(0));
        let value_of = |d: u64, j: u64| read::<u64>(d + crate::gd::APPEARANCE_DEF_ITEMS).and_then(|s| read::<u64>(s + 8 * j)).and_then(|it| read::<u64>(it + crate::gd::APPEARANCE_ITEM_VALUE)).filter(|&v| ptr_ok(v));
        let table = |v: u64| {
            let same = |x: u64| read::<u64>(x) == read::<u64>(v) && read::<u32>(x + crate::gd::VALUE_SLOT) == read::<u32>(v + crate::gd::VALUE_SLOT);
            let mut lo = v;
            while v - lo < vs * 4096 && same(lo - vs) { lo -= vs; }
            let mut hi = v;
            while hi - v < vs * 4096 && same(hi + vs) { hi += vs; }
            (lo, hi)
        };
        let entries: Vec<(u64, u64, u64, u64)> = (0..u64::from(n.min(512)))
            .filter_map(|i| {
                let d = read::<u64>(list + 8 * i).filter(|&d| ptr_ok(d))?;
                (0..u64::from(read::<u32>(d + crate::gd::APPEARANCE_DEF_ITEM_COUNT)?.min(8))).find_map(|j| {
                    let v = value_of(d, j)?;
                    let slot_ok = matches!(read::<u32>(v + crate::gd::VALUE_SLOT), Some(0xa161_30b6 | 0x7ed7_6b9f | 0x4c44_0679));
                    let (lo, hi) = table(v);
                    (slot_ok && hi - lo >= vs * 16).then_some((list + 8 * i, d, v, j))
                })
            })
            .collect();
        let &(_, _, v0, _) = entries.first()?;
        let has = |v: u64, c: u32| {
            let (lo, hi) = table(v);
            (0..=(hi - lo) / vs).any(|k| read::<u32>(lo + k * vs + crate::gd::VALUE_COLOUR) == Some(c))
        };
        let target = match hash {
            Some(h) => h,
            None => {
                let (lo, hi) = table(v0);
                let cur = read::<u32>(v0 + crate::gd::VALUE_COLOUR)?;
                let mut x = v0;
                loop {
                    x = if x >= hi { lo } else { x + vs };
                    let c = read::<u32>(x + crate::gd::VALUE_COLOUR)?;
                    if x == v0 || (c != cur && entries.iter().all(|&(_, _, v, _)| has(v, c))) { break c; }
                }
            }
        };
        let mut done = 0;
        for (at, d, v, j) in entries {
            let (lo, hi) = table(v);
            let Some(t) = (0..=(hi - lo) / vs).map(|k| lo + k * vs).find(|&x| read::<u32>(x + crate::gd::VALUE_COLOUR) == Some(target)) else { continue };
            let nd = (d as i64 + (t as i64 - v as i64) / vs as i64 * crate::gd::APPEARANCE_DEF_STRIDE as i64) as u64;
            if value_of(nd, j) == Some(t) {
                *(at as *mut u64) = nd;
                done += 1;
            }
        }
        log!("respray {vs:#x}: {done} entries -> {target:#x}");
        if done == 0 {
            return None;
        }
        let rebuild: unsafe extern "system" fn(u64, u64, u32, u64) -> u64 = std::mem::transmute(g.base + crate::gd::APPEARANCE_REBUILD);
        rebuild(comp + crate::gd::APPEARANCE_REBUILD_SELF, veh, 0xb, comp + crate::gd::APPEARANCE_REBUILD_SIDE);
        Some(target)
    })
    .flatten()
}

pub fn is_live_vehicle(g: &Game, v: u64) -> bool {
    let ptr = |x: u64| read::<u64>(x).filter(|&v| ptr_ok(v)).unwrap_or(0);
    let pool = ptr(g.base + g.build.offsets.entity_pools + 2 * 8);
    let (storage, elem, n, flags, occ) = (ptr(pool), u64::from(read::<u32>(pool + crate::gd::POOL_ELEM_SIZE).unwrap_or(0)), read::<u32>(pool + crate::gd::POOL_CAPACITY).unwrap_or(0), ptr(pool + crate::gd::POOL_FLAGS), read::<u32>(pool + crate::gd::POOL_OCCUPIED).unwrap_or(0));
    if elem == 0 || v < storage || (v - storage) % elem != 0 {
        return false;
    }
    let i = (v - storage) / elem;
    if !(i < u64::from(n) && read::<u32>(flags + i * 4).unwrap_or(0) & occ == occ) {
        return false;
    }
    let image = g.base..g.base + u64::from(g.build.size_of_image);
    read::<u64>(v).and_then(|vt| read::<u64>(vt + crate::gd::ENTITY_VT_TYPE_CHECK)).is_some_and(|f| image.contains(&f))
}

pub fn vehicles_near(g: &Game, at: [f32; 2], r: f32) -> Vec<u64> {
    let ptr = |x: u64| read::<u64>(x).filter(|&v| ptr_ok(v)).unwrap_or(0);
    let pool = ptr(g.base + g.build.offsets.entity_pools + 2 * 8);
    let (storage, elem, n, flags, occ) = (ptr(pool), u64::from(read::<u32>(pool + crate::gd::POOL_ELEM_SIZE).unwrap_or(0)), read::<u32>(pool + crate::gd::POOL_CAPACITY).unwrap_or(0), ptr(pool + crate::gd::POOL_FLAGS), read::<u32>(pool + crate::gd::POOL_OCCUPIED).unwrap_or(0));
    (0..u64::from(n))
        .filter(|&i| read::<u32>(flags + i * 4).unwrap_or(0) & occ == occ)
        .map(|i| storage + i * elem)
        .filter(|&v| world_position(v).is_some_and(|q| (q[0] - at[0]).hypot(q[1] - at[1]) < r))
        .collect()
}

pub fn nearest_vehicle(g: &Game, r: f32) -> Option<u64> {
    let p = world_position(player_ped(g).ok()?)?;
    let ptr = |x: u64| read::<u64>(x).filter(|&v| ptr_ok(v)).unwrap_or(0);
    let pool = ptr(g.base + g.build.offsets.entity_pools + 2 * 8);
    let (storage, elem, n, flags, occ) = (ptr(pool), u64::from(read::<u32>(pool + crate::gd::POOL_ELEM_SIZE)?), read::<u32>(pool + crate::gd::POOL_CAPACITY)?, ptr(pool + crate::gd::POOL_FLAGS), read::<u32>(pool + crate::gd::POOL_OCCUPIED)?);
    (0..u64::from(n))
        .filter(|&i| read::<u32>(flags + i * 4).unwrap_or(0) & occ == occ)
        .map(|i| storage + i * elem)
        .map(|v| (v, world_position(v).map_or(f32::MAX, |q| (q[0] - p[0]).hypot(q[1] - p[1]))))
        .filter(|x| x.1 < r)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|x| x.0)
}
