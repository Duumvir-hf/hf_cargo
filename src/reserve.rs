//! The detachment reserve: how many of each held part type the next detach takes.
//!
//! The reserve is a `m_oid -> count` map, capped at what the hold has at click time. It belongs to
//! the selected fleet, so it is dropped when the selection moves to another fleet or a campaign
//! loads, and a detachment empties it.
//!
//! Interaction is deliberate: a manifest row only ever **adds** (left click one, Ctrl+left ten,
//! right click half of what is still free, Ctrl+right the whole stack), and the queue badges only
//! ever **remove** (left one, Ctrl+left ten, right half, Ctrl+right all). The engine's own
//! whole-stack modifier is not reachable from our rows, so the mod reads Ctrl itself (`click.rs`).
//!
//! The panel shows `held - reserved` on the row and the queued types as badges next to the reset
//! button (`badges.rs`), so a click has two visible effects without moving rows around.

use std::collections::BTreeMap;
use std::sync::Mutex;

#[derive(Default)]
struct State {
    /// The fleet the reserve belongs to; `0` until the first stock refresh names one.
    fleet: usize,
    counts: BTreeMap<String, u32>,
}

static STATE: Mutex<State> = Mutex::new(State {
    fleet: 0,
    counts: BTreeMap::new(),
});

fn lock() -> std::sync::MutexGuard<'static, State> {
    STATE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Binds the reserve to the selected fleet, dropping it when the selection moves.
///
/// A save load also lands here with a different fleet pointer, so a stale reserve cannot survive a
/// campaign change.
pub(crate) fn sync(fleet: usize) {
    if fleet == 0 {
        return;
    }

    let mut state = lock();
    if state.fleet != fleet {
        state.fleet = fleet;
        state.counts.clear();
    }
}

/// Adds `delta` to one part type's reservation, clamped to `0..=held`, and returns the new count.
pub(crate) fn adjust(fleet: usize, oid: &str, delta: i64, held: u32) -> u32 {
    if oid.is_empty() {
        return 0;
    }

    let mut state = lock();
    if state.fleet != fleet {
        state.fleet = fleet;
        state.counts.clear();
    }

    let current = state.counts.get(oid).copied().unwrap_or(0);
    let updated = (i64::from(current) + delta).clamp(0, i64::from(held)) as u32;
    if updated == 0 {
        state.counts.remove(oid);
    } else {
        state.counts.insert(oid.to_string(), updated);
    }
    updated
}

/// The reserved counts, in `m_oid` order.
pub(crate) fn reserved() -> Vec<(String, u32)> {
    lock()
        .counts
        .iter()
        .map(|(oid, count)| (oid.clone(), *count))
        .collect()
}

/// How many of one part type are queued right now.
pub(crate) fn queued(oid: &str) -> u32 {
    lock().counts.get(oid).copied().unwrap_or(0)
}

/// Drops the reserve without touching the selected fleet, and returns how many part types it held.
pub(crate) fn clear() -> usize {
    let mut state = lock();
    let cleared = state.counts.len();
    state.counts.clear();
    cleared
}

/// Takes the reserve for a detach: returns it and leaves the reserve empty.
pub(crate) fn take() -> Vec<(String, u32)> {
    let mut state = lock();
    std::mem::take(&mut state.counts).into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reset() {
        let mut state = lock();
        state.fleet = 0;
        state.counts.clear();
    }

    #[test]
    fn a_click_reserves_one_and_a_right_click_releases_it() {
        reset();
        sync(0x1000);

        assert_eq!(adjust(0x1000, "MDL_ENGINE_02", 1, 3), 1);
        assert_eq!(reserved(), vec![("MDL_ENGINE_02".to_string(), 1)]);
        assert_eq!(adjust(0x1000, "MDL_ENGINE_02", -1, 3), 0);
        assert!(reserved().is_empty());
    }

    #[test]
    fn the_reservation_is_clamped_to_the_held_stack() {
        reset();
        sync(0x1000);

        assert_eq!(adjust(0x1000, "MDL_EVAC", 1, 6), 1);
        assert_eq!(adjust(0x1000, "MDL_EVAC", 10, 6), 6, "capped at held");
        assert_eq!(adjust(0x1000, "MDL_EVAC", -100, 6), 0, "floored at zero");
    }

    #[test]
    fn the_reserve_is_dropped_when_the_selected_fleet_changes() {
        reset();
        sync(0x1000);
        adjust(0x1000, "MDL_GUN_01", 1, 5);
        assert_eq!(reserved().len(), 1);

        sync(0x2000);
        assert!(reserved().is_empty(), "another fleet keeps no reserve");

        adjust(0x2000, "MDL_GUN_01", 2, 5);
        adjust(0x1000, "MDL_GUN_01", 1, 5);
        assert_eq!(
            reserved(),
            vec![("MDL_GUN_01".to_string(), 1)],
            "the first adjustment on a new fleet replaces the old reserve"
        );
    }

    #[test]
    fn clearing_the_reserve_keeps_the_fleet_and_reports_the_types() {
        reset();
        sync(0x1000);
        adjust(0x1000, "A", 2, 2);
        adjust(0x1000, "B", 1, 1);

        assert_eq!(clear(), 2);
        assert!(reserved().is_empty());

        adjust(0x1000, "A", 1, 2);
        assert_eq!(
            reserved(),
            vec![("A".to_string(), 1)],
            "the same fleet still owns the (now empty) reserve"
        );
    }

    #[test]
    fn taking_the_reserve_empties_it() {
        reset();
        sync(0x1000);
        adjust(0x1000, "A", 2, 2);
        adjust(0x1000, "B", 1, 1);

        assert_eq!(take(), vec![("A".to_string(), 2), ("B".to_string(), 1)]);
        assert!(reserved().is_empty());
    }

    #[test]
    fn an_empty_oid_is_never_reserved() {
        reset();
        assert_eq!(adjust(0x1000, "", 1, 5), 0);
        assert!(reserved().is_empty());
    }
}
