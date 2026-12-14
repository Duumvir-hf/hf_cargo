//! What the strategic map has selected, so the cargo panel never shows the wrong fleet's hold.
//!
//! ## Why
//!
//! The cargo panel is a *fleet* panel, but the map selection is not always a fleet: clicking a plane
//! squadron (a `MapCraft`) leaves the panel showing whatever fleet was selected before, and the game
//! does not re-run `PlayerFleet_UpdatePartStock` for a non-fleet selection. The player sees the old
//! fleet's hold labelled as the squadron's (play check 2026-12-13).
//!
//! ## The hook
//!
//! Every map click that selects something goes through `Map_SetSelectedObject` `0x1402521c0`:
//!
//! ```text
//! 0x1402521c0  48 83 EC 28                  SUB RSP,0x28
//! 0x1402521c4  48 8B D1                     MOV RDX,RCX          ; the selected object
//! 0x1402521c7  48 8D 0D 7A 37 7C 03         LEA RCX,[0x143a15948] ; the selection link
//! 0x1402521ce  E8 0D 2C F4 FF               CALL SetLink
//! ```
//!
//! The detour replays the two instructions and runs the callback with the object still in `RCX`.
//! The callback clears the list immediately for anything that is not an `Escadra` (class `0x147`).
//!
//! The bind hook asks [`is_non_fleet`], which reads the **live** selection link (`0x143a15948`, the
//! node at `+0x8`) instead of a remembered class: when a plane squadron returns to its carrier the
//! game refreshes the fleet stock without necessarily going through `Map_SetSelectedObject`, and a
//! remembered class would keep the panel empty (play report 2026-12-13: launch a plane, click the
//! squadron, order it back, the cargo bay stays empty).

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};

use patchy::{ReturnType, Trampoline};

use crate::{engine, mem};

/// `Map_SetSelectedObject`, first instruction.
pub(crate) const SITE: usize = 0x1_4025_21c0;
pub(crate) const STOLEN: [u8; 7] = [
    0x48, 0x83, 0xec, 0x28, // SUB RSP,0x28
    0x48, 0x8b, 0xd1, // MOV RDX,RCX
];
pub(crate) const CONTINUATION: usize = 0x1_4025_21c7;

/// The static `Link` `Map_SetSelectedObject` writes; its node is the selected object.
pub(crate) const SELECTION_LINK: usize = 0x1_43a_15948;

const _: () = assert!(SITE == 0x1402521c0);
const _: () = assert!(CONTINUATION == 0x1402521c7);
const _: () = assert!(SELECTION_LINK == 0x143a15948);

const SUB_RSP_8: [u8; 4] = [0x48, 0x83, 0xec, 0x08];
const ADD_RSP_8: [u8; 4] = [0x48, 0x83, 0xc4, 0x08];

/// `Escadra` class code; anything else is not a fleet.
const ESCADRA_CLASS: i32 = 0x147;

static CLEARING: AtomicBool = AtomicBool::new(false);

/// Builds the function-entry detour.
pub(crate) fn trampoline() -> Trampoline {
    let mut trampoline = Trampoline::new();

    // A function entry is 8 mod 16, so pad by 8 for the callback.
    trampoline.bytes(&SUB_RSP_8);
    trampoline.preserved_call(on_selected as *const (), &[], &[], ReturnType::None);
    trampoline.bytes(&ADD_RSP_8);

    trampoline.bytes(&STOLEN);
    trampoline.relative_jump(CONTINUATION);

    trampoline
}

fn class_is_non_fleet(class: i32) -> bool {
    class != 0 && class != ESCADRA_CLASS
}

/// True when the map's *current* selection is not a fleet, so the panel must not show a hold.
///
/// The live link is authoritative; a craft that has returned to its carrier no longer hides the
/// fleet's hold even though the last `Map_SetSelectedObject` was the craft.
pub(crate) fn is_non_fleet() -> bool {
    let selected = mem::pointer(SELECTION_LINK + engine::LINK_NODE_OFFSET);
    if selected == 0 {
        return false;
    }

    class_is_non_fleet(engine::class_code(selected))
}

unsafe extern "C" fn on_selected(selected: usize) {
    // SAFETY: `RCX` is the object `GUI_ClickFunc` is selecting.
    let class = engine::class_code(selected);
    if !class_is_non_fleet(class) {
        return;
    }

    // Clear the list right away when the panel already exists; creating the panel just to empty it
    // would be a visible pop on every city click.
    if !engine::cargo_panel_exists() || CLEARING.swap(true, Ordering::Relaxed) {
        return;
    }

    if catch_unwind(AssertUnwindSafe(|| unsafe { engine::bind_panel(0) })).is_err() {
        log::warn!("hf_cargo: clearing the cargo panel for a non-fleet selection failed");
    }

    CLEARING.store(false, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_site_is_the_map_selection_setter() {
        assert_eq!(SITE, 0x1402521c0);
        assert_eq!(CONTINUATION, 0x1402521c7);
        assert_eq!(STOLEN.len(), 7);
    }

    #[test]
    fn only_a_fleet_counts_as_a_fleet_selection() {
        assert!(!class_is_non_fleet(0), "nothing selected yet");
        assert!(
            !class_is_non_fleet(ESCADRA_CLASS),
            "an escadra keeps the panel"
        );
        assert!(class_is_non_fleet(0x2f), "a creature is not a fleet");
    }
}
