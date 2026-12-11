// worldsmith by worldsmithh and the worldsmith contributors (GPL-3.0-or-later). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "worldsmith by worldsmithh": see NOTICE.md.

use crate::lang::tr;
use crate::locate::Game;
use crate::scriptthread::native;
use std::sync::OnceLock;

const TASK_START_SCENARIO_IN_PLACE_HASH: u64 = crate::gd::TASK_START_SCENARIO_IN_PLACE_HASH;
const SET_PED_SHOULD_PLAY_NORMAL_SCENARIO_EXIT: u64 = crate::gd::SET_PED_SHOULD_PLAY_NORMAL_SCENARIO_EXIT;
const CLEAR_PED_TASKS: u64 = crate::gd::CLEAR_PED_TASKS;
const IS_PED_USING_SCENARIO_HASH: u64 = crate::gd::IS_PED_USING_SCENARIO_HASH;

pub static NEARBY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub const GROUPS: [&str; 9] = ["Dances", "Party", "Phone & camera", "Standing", "Workout", "Work", "Leaning", "Sitting", "Lying down"];

fn all() -> &'static [(usize, u32, String)] {
    static L: OnceLock<Vec<(usize, u32, String)>> = OnceLock::new();
    L.get_or_init(|| {
        let text = crate::props::data_text("emotes.tsv").unwrap_or_default();
        text.lines()
            .filter_map(|l| {
                let mut f = l.split('\t');
                let name = f.next()?;
                let g = GROUPS.iter().position(|&x| x == name)?;
                Some((g, crate::garage::joaat(f.next()?), f.next()?.trim().to_string()))
            })
            .collect()
    })
}

pub fn groups() -> Vec<(usize, usize)> {
    (0..GROUPS.len()).map(|g| (g, all().iter().filter(|r| r.0 == g).count())).filter(|r| r.1 > 0).collect()
}

pub fn rows(g: usize) -> Vec<(u64, String)> {
    all().iter().filter(|r| r.0 == g).map(|r| (u64::from(r.1), r.2.clone())).collect()
}

pub fn group_of(scenario: u64) -> Option<usize> {
    all().iter().find(|r| u64::from(r.1) == scenario).map(|r| r.0)
}

fn who(g: &Game, nearby: bool) -> Result<[u64; 2], String> {
    match crate::outfit::target(g, !nearby) {
        Some((_, h, me)) if me != nearby => Ok(h),
        Some(_) => Err(tr("nobody near").into()),
        None => Err(tr("no player").into()),
    }
}

pub fn start(g: &Game, scenario: u64, nearby: bool) -> String {
    let h = match who(g, nearby) {
        Ok(h) => h,
        Err(e) => return e,
    };
    let label = all().iter().find(|r| u64::from(r.1) == scenario).map_or(String::new(), |r| r.2.clone());
    let ok = crate::scriptthread::call(move || native(TASK_START_SCENARIO_IN_PLACE_HASH, &[h[0], h[1], scenario, 0, 1, 0, u64::from((-1.0f32).to_bits()), 0]).is_some());
    if ok != Some(true) {
        return tr("the game did not take it").into();
    }
    std::thread::sleep(std::time::Duration::from_millis(300));
    let taken = crate::scriptthread::call(move || native(IS_PED_USING_SCENARIO_HASH, &[h[0], h[1], scenario]).is_some_and(|r| r[0] & 0xff != 0));
    match taken {
        Some(false) => tr("Not available for this character").into(),
        _ if nearby => tr("Nearby person: {x}").replacen("{x}", &label, 1),
        _ => label,
    }
}

pub fn stop(g: &Game, nearby: bool) -> String {
    let h = match who(g, nearby) {
        Ok(h) => h,
        Err(e) => return e,
    };
    crate::scriptthread::call(move || {
        native(SET_PED_SHOULD_PLAY_NORMAL_SCENARIO_EXIT, &[h[0], h[1]]);
        native(CLEAR_PED_TASKS, &[h[0], h[1], 1, 0]);
    });
    tr("stopped").into()
}
