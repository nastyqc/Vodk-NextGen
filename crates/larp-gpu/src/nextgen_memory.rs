//! NextGen adaptive GPU buffer heap policy.
//!
//! Existing allocations are never resized or relocated.
//! Only newly created card-local heaps use this policy.

use std::sync::OnceLock;

const MIB: u64 = 1 << 20;
#[cfg(test)]
const GIB: u64 = 1 << 30;

pub(crate) const LEGACY_HEAP: u64 = 128 * MIB;

fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();

    *ON.get_or_init(|| {
        let on = std::env::var("NEXTGEN_MEMORY")
            .is_ok_and(|v| v.trim() == "1");

        tracing::info!(on, "NextGen Adaptive Heap Manager");

        on
    })
}

use nextgen_core::memory::choose_heap;

pub(crate) fn card_heap_size(requested: u64) -> u64 {
    if !enabled() {
        return LEGACY_HEAP;
    }

    let Some(f) = crate::cardmem::figures() else {
        return LEGACY_HEAP;
    };

    choose_heap(
        requested,
        f.budget,
        f.target().saturating_sub(f.used),
        true,
    )
}

/// Idle delay for a fully empty card-local spare heap.
/// None means retaining the spare.
use nextgen_core::memory::reclaim_delay;

pub(crate) fn card_reclaim_delay() -> Option<u64> {
    if !crate::cardmem::tight_budget() {
        return None;
    }

    let f = crate::cardmem::figures()?;

    reclaim_delay(
        enabled(),
        true,
        f.budget,
        f.target(),
        f.used,
    )
}

pub(crate) fn idle_long_enough(
    empty_since: Option<u64>,
    now: u64,
    delay: u64,
) -> bool {
    empty_since.is_some_and(
        |since| now.saturating_sub(since) >= delay
    )
}

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

static HEAP32: AtomicU64 = AtomicU64::new(0);
static HEAP64: AtomicU64 = AtomicU64::new(0);
static HEAP128: AtomicU64 = AtomicU64::new(0);

static ALLOCATED: AtomicU64 = AtomicU64::new(0);
static RELEASED: AtomicU64 = AtomicU64::new(0);

static RECLAIMED: AtomicU64 = AtomicU64::new(0);
static RECLAIM_COUNT: AtomicU64 = AtomicU64::new(0);

pub(crate) fn heap_created(bytes: u64) {
    ALLOCATED.fetch_add(bytes, Relaxed);

    match bytes {
        n if n == 32 * MIB => {
            HEAP32.fetch_add(1, Relaxed);
        }
        n if n == 64 * MIB => {
            HEAP64.fetch_add(1, Relaxed);
        }
        n if n == 128 * MIB => {
            HEAP128.fetch_add(1, Relaxed);
        }
        _ => {}
    }
}

pub(crate) fn heap_released(bytes: u64) {
    RELEASED.fetch_add(bytes, Relaxed);
}

pub(crate) fn heap_reclaimed(bytes: u64) {
    RECLAIMED.fetch_add(bytes, Relaxed);
    RECLAIM_COUNT.fetch_add(1, Relaxed);
}

pub(crate) fn telemetry() -> String {
    let released = RELEASED.load(Relaxed);
    let allocated = ALLOCATED.load(Relaxed);

    format!(
        "NextGen memory: active={} heaps32={} heaps64={} \
         heaps128={} allocated={}MiB released={}MiB \
         retained={}MiB reclaimed={}MiB reclaim_count={} texture_cache_limit={}MiB",
        enabled(),
        HEAP32.load(Relaxed),
        HEAP64.load(Relaxed),
        HEAP128.load(Relaxed),
        allocated / MIB,
        released / MIB,
        allocated.saturating_sub(released) / MIB,
        RECLAIMED.load(Relaxed) / MIB,
        RECLAIM_COUNT.load(Relaxed),
        TEXTURE_CACHE_LIMIT.load(Relaxed) / MIB,
    )
}

use nextgen_core::memory::texture_cache_policy;

static TEXTURE_CACHE_LIMIT: AtomicU64 = AtomicU64::new(0);

pub(crate) fn texture_cache_limit(
    target: u64,
    used: u64,
    previous: u64,
    normal: u64,
    legacy: u64,
    cap: Option<u64>,
) -> u64 {
    let limit = if let Some(explicit) = cap {
        explicit
    } else if enabled() {
        texture_cache_policy(target, used, previous, normal)
    } else {
        legacy
    };

    TEXTURE_CACHE_LIMIT.store(limit, Relaxed);
    limit
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texture_cache_four_pressure_levels() {
        let target = 7 * GIB;
        let normal = 256 * MIB;

        for (room, expected) in [
            (2048, 256),
            (768, 128),
            (256, 64),
            (64, 32),
            (0, 32),
        ] {
            assert_eq!(
                texture_cache_policy(
                    target,
                    target - room * MIB,
                    normal,
                    normal,
                ),
                expected * MIB
            );
        }
    }

    #[test]
    fn texture_cache_hysteresis() {
        let target = 7 * GIB;
        let normal = 256 * MIB;

        for (room, previous, expected) in [
            (128, 32, 32),
            (256, 32, 64),
            (400, 64, 64),
            (512, 64, 128),
            (900, 128, 128),
            (1024, 128, 256),
        ] {
            assert_eq!(
                texture_cache_policy(
                    target,
                    target - room * MIB,
                    previous * MIB,
                    normal,
                ),
                expected * MIB
            );
        }
    }

    #[test]
    fn texture_cache_never_exceeds_normal_limit() {
        let target = 2 * GIB;

        for normal in [0, 16 * MIB, 64 * MIB, 128 * MIB] {
            for used in [0, GIB, target, 3 * GIB] {
                assert!(
                    texture_cache_policy(
                        target, used, normal, normal
                    ) <= normal
                );
            }
        }
    }

    #[test]
    fn texture_cache_honours_explicit_override() {
        assert_eq!(
            texture_cache_limit(
                7 * GIB, 8 * GIB, 0,
                256 * MIB, 64 * MIB,
                Some(0),
            ),
            0
        );

        assert_eq!(
            texture_cache_limit(
                7 * GIB, 8 * GIB, 0,
                256 * MIB, 64 * MIB,
                Some(512 * MIB),
            ),
            512 * MIB
        );
    }


    #[test]
    fn reclaim_disabled_preserves_legacy_policy() {
        let budget = 8 * GIB;
        let target = 7 * GIB;

        assert_eq!(
            reclaim_delay(false, true, budget, target, target - 1),
            None
        );

        assert_eq!(
            reclaim_delay(false, true, budget, target, target),
            Some(5_000)
        );

        assert_eq!(
            reclaim_delay(false, true, budget, target, budget),
            Some(5_000)
        );
    }

    #[test]
    fn reclaim_preserves_spare_with_headroom() {
        assert_eq!(
            reclaim_delay(true, true, 8 * GIB, 7 * GIB, 6 * GIB),
            None
        );
    }

    #[test]
    fn reclaim_anticipates_memory_pressure() {
        let target = 7 * GIB;

        assert_eq!(
            reclaim_delay(
                true, true, 8 * GIB, target, target - 256 * MIB
            ),
            Some(5_000)
        );
    }

    #[test]
    fn reclaim_reacts_to_pressure() {
        assert_eq!(
            reclaim_delay(true, true, 8 * GIB, 7 * GIB, 7 * GIB),
            Some(2_000)
        );

        assert_eq!(
            reclaim_delay(true, true, 8 * GIB, 7 * GIB, 8 * GIB),
            Some(500)
        );
    }

    #[test]
    fn reclaim_requires_known_tight_budget() {
        assert_eq!(
            reclaim_delay(true, false, 16 * GIB, 15 * GIB, 16 * GIB),
            None
        );

        assert_eq!(
            reclaim_delay(true, true, 0, 0, 0),
            None
        );
    }

    #[test]
    fn reclaim_requires_continuous_idle_time() {
        for delay in [500, 2_000, 5_000] {
            assert!(!idle_long_enough(None, 20_000, delay));

            assert!(!idle_long_enough(Some(1_000), 999, delay));

            assert!(!idle_long_enough(
                Some(1_000), 1_000 + delay - 1, delay
            ));

            assert!(idle_long_enough(
                Some(1_000), 1_000 + delay, delay
            ));
        }
    }


    #[test]
    fn disabled_keeps_legacy_size() {
        assert_eq!(
            choose_heap(MIB, 8 * GIB, 0, false),
            LEGACY_HEAP
        );
    }

    #[test]
    fn unknown_budget_keeps_legacy_size() {
        assert_eq!(
            choose_heap(MIB, 0, 0, true),
            LEGACY_HEAP
        );
    }

    #[test]
    fn large_budget_keeps_legacy_size() {
        assert_eq!(
            choose_heap(MIB, 16 * GIB, 0, true),
            LEGACY_HEAP
        );
    }

    #[test]
    fn compact_heap_under_pressure() {
        assert_eq!(
            choose_heap(8 * MIB, 8 * GIB, 256 * MIB, true),
            32 * MIB
        );
    }

    #[test]
    fn medium_heap_with_headroom() {
        assert_eq!(
            choose_heap(MIB, 8 * GIB, 768 * MIB, true),
            64 * MIB
        );
    }

    #[test]
    fn relaxed_pressure_keeps_large_heap() {
        assert_eq!(
            choose_heap(MIB, 8 * GIB, 2 * GIB, true),
            LEGACY_HEAP
        );
    }

    #[test]
    fn capacity_always_fits_request() {
        for requested in [1, MIB, 16 * MIB, 32 * MIB] {
            let capacity = choose_heap(
                requested, 8 * GIB, 0, true
            );

            assert!(capacity >= requested);
            assert_eq!(capacity % (64 << 10), 0);
        }
    }
}