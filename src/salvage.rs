//! Refreshing the cargo panel when the game puts something into the hold behind our back.
//!
//! ## The gap
//!
//! `PlayerFleet_UpdatePartStock` runs on fleet selection, merge, detach and the map GUI start, but
//! **not** when salvage drops items into `m_inventory`. The player sees the salvaged part only after
//! switching fleets and back (2026-12-13 play check).
//!
//! ## The hook
//!
//! `recoverWreckageCircle?` `0x14027d3a0` hands each recovered item to `addSalvageToPlayerInv`
//! `0x1402262c0` in a loop:
//!
//! ```text
//! 0x14027da10  48 8B D7            MOV RDX,RDI
//! 0x14027da13  48 8B 0B            MOV RCX,[RBX]
//! 0x14027da16  E8 A5 88 FA FF      CALL addSalvageToPlayerInv
//! 0x14027da1b  48 83 C3 08         ADD RBX,0x8            ; continuation
//! ```
//!
//! The call is replaced: the callback calls the original with the same two registers, then asks for
//! a stock refresh. A mid-function call site is already aligned for a call, so the trampoline adds
//! no padding. The call's return value is unused by the caller.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};

use patchy::{ReturnType, Trampoline};

/// `CALL addSalvageToPlayerInv` inside `recoverWreckageCircle?`.
pub(crate) const SITE: usize = 0x1_4027_da16;
pub(crate) const STOLEN: [u8; 5] = [0xe8, 0xa5, 0x88, 0xfa, 0xff];
pub(crate) const CONTINUATION: usize = 0x1_4027_da1b;

const _: () = assert!(SITE == 0x14027da16);
const _: () = assert!(CONTINUATION == 0x14027da1b);

/// `addSalvageToPlayerInv` itself.
const ADD_SALVAGE_TO_PLAYER_INV: usize = 0x1_4022_62c0;

static PANICKED: AtomicBool = AtomicBool::new(false);

/// Builds the call-site detour.
pub(crate) fn trampoline() -> Trampoline {
    let mut trampoline = Trampoline::new();
    trampoline.preserved_call(on_salvage as *const (), &[], &[], ReturnType::None);
    trampoline.relative_jump(CONTINUATION);
    trampoline
}

unsafe extern "C" fn on_salvage(item: usize, context: usize) {
    let add: unsafe extern "C" fn(usize, usize) =
        unsafe { std::mem::transmute(ADD_SALVAGE_TO_PLAYER_INV) };
    // SAFETY: the same call the patched site makes, with the site's own registers.
    unsafe { add(item, context) };

    if catch_unwind(AssertUnwindSafe(|| crate::stock::refresh_panel())).is_err()
        && !PANICKED.swap(true, Ordering::Relaxed)
    {
        log::error!(
            "hf_cargo: the salvage refresh panicked; the panel updates on the next selection"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_site_is_the_salvage_call() {
        assert_eq!(SITE, 0x14027da16);
        assert_eq!(CONTINUATION, 0x14027da1b);
        assert_eq!(STOLEN, [0xe8, 0xa5, 0x88, 0xfa, 0xff]);
    }

    #[test]
    fn the_stolen_call_targets_the_salvage_function() {
        let displacement = i32::from_le_bytes([STOLEN[1], STOLEN[2], STOLEN[3], STOLEN[4]]);
        let target = (SITE as i64 + 5 + displacement as i64) as usize;
        assert_eq!(target, ADD_SALVAGE_TO_PLAYER_INV);
    }
}
