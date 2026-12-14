//! The overload law: a fleet above its capacity moves slower and burns more fuel per distance.
//!
//! ## Where it plugs in
//!
//! `Escadra_RecalculateAggregateStats` `0x14011b450` is the only writer of the fleet speed
//! (`+0x158`), of the per-distance fuel sums (`+0x4a8`, `+0x4b0`) and of their ratio (`+0x4b8`).
//! It has exactly one `RET`, at `0x14011b9f4`, so the law is applied there, after the vanilla values
//! are written: speed `*= factor`, the three fuel-per-distance values `/= factor`.
//!
//! Two hooks:
//! - the entry (`0x14011b450`, eight stolen bytes) only remembers `this`, because the single `RET`
//!   hook needs the fleet pointer and every register is dead by then;
//! - the `RET` (`0x14011b9f4`) runs the callback and returns. At the `RET` the stack is back to its
//!   entry state plus the return address, i.e. **8 mod 16**, so the trampoline pads by 8 for the
//!   call exactly like a function entry does.
//!
//! ## Which fleets
//!
//! Capacity is expensive (a walk of every part of every ship) and the recalc runs for AI fleets too,
//! possibly every frame. The stock refresh already computes the selected fleet's capacity, so it
//! records that here; the recalc hook only looks it up. A fleet with no recorded capacity is left
//! vanilla - the mod never guesses.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;

use patchy::{ReturnType, Trampoline};

use crate::{config, engine, hold, mem};

/// `Escadra_RecalculateAggregateStats`, first instruction.
pub(crate) const SITE: usize = 0x1_4011_b450;
pub(crate) const STOLEN: [u8; 8] = [
    0x48, 0x8b, 0xc4, // MOV RAX,RSP
    0x56, // PUSH RSI
    0x48, 0x83, 0xec, 0x70, // SUB RSP,0x70
];
pub(crate) const CONTINUATION: usize = 0x1_4011_b458;

/// The function's only `RET`, followed by `INT3` padding.
pub(crate) const RET_SITE: usize = 0x1_4011_b9f4;
pub(crate) const RET_STOLEN: [u8; 5] = [0xc3, 0xcc, 0xcc, 0xcc, 0xcc];
/// The instruction after the patched `RET`. Never reached: the trampoline returns, but it documents
/// what the five patched bytes cover.
#[allow(dead_code)]
pub(crate) const RET_CONTINUATION: usize = 0x1_4011_b9f9;

const _: () = assert!(SITE == 0x14011b450);
const _: () = assert!(CONTINUATION == 0x14011b458);
const _: () = assert!(RET_SITE == 0x14011b9f4);

const SUB_RSP_8: [u8; 4] = [0x48, 0x83, 0xec, 0x08];
const ADD_RSP_8: [u8; 4] = [0x48, 0x83, 0xc4, 0x08];
const RET: [u8; 1] = [0xc3];

static CURRENT_FLEET: AtomicUsize = AtomicUsize::new(0);
static PANICKED: AtomicBool = AtomicBool::new(false);
static LAST: Mutex<Option<String>> = Mutex::new(None);

/// The capacity the stock refresh last computed for each fleet, keyed by fleet and hold pointers.
static CAPACITIES: Mutex<Vec<Capacity>> = Mutex::new(Vec::new());

#[derive(Clone, Copy)]
struct Capacity {
    fleet: usize,
    inventory: usize,
    capacity: i32,
}

/// How many fleets keep a cached capacity. Player fleets number in the single digits.
const MAX_CAPACITIES: usize = 32;

/// Builds the entry detour that remembers the fleet pointer.
pub(crate) fn entry_trampoline() -> Trampoline {
    let mut trampoline = Trampoline::new();

    trampoline.bytes(&SUB_RSP_8);
    trampoline.preserved_call(on_entry as *const (), &[], &[], ReturnType::None);
    trampoline.bytes(&ADD_RSP_8);

    trampoline.bytes(&STOLEN);
    trampoline.relative_jump(CONTINUATION);

    trampoline
}

/// Builds the `RET` detour that applies the law and returns.
pub(crate) fn ret_trampoline() -> Trampoline {
    let mut trampoline = Trampoline::new();

    // At the RET the stack is 8 mod 16, the same as a function entry.
    trampoline.bytes(&SUB_RSP_8);
    trampoline.preserved_call(on_recalculated as *const (), &[], &[], ReturnType::None);
    trampoline.bytes(&ADD_RSP_8);

    trampoline.bytes(&RET);
    trampoline
}

unsafe extern "C" fn on_entry(fleet: usize) {
    CURRENT_FLEET.store(fleet, Ordering::Relaxed);
}

unsafe extern "C" fn on_recalculated() {
    if catch_unwind(AssertUnwindSafe(|| unsafe { apply() })).is_err() {
        if !PANICKED.swap(true, Ordering::Relaxed) {
            log::error!("hf_cargo: the overload hook panicked; fleets move unloaded");
        }
    }
}

/// Records a capacity for a fleet, replacing any earlier value.
pub(crate) fn remember(fleet: usize, capacity: i32) {
    if fleet == 0 {
        return;
    }

    let inventory = engine::inventory(fleet);
    let mut capacities = CAPACITIES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());

    capacities.retain(|entry| entry.fleet != fleet);
    if capacities.len() == MAX_CAPACITIES {
        capacities.remove(0);
    }
    capacities.push(Capacity {
        fleet,
        inventory,
        capacity,
    });
}

/// The capacity remembered for this fleet, if its hold is still the one it was computed with.
fn capacity_of(fleet: usize) -> Option<i32> {
    let inventory = engine::inventory(fleet);
    let capacities = CAPACITIES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    capacities
        .iter()
        .rev()
        .find(|entry| entry.fleet == fleet && entry.inventory == inventory)
        .map(|entry| entry.capacity)
}

/// # Safety
///
/// Called from the game's own aggregate-stat recalculation, on the game thread.
unsafe fn apply() {
    if !config::get().apply_overload {
        return;
    }

    let fleet = CURRENT_FLEET.load(Ordering::Relaxed);
    if fleet == 0 {
        return;
    }

    let Some(capacity) = capacity_of(fleet) else {
        return;
    };

    let settings = config::settings();
    let used = settings.used(&hold::manifest(fleet));
    let factor = settings.overload_factor(used, capacity);
    if factor >= 1.0 {
        return;
    }

    // One read proves the whole block the law touches (+0x158 .. +0x4c0) readable and writable.
    if !mem::readable(
        fleet + engine::ESCADRA_SPEED,
        engine::ESCADRA_FUEL_RATIO + 8 - engine::ESCADRA_SPEED,
    ) {
        return;
    }

    // SAFETY: the block was just proved readable; the fields are the ones the recalc writes.
    let (speed, scaled) = unsafe {
        let speed = mem::read::<f32>(fleet + engine::ESCADRA_SPEED);
        let scaled = speed * factor;
        if !scaled.is_finite() || scaled < 0.0 {
            return;
        }
        mem::write::<f32>(fleet + engine::ESCADRA_SPEED, scaled);

        for field in [engine::ESCADRA_FUEL_RATE, engine::ESCADRA_FUEL_RATE_ALT] {
            let value = mem::read::<f64>(fleet + field);
            mem::write::<f64>(fleet + field, value / factor as f64);
        }

        let ratio = mem::read::<f32>(fleet + engine::ESCADRA_FUEL_RATIO);
        mem::write::<f32>(fleet + engine::ESCADRA_FUEL_RATIO, ratio / factor);

        (speed, scaled)
    };

    let summary = format!(
        "overloaded {factor:.2}: capacity {capacity}, cargo {used}, speed {speed:.1} -> {scaled:.1}"
    );
    let changed = {
        let mut last = LAST.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let changed = last.as_deref() != Some(summary.as_str());
        *last = Some(summary.clone());
        changed
    };
    if changed || config::get().verbose_logging {
        log::info!("hf_cargo: fleet {fleet:#x} {summary}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_entry_is_the_recalculation() {
        assert_eq!(SITE, 0x14011b450);
        assert_eq!(CONTINUATION, 0x14011b458);
        assert_eq!(STOLEN.len(), 8);
    }

    #[test]
    fn the_ret_is_the_only_one() {
        assert_eq!(RET_SITE, 0x14011b9f4);
        assert_eq!(RET_STOLEN[0], 0xc3);
    }

    #[test]
    fn a_remembered_capacity_comes_back_and_is_replaced_not_duplicated() {
        CAPACITIES
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clear();

        assert_eq!(capacity_of(0x1000), None, "nothing remembered yet");
        remember(0x1000, 12);
        assert_eq!(capacity_of(0x1000), Some(12));
        remember(0x1000, 30);
        assert_eq!(capacity_of(0x1000), Some(30), "the later value wins");
        assert_eq!(
            CAPACITIES
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .len(),
            1,
            "one entry per fleet"
        );
    }
}
