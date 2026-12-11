//! Low-frequency diagnostic snapshot, called by existing memory logger.
use std::sync::OnceLock;
pub fn enabled()->bool { static ON:OnceLock<bool>=OnceLock::new(); *ON.get_or_init(||std::env::var("NEXTGEN_V3_DIAGNOSTICS").is_ok_and(|v|v.trim()=="1")) }
pub fn snapshot(budget:u64,target:u64,used:u64)->String {
    format!("NextGen V3: budget_mib={} target_mib={} used_mib={} headroom_mib={} pressure={} sleep_margin_us={} sleep_samples={}",budget>>20,target>>20,used>>20,target.saturating_sub(used)>>20,if budget==0 {"unknown"} else if used>=budget {"critical"} else if used>=target {"high"} else {"normal"},crate::pacing::margin().as_micros(),crate::pacing::samples())
}
#[cfg(test)] mod tests {use super::*; #[test] fn pressure(){assert!(snapshot(100,90,101).contains("pressure=critical"));assert!(snapshot(0,0,0).contains("pressure=unknown"));}}
