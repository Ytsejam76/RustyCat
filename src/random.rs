use std::sync::LazyLock;
use std::sync::atomic::{AtomicU16, Ordering};

use crate::constants::*;

static RANDOM_STATE: LazyLock<AtomicU16> = LazyLock::new(|| AtomicU16::new(RANDOM_SEED));

// CS:2dfd
#[inline]
fn step(mut tv: u16) -> u16 {
    let th: u16 = (tv >> 8) & 0x00FF;
    tv = (tv >> 1) | (((((tv & 0x00FF) ^ th) >> 1) & 0x0001) << 15);
    tv
}

#[inline]
pub fn random() -> u16 {
    let mut cur = RANDOM_STATE.load(Ordering::Relaxed);
    loop {
        let nxt = step(cur);
        if RANDOM_STATE
            .compare_exchange_weak(cur, nxt, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
        {
            return nxt;
        }
        cur = RANDOM_STATE.load(Ordering::Relaxed);
    }
}

#[inline]
pub fn random_masked(mask: u16) -> u16 {
    random() & mask
}

#[inline]
pub fn random8() -> u16 {
    random_masked(0xFF)
}

// ex:set ts=4 sw=4 et:
