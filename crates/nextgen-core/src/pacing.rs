//! Opt-in adaptive sleep margin; does not change frame deadlines.
use std::sync::{OnceLock, atomic::{AtomicU64, Ordering::Relaxed}};
use std::time::Duration;
static OVERSHOOT: AtomicU64 = AtomicU64::new(1250);
static SAMPLES: AtomicU64 = AtomicU64::new(0);
pub fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("NEXTGEN_V3_PACING").is_ok_and(|v| v.trim()=="1"))
}
fn update(old:u64, sample:u64)->u64 { (old*7 + sample.min(5000))/8 }
fn margin_us(overshoot:u64)->u64 { overshoot.saturating_add(250).clamp(250,2000) }
pub fn margin()->Duration { Duration::from_micros(margin_us(OVERSHOOT.load(Relaxed))) }
pub fn observe(overshoot:Duration) {
    let sample=overshoot.as_micros().min(5000) as u64;
    let _=OVERSHOOT.fetch_update(Relaxed,Relaxed,|old| Some(update(old,sample)));
    SAMPLES.fetch_add(1,Relaxed);
}
pub fn samples()->u64 { SAMPLES.load(Relaxed) }
#[cfg(test)] mod tests { use super::*;
    #[test] fn bounded_margin(){assert_eq!(margin_us(0),250);assert_eq!(margin_us(1250),1500);assert_eq!(margin_us(u64::MAX),2000);}
    #[test] fn smoothing(){assert_eq!(update(1000,1800),1100);assert_eq!(update(0,u64::MAX),625);}
}
