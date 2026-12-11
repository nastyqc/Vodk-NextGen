// worldsmith by worldsmithh and the worldsmith contributors (GPL-3.0-or-later). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "worldsmith by worldsmithh": see NOTICE.md.

include!(concat!(env!("OUT_DIR"), "/gamedata.rs"));

use std::sync::Mutex;

pub fn ok(file: &str) -> bool {
    if MODULES_OFF.is_empty() {
        return true;
    }
    let stem = file.rsplit(['/', '\\']).next().unwrap_or(file).trim_end_matches(".rs");
    if !MODULES_OFF.contains(&stem) {
        return true;
    }
    static SAID: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let mut said = SAID.lock().unwrap();
    if !said.iter().any(|s| s == stem) {
        said.push(stem.to_string());
        crate::log!("{stem}: off, this build lacks private game data ({} values withheld)", MISSING.len());
    }
    false
}

#[track_caller]
pub fn here() -> bool {
    ok(std::panic::Location::caller().file())
}

#[cfg(test)]
mod tests {
    #[test]
    fn withheld_values_turn_modules_off() {
        assert_eq!(super::MISSING.is_empty(), super::MODULES_OFF.is_empty());
        if let Some(m) = super::MODULES_OFF.first() {
            assert!(!super::ok(&format!("core/src/{m}.rs")));
        }
        assert!(super::ok("core/src/no_such_module.rs"));
    }
}
