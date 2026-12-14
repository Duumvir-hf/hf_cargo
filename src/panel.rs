//! The cargo panel's manifest rows.
//!
//! ## The hook
//!
//! `PlayerFleet_UpdatePartStock` ends by rebinding the bottom panel's object list to its freshly
//! rebuilt stock tree:
//!
//! ```text
//! 0x14027118e  48 8B 0D F3 AD 7B 03   MOV RCX,[0x143a2bf88]   ; the stock tree
//! 0x140271195  E8 46 E9 FF FF         CALL MapMode_BindCargoPanel
//! 0x14027119a  48 8B 5C 24 68         MOV RBX,[RSP+0x68]      ; continuation
//! ```
//!
//! The call is replaced by a detour whose callback receives the same tree in `RCX`: it appends the
//! hold's manifest as rows and then makes the vanilla bind call itself. A mid-function call site is
//! already aligned for a call, so the trampoline adds no padding.
//!
//! ## Rows
//!
//! A row is what the vanilla stock rows are: a real part object whose `m_count` (`+0x7a8`) is the
//! number shown. `engine::add_row` builds them the way `PlayerFleet_UpdatePartStock` does, so the
//! widget's assumption (every child is a part) holds.
//!
//! The row objects are also the mod's click targets: the list's buy virtual (`ObjectList_BuyPart`)
//! hands a clicked row to `Shop_BuyPart`, and `click.rs` intercepts that call for the rows recorded
//! here. The registry is replaced on every bind because `PlayerFleet_UpdatePartStock` frees the
//! previous tree and its rows.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use patchy::{ReturnType, Trampoline};

use crate::{config, engine, hold, reserve};

/// `CALL MapMode_BindCargoPanel` inside `PlayerFleet_UpdatePartStock`.
pub(crate) const SITE: usize = 0x1_4027_1195;
pub(crate) const STOLEN: [u8; 5] = [0xe8, 0x46, 0xe9, 0xff, 0xff];
pub(crate) const CONTINUATION: usize = 0x1_4027_119a;

const _: () = assert!(SITE == 0x140271195);
const _: () = assert!(CONTINUATION == 0x14027119a);

static REENTRANT: AtomicBool = AtomicBool::new(false);
static PANICKED: AtomicBool = AtomicBool::new(false);
static WARNED: AtomicBool = AtomicBool::new(false);

/// The rows this bind created: `(row object, m_oid)`.
static ROWS: Mutex<Vec<(usize, String)>> = Mutex::new(Vec::new());

/// Builds the call-site detour. The callback's argument is the tree the game was about to bind.
pub(crate) fn trampoline() -> Trampoline {
    let mut trampoline = Trampoline::new();
    trampoline.preserved_call(on_bind as *const (), &[], &[], ReturnType::None);
    trampoline.relative_jump(CONTINUATION);
    trampoline
}

unsafe extern "C" fn on_bind(tree: usize) {
    // A plane squadron, a city or a missile is not a fleet, so the panel must not show a fleet's
    // hold for it. An empty bind is also what clears the list the selection hook had emptied.
    let non_fleet = crate::selection::is_non_fleet();

    // The previous tree is gone by now; only rows created in this bind may be clicked.
    ROWS.lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clear();

    if !non_fleet && !REENTRANT.swap(true, Ordering::Relaxed) {
        if catch_unwind(AssertUnwindSafe(|| unsafe { append_rows(tree) })).is_err()
            && !PANICKED.swap(true, Ordering::Relaxed)
        {
            log::error!("hf_cargo: the panel hook panicked; the panel shows vanilla rows only");
        }
        REENTRANT.store(false, Ordering::Relaxed);
    }

    // SAFETY: the patched call's own tree, on the game thread; `0` clears the list.
    unsafe { engine::bind_panel(if non_fleet { 0 } else { tree }) };

    // The panel exists only after the vanilla bind; the button and the queue badges are its
    // children.
    if !non_fleet {
        crate::reset::ensure();
        crate::badges::ensure();
    }
}

/// The `m_oid` of a row this build put in the panel, or `None` for any other part.
///
/// The pointer identity is the primary test; the `m_oid` read guards against a stale pointer that
/// was freed by a later bind and reused by another object.
pub(crate) fn row_oid(part: usize) -> Option<String> {
    if part == 0 {
        return None;
    }

    let registered = {
        let rows = ROWS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        rows.iter()
            .find(|(row, _)| *row == part)
            .map(|(_, oid)| oid.clone())
    }?;

    if engine::oid(part).as_deref() == Some(registered.as_str()) {
        Some(registered)
    } else {
        None
    }
}

/// Re-writes every manifest row's remaining count and refreshes the queue badges.
///
/// A queue change never adds or removes a row, so this is all a click has to do. It deliberately
/// does **not** re-run `PlayerFleet_UpdatePartStock`: that frees the stock tree, and the row under
/// the cursor is the engine's hovered body, whose part-info card is closed by that body's own
/// hover-leave. Freeing the body mid-click strands the card on screen - the "stuck overview tab".
pub(crate) fn refresh_counts() {
    let fleet = engine::player_fleet();
    if fleet == 0 {
        return;
    }

    let manifest = hold::manifest(fleet);
    let reserved = reserve::reserved();
    {
        let rows = ROWS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        for (row, oid) in rows.iter() {
            let held = manifest
                .iter()
                .find(|(name, _)| name == oid)
                .map(|(_, count)| *count)
                .unwrap_or(0);
            let queued = reserved
                .iter()
                .find(|(name, _)| name == oid)
                .map(|(_, count)| *count)
                .unwrap_or(0);
            engine::set_row_count(*row, held.saturating_sub(queued));
        }
    }

    crate::badges::ensure();
}

/// # Safety
///
/// `tree` must be the live stock tree the vanilla call was about to bind.
unsafe fn append_rows(tree: usize) {
    if tree == 0 {
        return;
    }

    // A plane squadron, a city or a missile is not a fleet: the hold is not theirs to show.
    if crate::selection::is_non_fleet() {
        log::debug!("hf_cargo: non-fleet selection; the hold list stays empty");
        return;
    }

    let fleet = engine::player_fleet();
    if fleet == 0 {
        return;
    }

    // The reserve belongs to the selected fleet; a stale one is dropped here.
    reserve::sync(fleet);

    let reserved = reserve::reserved();
    let manifest = hold::manifest(fleet);
    if manifest.is_empty() {
        return;
    }

    let mut rows = Vec::with_capacity(manifest.len());
    let mut added = 0_usize;
    for (oid, held) in &manifest {
        let reserved_here = reserved
            .iter()
            .find(|(reserved_oid, _)| reserved_oid == oid)
            .map(|(_, count)| *count)
            .unwrap_or(0);
        let remaining = held.saturating_sub(reserved_here);

        match engine::add_row(tree, oid, remaining) {
            Some(row) => {
                added += 1;
                rows.push((row, oid.clone()));
            }
            None => {
                if !WARNED.swap(true, Ordering::Relaxed) {
                    log::warn!(
                        "hf_cargo: could not add a panel row for {oid}; the part may not be in \
                         OL.seria"
                    );
                }
            }
        }
    }

    *ROWS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = rows;

    if config::get().verbose_logging {
        log::info!(
            "hf_cargo: panel bound to {} manifest row(s) plus the vanilla stock",
            added
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_site_is_the_vanilla_bind_call() {
        assert_eq!(SITE, 0x140271195);
        assert_eq!(CONTINUATION, 0x14027119a);
        assert_eq!(STOLEN, [0xe8, 0x46, 0xe9, 0xff, 0xff]);
    }

    #[test]
    fn the_stolen_call_targets_the_bind_function() {
        let displacement = i32::from_le_bytes([STOLEN[1], STOLEN[2], STOLEN[3], STOLEN[4]]);
        let target = (SITE as i64 + 5 + displacement as i64) as usize;
        assert_eq!(target, engine::MAP_MODE_BIND_CARGO_PANEL);
    }
}
