//! Admission policy for the Adaptive Hybrid Streaming Engine.
//!
//! Rates are sampled from real cache operations, including OS caching.
//! No synthetic I/O runs while the title draws frames.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

const MIB: u64 = 1 << 20;
const MIN_BLOCK: usize = 16 << 10;
pub(super) const MAX_BLOCK: usize = 1 << 20;
const ACTIVE_LIMIT: usize = 3;
static ACTIVE: AtomicUsize = AtomicUsize::new(0);
static READ_RATE: AtomicU64 = AtomicU64::new(0);
static DECODE_RATE: AtomicU64 = AtomicU64::new(0);

pub(super) fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("NEXTGEN_ADAPTIVE_STREAMING").is_ok_and(|v| v.trim() == "1"))
}

pub(super) struct RequestInFlight(bool);

impl RequestInFlight {
    pub(super) fn begin() -> Self {
        let on = enabled();
        if on {
            ACTIVE.fetch_add(1, Relaxed);
        }
        Self(on)
    }
}

impl Drop for RequestInFlight {
    fn drop(&mut self) {
        if self.0 {
            ACTIVE.fetch_sub(1, Relaxed);
        }
    }
}

/// Limit samples and smooth them, so one filesystem-cache hit or one slow
/// read does not switch the policy for every following asset.
fn observe(rate: &AtomicU64, bytes: usize, time: Duration) {
    if bytes < MIN_BLOCK || time.is_zero() {
        return;
    }
    let bps = (bytes as f64 / time.as_secs_f64()) as u64;
    let bps = bps.clamp(16 * MIB, 8 * 1024 * MIB);
    let _ = rate.fetch_update(Relaxed, Relaxed, |old| {
        Some(if old == 0 { bps } else { (7 * old + bps) / 8 })
    });
}

pub(super) fn read_rate(bytes: usize, elapsed: Duration) {
    observe(&READ_RATE, bytes, elapsed);
}

pub(super) fn decode_rate(bytes: usize, elapsed: Duration) {
    observe(&DECODE_RATE, bytes, elapsed);
}

pub(super) fn ram_available() -> bool {
    static SAMPLE: OnceLock<(Instant, AtomicU64)> = OnceLock::new();
    static FREE: AtomicU64 = AtomicU64::new(0);
    let (epoch, last) = SAMPLE.get_or_init(|| (Instant::now(), AtomicU64::new(0)));
    let now = (epoch.elapsed().as_secs()).saturating_add(1);
    if last.load(Relaxed) != now && last.swap(now, Relaxed) != now {
        // SAFETY: this Win32 call fills a stack structure of the given size.
        let mut mem: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
        mem.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        if unsafe { GlobalMemoryStatusEx(&mut mem) } != 0 {
            FREE.store(mem.ullAvailPhys, Relaxed);
        } else {
            FREE.store(0, Relaxed);
        }
    }
    FREE.load(Relaxed) >= 2 * 1024 * MIB
}

pub(super) fn queue_limit(on: bool, ram_ok: bool) -> u64 {
    if !on { 256 * MIB } else if ram_ok { 96 * MIB } else { 24 * MIB }
}

pub(super) fn retain_limit() -> usize {
    if enabled() && !ram_available() { 256 << 10 } else { 8 << 20 }
}

pub(super) fn worth_compressing(raw: usize, packed: usize, read_bps: u64, decode_bps: u64) -> bool {
    // Keep at least a quarter off disk and enough headroom to cover CPU decode.
    if raw == 0 || packed > raw - raw / 4 || read_bps == 0 || decode_bps == 0 {
        return false;
    }
    let saved = (raw - packed) as u128;
    saved * u128::from(decode_bps) * 4 > raw as u128 * u128::from(read_bps) * 5
}

pub(super) struct Compressor {
    encoder: Option<zstd::bulk::Compressor<'static>>,
    // Recheck a class periodically if samples in it were not worth keeping.
    cooldown: [u8; 7],
    out: Vec<u8>,
}

impl Compressor {
    pub(super) fn new(on: bool) -> Self {
        Self { encoder: on.then(|| zstd::bulk::Compressor::new(1).ok()).flatten(), cooldown: [0; 7], out: Vec::new() }
    }

    pub(super) fn pack(&mut self, bytes: &[u8]) -> Option<&[u8]> {
        let encoder = self.encoder.as_mut()?;
        if !(MIN_BLOCK..=MAX_BLOCK).contains(&bytes.len()) || ACTIVE.load(Relaxed) >= ACTIVE_LIMIT || !ram_available() {
            return None;
        }
        // A bounded size class avoids repeatedly trying similar, already
        // dense texture blocks, but lets later compressible assets qualify.
        let class = (bytes.len().ilog2() - MIN_BLOCK.ilog2()) as usize;
        let cooldown = &mut self.cooldown[class];
        if *cooldown != 0 {
            *cooldown -= 1;
            return None;
        }
        let max = zstd::zstd_safe::compress_bound(bytes.len());
        self.out.resize(max + 4, 0);
        let began = Instant::now();
        let n = encoder.compress_to_buffer(bytes, &mut self.out[4..]).ok()?;
        let packing_time = began.elapsed();
        let read = READ_RATE.load(Relaxed);
        let decode = DECODE_RATE.load(Relaxed);
        if !worth_compressing(bytes.len(), n + 4, if read == 0 { 700 * MIB } else { read }, if decode == 0 { 1800 * MIB } else { decode }) {
            *cooldown = if packing_time > Duration::from_millis(1) { 31 } else { 7 };
            return None;
        }
        self.out[..4].copy_from_slice(&(bytes.len() as u32).to_le_bytes());
        Some(&self.out[..n + 4])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_limits_preserve_legacy_and_shrink_under_pressure() {
        assert_eq!(queue_limit(false, false), 256 * MIB);
        assert_eq!(queue_limit(true, true), 96 * MIB);
        assert_eq!(queue_limit(true, false), 24 * MIB);
    }

    #[test]
    fn routing_accounts_for_transfer_and_decode_cost() {
        assert!(worth_compressing(100, 30, 500, 1800));
        assert!(!worth_compressing(100, 76, 500, 1800));
        assert!(!worth_compressing(100, 30, 3000, 1000));
    }
}
