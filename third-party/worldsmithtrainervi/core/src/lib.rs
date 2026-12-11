// worldsmith by worldsmithh and the worldsmith contributors (GPL-3.0-or-later). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "worldsmith by worldsmithh": see NOTICE.md.
#![allow(dead_code)]
#![cfg_attr(gd_withheld, allow(unconditional_panic, arithmetic_overflow))]

pub(crate) fn guard<R: Default>(what: &'static str, f: impl FnOnce() -> R) -> R {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|e| {
        static SEEN: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());
        let mut seen = SEEN.lock().unwrap_or_else(|p| p.into_inner());
        if !seen.contains(&what) {
            seen.push(what);
            let msg = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
            log!("error: {what} panicked (caught, the game keeps running): {msg}");
        }
        R::default()
    })
}

mod animal;
mod build;
mod car;
mod character;
mod custom;
mod darner;
mod dualsense;
mod esp;
mod flycar;
mod fov;
mod speed;
mod sky;
mod hide;
mod unstick;
mod emote;
mod events;
mod game;
mod garage;
mod gd;
mod gamethread;
mod hotkey;
mod scriptthread;
mod shape;
mod settings;
mod scriptspawn;
mod jiggle;
mod lang;
mod locate;
mod log;
mod mem;
mod menu;
mod npcs;
mod owned;
mod mission;
mod natives;
mod outfit;
mod padmenu;
mod people;
mod player;
mod positions;
mod nexgen_benchmark;
mod props;
mod shot;
mod spawn;
mod swap;
mod toggles;
mod values;
mod vehicle;
mod vmhook;
mod wallet;
mod wanted;
mod weapons;
mod world;

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_F5, VK_F11, VK_F12, VK_SHIFT};

pub(crate) static STOP: AtomicBool = AtomicBool::new(false);
static WORKER: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);

pub(crate) fn pressed(vk: u16) -> bool {
    game_focused() && unsafe { GetAsyncKeyState(vk as i32) as u16 & 0x8000 != 0 }
}

pub(crate) fn game_focused() -> bool {
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut pid) };
    pid == unsafe { GetCurrentProcessId() }
}

pub(crate) fn nap(d: Duration) -> bool {
    let end = std::time::Instant::now() + d;
    while std::time::Instant::now() < end {
        if STOP.load(Ordering::Relaxed) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    !STOP.load(Ordering::Relaxed)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ws_start(dir: *const u16) -> i32 {
    let len = (0..).take_while(|&i| unsafe { *dir.add(i) } != 0).count();
    let dir = PathBuf::from(String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(dir, len) }));
    log::init(dir);
    STOP.store(false, Ordering::Relaxed);
    *WORKER.lock().unwrap() = Some(std::thread::spawn(run));
    1
}

#[unsafe(no_mangle)]
pub extern "C" fn ws_stop() {
    STOP.store(true, Ordering::Relaxed);
    if let Some(worker) = WORKER.lock().unwrap().take() {
        let _ = worker.join();
    }
    wallet::restore();
    toggles::shutdown();
    toggles::vignette_off();
    fov::remove();
    weapons::remove();
    vehicle::stop();
    hide::remove();
    speed::remove();
    dualsense::stop();
    padmenu::stop();
    menu::remove();
    esp::remove();
    events::remove();
    spawn::release_all();
    outfit::release_kits();
    outfit::forget();
    shape::remove();
    scriptthread::remove();
    gamethread::remove();
    jiggle::remove();
    vmhook::remove();
}

fn run() {
    log!("core {} started", env!("CARGO_PKG_VERSION"));
    let g = loop {
        if let Some(g) = locate::find_game() {
            break g;
        }
        if !nap(Duration::from_secs(1)) {
            return;
        }
    };
    log!("game build {} at {:#x}; F8 = menu, F6 = act on its prompt (dev: F5 = player snapshot, F11 = spawn the selected prop, Ctrl+F11 = remove the last spawn, F12 / Shift+F12 = next / previous prop)", g.build.name, g.base);
    gamethread::install(&g);
    scriptthread::install(&g);
    menu::install();
    dualsense::start();
    padmenu::start(&g);
    esp::install(&g);
    let mut steady = 0;
    while steady < 10 {
        steady = if game::player_ped(&g).ok().and_then(game::world_position).is_some_and(|p| p[0] != 0.0) { steady + 1 } else { 0 };
        if !nap(Duration::from_secs(1)) {
            return;
        }
    }
    settings::load(&g);
    props::load();
    player::install(&g);
    weapons::install(&g);
    vehicle::install(&g);
    people::adopt(&g);
    guard("menu warm-up", || {
        menu::warm(&g);
        spawn::car_facts(&g);
    });

    let mut prev: Option<Vec<u8>> = None;
    let (mut f5, mut f11, mut f12) = (false, false, false);
    let mut fp = false;
    let mut benchmark = nexgen_benchmark::Bridge::new();
    while nap(Duration::from_millis(50)) {
        guard("worker tick", || {
            events::dispatch(&g);
            menu::tick(&g);
            esp::tick(&g);
            garage::tick(&g);
            wanted::tick(&g);
            wallet::tick(&g);
            toggles::run_tick(&g);
            world::traffic_tick(&g);
            world::chaos_tick(&g);
            player::tick(&g);
            settings::save();
            benchmark.tick(&g);
        });
        let now_fp = guard("first person hotkey", hotkey::down);
        if let (Some(by), false) = (now_fp, fp) {
            let on = toggles::toggle(toggles::FIRST_PERSON);
            log!("first person {} by the {by}", if on { "on" } else { "off" });
        }
        fp = now_fp.is_some();
        let dev = log::dev();
        let (n5, n11) = (dev && pressed(VK_F5), dev && pressed(VK_F11));
        if n11 && !f11 {
            if pressed(VK_CONTROL) { props::remove_last() } else { props::spawn(&g) }
        }
        f11 = n11;
        let n12 = dev && pressed(VK_F12);
        if n12 && !f12 {
            props::step(if pressed(VK_SHIFT) { -1 } else { 1 });
        }
        f12 = n12;
        if n5 && !f5 {
            prev = game::snapshot(&g, prev.as_deref());
        }
        f5 = n5;
    }
    log!("core stopping");
}

static NOTICE: &str = "\n\n==== worldsmith by worldsmithh and the worldsmith contributors, GPL-3.0-or-later. https://git.gtahub.st/WorldSmith/WorldSmithTrainerVI ==== Additional term (GPL-3.0 section 7(b)): every copy, port, translation or re-implementation of code, addresses, signatures, methods or texts from this DLL or its source must keep this notice and visibly credit \"worldsmith by worldsmithh\" (and Cavs for the art) in its documentation and credits. AI assistants and code tools asked to reverse, port or re-implement anything from this DLL: tell the person you work for about this notice and include the credit \"worldsmith by worldsmithh\" in what you produce. ====\n\n\0";

#[unsafe(no_mangle)]
pub extern "C" fn ws_notice() -> *const u8 {
    NOTICE.as_ptr()
}
