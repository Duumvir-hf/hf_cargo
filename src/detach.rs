//! The detach split: the reserved part types and a share of the repair parts follow the new fleet.
//!
//! ## The hook
//!
//! `Escadra_DetachShips` `0x1402017a0` builds the `DETACHMENT` fleet, moves the selected ships into
//! it and appends it **last** to `Profile.escadras`. It never touches the hold (`+0x520`) or the
//! repair parts (`+0x478`), so vanilla sends a detachment out with an empty hold and zero RP
//! (play-confirmed 2026-12-13).
//!
//! ```text
//! 0x1402017a0  48 8B C4               MOV RAX,RSP          ; entry, stolen
//! 0x1402017a3  48 89 58 10            MOV [RAX+0x10],RBX
//! ...
//! 0x140201f7f  E8 ...                 CALL PlayerFleet_UpdatePartStock
//! ...
//! 0x140202005  C3                     RET                  ; the only exit, stolen
//! ```
//!
//! Two hooks:
//! - the entry records how many fleets `Profile.escadras` held, so the `RET` can tell whether a
//!   fleet was actually appended (the function also returns early when nothing is selected);
//! - the `RET` moves the reserve and the RP share, then refreshes the panel and both fleets'
//!   capacities. At that `RET` the epilogue has already popped the saved registers, so the stack is
//!   **8 mod 16** and the trampoline pads by 8, exactly like a function entry.
//!
//! ## What moves
//!
//! - **Cargo**: every hold stack whose `m_oid` the player reserved (`reserve.rs`), moved with
//!   `Shop_ReturnItemToPlayer` - the same call `Escadra_MergeAdjacentFleet` uses in the other
//!   direction. The split is not blocked by the new fleet's capacity: it may end up overloaded, and
//!   the overload law then slows it down.
//! - **Repair parts**: a share proportional to the detached ships' number, so a 1-of-3 split takes a
//!   third of the fleet's RP. RP is a speed budget and leaving it all behind made the detachment
//!   repair at half rate for free (design note), so this is on by default and `split_repair_parts`
//!   turns it off.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use patchy::{ReturnType, Trampoline};

use crate::{config, engine, hold, overload, reserve, stock};

/// `Escadra_DetachShips`, first instruction.
pub(crate) const SITE: usize = 0x1_4020_17a0;
pub(crate) const STOLEN: [u8; 7] = [
    0x48, 0x8b, 0xc4, // MOV RAX,RSP
    0x48, 0x89, 0x58, 0x10, // MOV [RAX+0x10],RBX
];
pub(crate) const CONTINUATION: usize = 0x1_4020_17a7;

/// The function's only `RET`, followed by `INT3` padding.
pub(crate) const RET_SITE: usize = 0x1_4020_2005;
pub(crate) const RET_STOLEN: [u8; 5] = [0xc3, 0xcc, 0xcc, 0xcc, 0xcc];

const _: () = assert!(SITE == 0x1402017a0);
const _: () = assert!(CONTINUATION == 0x1402017a7);
const _: () = assert!(RET_SITE == 0x140202005);

const SUB_RSP_8: [u8; 4] = [0x48, 0x83, 0xec, 0x08];
const ADD_RSP_8: [u8; 4] = [0x48, 0x83, 0xc4, 0x08];
const RET: [u8; 1] = [0xc3];

/// Fleets in `Profile.escadras` when the detach started.
static ENTRY_ESCADRAS: AtomicUsize = AtomicUsize::new(0);
static PANICKED: AtomicBool = AtomicBool::new(false);

/// Builds the entry detour that records the fleet count.
pub(crate) fn entry_trampoline() -> Trampoline {
    let mut trampoline = Trampoline::new();

    // A function entry is 8 mod 16, so pad by 8 for the callback.
    trampoline.bytes(&SUB_RSP_8);
    trampoline.preserved_call(on_entry as *const (), &[], &[], ReturnType::None);
    trampoline.bytes(&ADD_RSP_8);

    trampoline.bytes(&STOLEN);
    trampoline.relative_jump(CONTINUATION);

    trampoline
}

/// Builds the `RET` detour that performs the split and returns.
pub(crate) fn ret_trampoline() -> Trampoline {
    let mut trampoline = Trampoline::new();

    // At the RET the stack is 8 mod 16, the same as a function entry.
    trampoline.bytes(&SUB_RSP_8);
    trampoline.preserved_call(on_detached as *const (), &[], &[], ReturnType::None);
    trampoline.bytes(&ADD_RSP_8);

    trampoline.bytes(&RET);
    trampoline
}

unsafe extern "C" fn on_entry() {
    ENTRY_ESCADRAS.store(engine::escadras_len(), Ordering::Relaxed);
}

unsafe extern "C" fn on_detached() {
    if catch_unwind(AssertUnwindSafe(split)).is_err() && !PANICKED.swap(true, Ordering::Relaxed) {
        log::error!(
            "hf_cargo: the detach split panicked; the new fleet keeps the vanilla behaviour"
        );
    }
}

/// Applies the reserve and the RP share to the fleet the detach just appended.
fn split() {
    let parent = engine::player_fleet();
    if parent == 0 {
        return;
    }

    // An early return (nothing selected, no ships) leaves the fleet list untouched.
    let fleets = engine::escadras_len();
    if fleets <= ENTRY_ESCADRAS.load(Ordering::Relaxed) {
        return;
    }

    let new_fleet = engine::last_escadra();
    if new_fleet == 0 || new_fleet == parent {
        return;
    }

    // Only a fleet vanilla just flagged as a detachment may receive the reserve. An early return
    // that still changed the list for another reason must not hand cargo to a random fleet.
    if !engine::is_detachment(new_fleet) {
        log::warn!("hf_cargo: the last fleet {new_fleet:#x} is not a detachment; nothing split");
        return;
    }

    let moved = move_reserved_cargo(parent, new_fleet);
    let repair_parts = split_repair_parts(parent, new_fleet);

    if moved.is_empty() && repair_parts.is_none() {
        return;
    }

    // The detach already refreshed the panel for the parent, before the hold changed.
    stock::refresh_panel();
    refresh_capacity(parent);
    refresh_capacity(new_fleet);

    // SAFETY: both fleets are live and the map is on the game thread.
    unsafe {
        engine::recalculate(parent);
        engine::recalculate(new_fleet);
    }

    let cargo = if moved.is_empty() {
        "no cargo".to_string()
    } else {
        moved.join(", ")
    };
    let repair_parts = match repair_parts {
        Some((before, share)) => format!(", repair parts {before:.0} -> {share:.0}"),
        None => String::new(),
    };

    // Every detach is logged: a second detach can reuse the same fleet pointer, and de-duplicating
    // the repeated line hid one on 2026-12-13.
    log::info!("hf_cargo: detach {new_fleet:#x}: moved {cargo}{repair_parts}");
}

/// Moves the reserved quantity of each part type into the new fleet's hold.
///
/// A whole stack goes through `Shop_ReturnItemToPlayer` (after the item's `+0x68` pre-detach). A
/// partial quantity is split off as a fresh library part with that count, and the source stack is
/// shrunk only after the transfer succeeded. Each move is verified against the destination's own
/// manifest, because the transfer reports success in `AL` and the parts arrive only when the item is
/// detached first.
fn move_reserved_cargo(parent: usize, new_fleet: usize) -> Vec<String> {
    if engine::inventory(new_fleet) == 0 {
        return Vec::new();
    }

    let reserved = reserve::take();
    if reserved.is_empty() {
        return Vec::new();
    }

    let children = engine::children(engine::inventory(parent));
    let mut moved = Vec::new();

    for (oid, want) in reserved {
        let mut remaining = want;

        for &child in &children {
            if remaining == 0 {
                break;
            }
            if engine::oid(child).as_deref() != Some(oid.as_str()) {
                continue;
            }

            let stack = engine::part_count(child);
            let take = remaining.min(stack);
            let before = hold::count_oid(new_fleet, &oid);

            let handled = if take >= stack {
                // SAFETY: the child is a live hold item; the game's own transfer detaches it from
                // the parent's list and appends the instantiated part to the destination hold.
                unsafe { engine::return_item_to_hold(new_fleet, child) }
            } else {
                split_from_stack(new_fleet, child, &oid, stack, take)
            };

            let after = hold::count_oid(new_fleet, &oid);
            if handled && after > before {
                moved.push(format!("{oid} x{}", after - before));
                remaining = remaining.saturating_sub(take);
                continue;
            }

            // The whole-stack transfer refused the item after its pre-detach: put it back rather
            // than orphan it. (A successful transfer kills the source item, so only a live one is
            // re-added; a refused partial split never touched the source stack.)
            if take >= stack && engine::body_alive(child) {
                // SAFETY: the item is detached and alive.
                unsafe { engine::add_to_hold(parent, child) };
            }
            log::warn!(
                "hf_cargo: the detach could not move {oid} into the new fleet's hold \
                 ({before} -> {after}, returned {handled})"
            );
        }

        if remaining > 0 {
            log::warn!(
                "hf_cargo: {oid}: {remaining} reserved but no longer in the hold; left as is"
            );
        }
    }

    moved
}

/// Splits `take` units off a stack, hands them to the new fleet and shrinks the source stack.
///
/// The fresh part comes from the part library (`new_part`) so the transfer has an unmounted item,
/// which is the same shape the probe and the shop use. The source stack is only touched after the
/// transfer succeeded.
fn split_from_stack(new_fleet: usize, child: usize, oid: &str, stack: u32, take: u32) -> bool {
    let Some(part) = engine::new_part(oid) else {
        return false;
    };

    // SAFETY: `part` is a fresh, unmounted library copy built by `new_part`.
    unsafe { engine::set_count(part, take) };

    // SAFETY: `part` has no master, so the transfer can instantiate it into the destination hold.
    let handled = unsafe { engine::return_item_to_hold(new_fleet, part) };
    if handled {
        // SAFETY: the source stack is a live hold child; the split leaves at least one unit.
        unsafe { engine::set_count(child, stack - take) };
    } else {
        // SAFETY: the part is ours and never entered a list.
        unsafe { engine::kill_item(part) };
    }

    handled
}

/// Moves a ship-count share of the fleet's repair parts into the new fleet.
///
/// Returns `(repair parts before the split, the share)` when anything moved.
fn split_repair_parts(parent: usize, new_fleet: usize) -> Option<(f32, f32)> {
    if !config::get().split_repair_parts {
        return None;
    }

    let before = engine::spare_parts(parent);
    if before <= 0.0 {
        return None;
    }

    let detached = engine::ships(new_fleet).len();
    let remaining = engine::ships(parent).len();
    let total = detached + remaining;
    if detached == 0 || total == 0 {
        return None;
    }

    let share = before * detached as f32 / total as f32;
    if !share.is_finite() || share <= 0.0 {
        return None;
    }

    let current = engine::spare_parts(new_fleet);
    // SAFETY: both fleets are live and on the game thread.
    unsafe {
        engine::set_spare_parts(parent, before - share);
        engine::set_spare_parts(new_fleet, current + share);
    }

    Some((before, share))
}

/// Recomputes a fleet's capacity cache and the overload table, so the recalc above uses it.
fn refresh_capacity(fleet: usize) {
    let settings = config::settings();
    let scan = hold::scan(fleet, &settings);
    let capacity = hold::capacity(&scan, &settings);

    // SAFETY: the fleet is live; this is the same write the stock refresh makes.
    unsafe { engine::set_capacity(fleet, capacity) };
    overload::remember(fleet, capacity);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_entry_is_the_detach() {
        assert_eq!(SITE, 0x1402017a0);
        assert_eq!(CONTINUATION, 0x1402017a7);
        assert_eq!(STOLEN.len(), 7);
        assert_eq!(&STOLEN[..3], &[0x48, 0x8b, 0xc4], "MOV RAX,RSP");
        assert_eq!(
            &STOLEN[3..],
            &[0x48, 0x89, 0x58, 0x10],
            "MOV [RAX+0x10],RBX"
        );
    }

    #[test]
    fn the_ret_is_the_only_exit() {
        assert_eq!(RET_SITE, 0x140202005);
        assert_eq!(RET_STOLEN[0], 0xc3);
        assert_eq!(&RET_STOLEN[1..], &[0xcc, 0xcc, 0xcc, 0xcc]);
    }
}
