//! Policies extracted from validated V2.40; behavior unchanged.
const MIB: u64 = 1 << 20;
const GIB: u64 = 1 << 30;
const LEGACY_HEAP: u64 = 128 * MIB;
const MARGIN: u64 = 512 * MIB;
const LIVE_CAP: u64 = 16 * MIB;
pub fn choose_heap(
    requested: u64,
    budget: u64,
    headroom: u64,
    active: bool,
) -> u64 {
    if !active || budget == 0 || budget >= 10 * GIB {
        return LEGACY_HEAP.max(requested);
    }

    let preferred = if headroom <= 512 * MIB {
        32 * MIB
    } else if headroom <= GIB {
        64 * MIB
    } else {
        LEGACY_HEAP
    };

    preferred.max(requested)
        .next_multiple_of(64 << 10)
}

pub fn reclaim_delay(
    active: bool,
    tight: bool,
    budget: u64,
    target: u64,
    used: u64,
) -> Option<u64> {
    if !tight || budget == 0 {
        return None;
    }

    if !active {
        return (used >= target).then_some(5_000);
    }

    if used >= budget {
        Some(500)
    } else if used >= target {
        Some(2_000)
    } else if target.saturating_sub(used) <= 256 * MIB {
        Some(5_000)
    } else {
        None
    }
}

pub fn texture_cache_policy(
    target: u64,
    used: u64,
    previous: u64,
    normal: u64,
) -> u64 {
    let room = target.saturating_sub(used);

    let emergency = normal.min(32 * MIB);
    let compact = normal.min(64 * MIB);
    let moderate = normal.min(128 * MIB);

    if room <= 64 * MIB
        || (previous == emergency && room < 256 * MIB)
    {
        emergency
    } else if room <= 256 * MIB
        || (previous == compact && room < 512 * MIB)
    {
        compact
    } else if room <= 768 * MIB
        || (previous == moderate && room < GIB)
    {
        moderate
    } else {
        normal
    }
}

pub fn cap_for_headroom(room: u64) -> u64 {
    if room < MARGIN { 0 }
    else if room < 768 * MIB { 4 * MIB }
    else if room < 1024 * MIB { 8 * MIB }
    else { LIVE_CAP }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn native_caps() {
        for (room, cap) in [(0,0),(511,0),(512,4),(767,4),(768,8),(1023,8),(1024,16)] {
            assert_eq!(cap_for_headroom(room*MIB),cap*MIB);
        }
    }
}
