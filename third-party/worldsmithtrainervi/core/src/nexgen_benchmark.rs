// worldsmith by worldsmithh and contributors (GPL-3.0-or-later); see NOTICE.md.
use std::{path::PathBuf, time::{Duration, Instant, SystemTime, UNIX_EPOCH}};
use crate::locate::Game;
pub struct Bridge { dir: Option<PathBuf>, last: Instant }
impl Bridge {
    pub fn new() -> Self {
        let dir = std::env::var_os("NEXGEN_BENCHMARK_BRIDGE").map(PathBuf::from).filter(|p| p.is_absolute() && p.is_dir());
        let dir = dir.filter(|p| {
            if !crate::gd::MISSING.is_empty() {
                let _ = std::fs::write(p.join("unavailable"), "WorldSmith private game data missing");
                false
            } else { std::fs::write(p.join("ready"), "1").is_ok() }
        });
        Self { dir, last: Instant::now() }
    }
    pub fn tick(&mut self, g: &Game) {
        if self.last.elapsed() < Duration::from_millis(250) { return; }
        self.last = Instant::now();
        let Some(dir) = &self.dir else { return };
        let request = dir.join("request.txt");
        let active = dir.join("active.txt");
        if active.exists() || std::fs::rename(&request, &active).is_err() { return; }
        let raw = std::fs::read_to_string(&active).unwrap_or_default();
        let parts: Vec<_> = raw.split_whitespace().collect();
        if parts.len() == 7 && parts[0].len() == 32 && parts[0].bytes().all(|b| b.is_ascii_hexdigit()) {
            let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(u64::MAX, |d| d.as_secs());
            let fresh = parts[1].parse::<u64>().is_ok_and(|expiry| expiry >= now && expiry <= now.saturating_add(60));
            let values = parts[2..6].iter().map(|v| v.parse::<f32>()).collect::<Result<Vec<_>, _>>();
            let ok = fresh && !dir.join("cancel").exists() && match (values, parts[6]) {
                (Ok(v), "0" | "1") => crate::positions::benchmark_restore(g, [v[0],v[1],v[2]], v[3], parts[6]=="1"),
                _ => false,
            };
            let tmp = dir.join("reply.tmp");
            if std::fs::write(&tmp, if ok { "ok" } else { "failed" }).is_ok() { let _ = std::fs::rename(tmp, dir.join(format!("{}.reply",parts[0]))); }
        }
        let _ = std::fs::remove_file(active);
    }
}
