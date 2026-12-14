//! The manifest row click: adjust how much of a part type the next detachment takes.
//!
//! ## Which button, and Ctrl
//!
//! `GUI_HandleClick` forwards its mouse button to `GUI_ClickFunc` (`1` = left, `2` = right), so the
//! click dispatcher's entry is hooked to remember the button for the list call that follows
//! (`click_trampoline`).
//!
//! The engine's "whole stack" pass-through is **not** reachable from our rows: both
//! `CALL [list+0x378]` sites in `GUI_ClickFunc` pass a count of `1`, and the only branch that passes
//! the row's count needs the clicked element to be an editor library row. So the mod asks the
//! keyboard itself: `GetAsyncKeyState(VK_CONTROL)` at click time (event-time only, never per
//! frame). Rows only ever **add**: left one, Ctrl+left ten, right half of what is still free,
//! Ctrl+right the whole stack. Removing is the queue badges' job (`badges.rs`).
//!
//! ## Why a call-site hook, and why the entry hook also handles rows
//!
//! A row in the bottom panel is a real part object, and the list widget's click path is the same
//! one the shipworks uses:
//!
//! ```text
//! ObjectList_BuyPart 0x140163000
//!   0x14016300A  MOV EAX,R8D                      ; count
//!   0x14016300D  MOV R9,RDX                       ; clicked part
//!   0x140163010  MOV R8,[RCX+0xE90]               ; the list's linked node
//!   0x140163017  MOV RDI,RCX
//!   0x14016301A  MOV EDX,EAX
//!   0x14016301C  MOV RCX,R9
//!   0x14016301F  E8 DC E3 0B 00                  CALL Shop_BuyPart
//!   0x140163024  48 8B 17                        MOV RDX,[RDI]    ; continuation
//! ```
//!
//! `GUI_ClickFunc` calls the list's vtable slot `+0x378` with the clicked part and a count, so this
//! one call site sees every ordinary row click in every part list. The call is replaced: a row this
//! mod put in the panel queues part of that type and returns null (which makes `GUI_ClickFunc` drop
//! the click); every other part is passed to `Shop_BuyPart` unchanged.
//!
//! A mid-function call site is 0 mod 16, so the trampoline adds no alignment padding.
//!
//! **Resource and plane rows never reach that call.** At `0x14012f4af`, when the map-mode flag
//! (`0x1403ef368`) is clear (and again at `0x14012f766` for the other mode), `GUI_ClickFunc`'s
//! `INV_SLOT` branch compares the clicked row's linked part `m_oid` (`element+0xbc0` -> `+0x190`)
//! against the resource item ids `ITEM_HULL`, `ITEM_ARMOR`, `ITEM_FUEL`, `ITEM_AMMO`, `ITEM_LEG`,
//! `ITEM_ENGINES`, `ITEM_GUNS`, `ITEM_SENSORS`, `ITEM_EXPENDABLES`, `ITEM_CRAFTS`,
//! `ITEM_DEFENCE`, `ITEM_GENERATORS`, `ITEM_QUARTERS`, `ITEM_EMERGENCY` and the plane ids
//! `CRAFT_LA29`, `CRAFT_T7`, and jumps straight to the `RET` when one matches. A manifest row for
//! one of those types is therefore dropped before `ObjectList_BuyPart` is called. The entry hook
//! (`on_click`) resolves an `INV_SLOT` element's linked part at `+0xbc0` itself, queues it through
//! the same registry (`panel::row_oid`), and swallows the click.
//!
//! **Why the map mouse entry hook queues rows instead.** Hovering a `CRAFT_*` row makes `mainMap`
//! call `Gui_BuildBottomMenu` (`0x14014074a`), which creates the aircraft `LOADOUT_LIST`. While that
//! element exists, the click event itself calls `PlayerFleet_UpdatePartStock` over the map mouse
//! handling / map-instrument update, freeing the stock tree and rebuilding the panel before
//! `GUI_ClickFunc` runs. The cell keeps its address but its linked part `+0xbc0` is cleared or
//! rebound to a different row by the rebuild, so reading `+0xbc0` in `GUI_ClickFunc` sees `0` or a
//! different part ("the first clicks do nothing"). `Map_HandleMouseInput`'s entry still sees the
//! pre-rebuild row (`g_pHighlightedGuiElement`), so `on_map_mouse` queues the row there and marks
//! the click so `on_click` swallows the duplicate.
//!
//! The same `mainMap` call site is also skipped for manifest `CRAFT_*` rows: the loadout menu is
//! the launch path, and cargo planes in the hold must not launch (only flight-deck planes may). Vanilla
//! `CRAFT_*` rows (armed planes) are not in `panel::ROWS` and keep the launch menu.
//!
//! ## The reset button and the queue badges
//!
//! The same `GUI_ClickFunc` entry hook also swallows a click on `HF_CARGO_RESET` and on any queue
//! badge (`HF_CARGO_Q0`..`Q9`), so the map does not act on them. The hook answers a `bool` and the
//! trampoline skips the original function when it is set (`GUI_HandleClick` ignores the return
//! value), which is why the stolen prologue is the full 26-byte `hf_ally` pattern rather than the
//! five bytes the button stash used.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;

use patchy::{ReturnType, Trampoline};

use crate::{badges, config, engine, hold, mem, panel, reserve, reset};

/// `CALL Shop_BuyPart` inside `ObjectList_BuyPart`.
pub(crate) const SITE: usize = 0x1_4016_301f;
pub(crate) const STOLEN: [u8; 5] = [0xe8, 0xdc, 0xe3, 0x0b, 0x00];
pub(crate) const CONTINUATION: usize = 0x1_4016_3024;

/// The stock-list row element's identifier and the linked part body field it carries.
const ROW_SLOT_NAME: &[u8] = b"INV_SLOT\0";
const ROW_SLOT_PART: usize = 0xbc0;
/// The cargo panel's list widget; rows in other lists (e.g. the shipworks inventory) are not ours.
const CARGO_LIST_NAME: &[u8] = b"MAPMODE_CARGO_LIST\0";
const NODE_MASTER_TARGET: usize = 0x88;

/// `Map_HandleMouseInput` entry (first 5 bytes save RBX to the caller's shadow space).
///
/// The stock panel is rebuilt during the click handling itself when a plane loadout menu is
/// active, which clears or rebinds the clicked row's linked part before `GUI_ClickFunc` runs. The
/// map mouse entry still sees the pre-rebuild row, so manifest rows are queued here instead.
pub(crate) const MOUSE_SITE: usize = 0x1_4018_6ad0;
pub(crate) const MOUSE_STOLEN: [u8; 5] = [0x48, 0x89, 0x5c, 0x24, 0x10];
pub(crate) const MOUSE_CONTINUATION: usize = 0x1_4018_6ad5;
/// `g_pHighlightedGuiElement`: the row element under the click.
const HIGHLIGHTED_GUI: usize = 0x1_403c_0d58;

/// `CALL Gui_BuildBottomMenu` inside `mainMap` (`e8 d1 d0 0c 00`, continuation `0x14014074f`).
///
/// The call builds the loadout/launch bottom menu for the linked `CRAFT_*` part under the cursor;
/// the mod's hold rows reuse the `CRAFT_*` oid, so it must be skipped for those rows to keep
/// planes from launching out of cargo stowage.
pub(crate) const BOTTOM_MENU_SITE: usize = 0x1_4014_074a;
pub(crate) const BOTTOM_MENU_STOLEN: [u8; 5] = [0xe8, 0xd1, 0xd0, 0x0c, 0x00];
pub(crate) const BOTTOM_MENU_CONTINUATION: usize = 0x1_4014_074f;
const GUI_BUILD_BOTTOM_MENU: usize = 0x1_4020_d820;

/// `GUI_ClickFunc`, first 26 instruction bytes (`push rbp`..`push r15`, `LEA RBP,[RSP-0x2c08]`, `MOV EAX,0x2d08`).
pub(crate) const CLICK_SITE: usize = 0x1_4012_f120;
pub(crate) const CLICK_STOLEN: [u8; 26] = [
    0x40, 0x55, 0x53, 0x56, 0x57, 0x41, 0x54, 0x41, 0x55, 0x41, 0x56, 0x41, 0x57, 0x48, 0x8d, 0xac,
    0x24, 0xf8, 0xd3, 0xff, 0xff, 0xb8, 0x08, 0x2d, 0x00, 0x00,
];
pub(crate) const CLICK_CONTINUATION: usize = 0x1_4012_f13a;

const _: () = assert!(SITE == 0x14016301f);
const _: () = assert!(CONTINUATION == 0x140163024);
const _: () = assert!(CLICK_SITE == 0x14012f120);
const _: () = assert!(CLICK_CONTINUATION == 0x14012f13a);
const _: () = assert!(MOUSE_SITE == 0x140186ad0);
const _: () = assert!(MOUSE_CONTINUATION == 0x140186ad5);
const _: () = assert!(BOTTOM_MENU_SITE == 0x14014074a);
const _: () = assert!(BOTTOM_MENU_CONTINUATION == 0x14014074f);

static PANICKED: AtomicBool = AtomicBool::new(false);
static RESET_PANICKED: AtomicBool = AtomicBool::new(false);
static MENU_BLOCKED: AtomicBool = AtomicBool::new(false);
/// The button `GUI_ClickFunc` was entered with: `1` is left, `2` is right.
static BUTTON: AtomicU32 = AtomicU32::new(1);
/// A click `on_map_mouse` already queued, as `(element, button)`, so the following
/// `GUI_ClickFunc` call for the same click is swallowed instead of queueing twice.
static HANDLED_CLICK: Mutex<Option<(usize, u32)>> = Mutex::new(None);

/// Builds the `GUI_ClickFunc` entry detour that remembers the mouse button and can swallow a click.
///
/// The hand-written frame is the `hf_ally` recipe: save the four argument registers, call the
/// `bool` hook with ABI shadow space, restore them, and return before the original body when the
/// hook answers `1`. Pops do not change flags, so `test al,al` survives them.
pub(crate) fn click_trampoline() -> Trampoline {
    let mut code: Vec<u8> = vec![
        0x51, 0x52, 0x41, 0x50, 0x41, 0x51, // push rcx, rdx, r8, r9
        0x48, 0x83, 0xec, 0x28, // sub rsp, 0x28
        0x48, 0xb8, // mov rax, imm64
    ];
    code.extend((on_click as *const () as usize as u64).to_le_bytes());
    code.extend([
        0xff, 0xd0, // call rax
        0x48, 0x83, 0xc4, 0x28, // add rsp, 0x28
        0x84, 0xc0, // test al, al
        0x41, 0x59, 0x41, 0x58, 0x5a, 0x59, // pop r9, r8, rdx, rcx
    ]);
    code.extend([0x75, (CLICK_STOLEN.len() + 14) as u8]); // jnz handled (past replay+jump)
    code.extend(CLICK_STOLEN);
    code.extend([0xff, 0x25, 0, 0, 0, 0]); // jmp [rip+0]
    code.extend((CLICK_CONTINUATION as u64).to_le_bytes());
    code.push(0xc3); // handled: ret

    let mut trampoline = Trampoline::new();
    trampoline.bytes(&code);
    trampoline
}

/// `GUI_ClickFunc(context, element, mouseButton, id)`.
///
/// The button is stored for the row-click path; a click on a queue badge un-queues, a left click on
/// the reset button clears the queue, and both are swallowed so the map cannot act on them.
unsafe extern "C" fn on_click(_context: usize, element: usize, button: usize, _id: usize) -> bool {
    BUTTON.store(button as u32, Ordering::Relaxed);
    let ctrl = ctrl_held();

    if already_handled(element, button as u32) {
        return true;
    }
    if badges::click(element, button, ctrl) {
        return true;
    }
    if queue_slot_row(element, button, ctrl) {
        return true;
    }
    if !reset::is_control(element) {
        return false;
    }
    if button != 1 {
        return true;
    }

    if catch_unwind(AssertUnwindSafe(reset::activate)).is_err()
        && !RESET_PANICKED.swap(true, Ordering::Relaxed)
    {
        log::error!("hf_cargo: the reset click panicked; the click is swallowed");
    }
    true
}

/// Builds the `Map_HandleMouseInput` entry detour.
pub(crate) fn mouse_trampoline() -> Trampoline {
    let mut code: Vec<u8> = vec![
        0x51, 0x52, // push rcx, rdx
        0x48, 0x83, 0xec, 0x28, // sub rsp, 0x28
        0x48, 0xb8, // mov rax, imm64
    ];
    code.extend((on_map_mouse as *const () as usize as u64).to_le_bytes());
    code.extend([
        0xff, 0xd0, // call rax
        0x48, 0x83, 0xc4, 0x28, // add rsp, 0x28
        0x5a, 0x59, // pop rdx, rcx
    ]);
    code.extend(MOUSE_STOLEN);
    code.extend([0xff, 0x25, 0, 0, 0, 0]); // jmp [rip+0]
    code.extend((MOUSE_CONTINUATION as u64).to_le_bytes());
    let mut trampoline = Trampoline::new();
    trampoline.bytes(&code);
    trampoline
}

/// `Map_HandleMouseInput(mapState, mouseEvent)`: handles a manifest row click before the event
/// can rebuild the panel and clear the row's linked part.
unsafe extern "C" fn on_map_mouse(_map_state: usize, mouse_event: usize) {
    clear_handled();

    if mouse_event != 1 && mouse_event != 2 {
        return;
    }

    let element = mem::pointer(HIGHLIGHTED_GUI);
    let handled = catch_unwind(AssertUnwindSafe(|| {
        let Some(part) = manifest_row_part(element) else {
            return false;
        };
        queue_row(part, mouse_event as u32, ctrl_held())
    }));

    match handled {
        Ok(true) => {
            *HANDLED_CLICK
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) =
                Some((element, mouse_event as u32));
        }
        Ok(false) => {}
        Err(_) => {
            if !PANICKED.swap(true, Ordering::Relaxed) {
                log::error!("hf_cargo: the row click panicked; the click is swallowed");
            }
        }
    }
}

/// True and clears the marker when `on_map_mouse` already queued this click.
fn already_handled(element: usize, button: u32) -> bool {
    let mut handled = HANDLED_CLICK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if *handled == Some((element, button)) {
        *handled = None;
        true
    } else {
        false
    }
}

fn clear_handled() {
    *HANDLED_CLICK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
}

/// Replaces the `Gui_BuildBottomMenu(parent, part)` call inside `mainMap`.
///
/// The bottom menu is the aircraft loadout/launch UI that `mainMap` builds for `CRAFT_*` rows.
/// A hold manifest row is not a flight-deck plane, so it must not open that menu; `true` tells
/// `mainMap` the part was handled.
pub(crate) fn bottom_menu_trampoline() -> Trampoline {
    let mut trampoline = Trampoline::new();
    trampoline.preserved_call(on_bottom_menu as *const (), &[], &[], ReturnType::Rax);
    trampoline.relative_jump(BOTTOM_MENU_CONTINUATION);
    trampoline
}

unsafe extern "C" fn on_bottom_menu(parent: usize, part: usize) -> usize {
    let hold_plane = catch_unwind(AssertUnwindSafe(|| {
        part != 0 && panel::row_oid(part).is_some_and(|oid| oid.starts_with("CRAFT_"))
    }))
    .unwrap_or(false);

    if hold_plane {
        if !MENU_BLOCKED.swap(true, Ordering::Relaxed) && config::verbose() {
            log::info!(
                "hf_cargo: cargo plane rows do not open the launch menu; planes launch only from \
                 flight decks"
            );
        }
        return 1;
    }

    let build: unsafe extern "C" fn(usize, usize) -> usize =
        unsafe { std::mem::transmute(GUI_BUILD_BOTTOM_MENU) };
    // SAFETY: the same call the patched site made, with the site's own registers.
    unsafe { build(parent, part) }
}

/// The linked part body of a cargo-panel `INV_SLOT` row element, or `None` for any other GUI.
fn manifest_row_part(element: usize) -> Option<usize> {
    if !reset::name_is_element(element, ROW_SLOT_NAME) {
        return None;
    }
    let list = mem::pointer(element + NODE_MASTER_TARGET);
    if !reset::name_is_element(list, CARGO_LIST_NAME) {
        return None;
    }
    let part = mem::pointer(element + ROW_SLOT_PART);
    (part != 0).then_some(part)
}

/// Handles a manifest row that `GUI_ClickFunc` would drop before reaching `ObjectList_BuyPart`.
///
/// The stock list draws every row as an `INV_SLOT` element whose linked part body is at `+0xbc0`.
/// Resource items and planes are on `GUI_ClickFunc`'s map-mode ignore list, so the entry hook has
/// to resolve the row itself; ordinary part rows also arrive here and are consumed the same way.
fn queue_slot_row(element: usize, button: usize, ctrl: bool) -> bool {
    let Some(part) = manifest_row_part(element) else {
        return false;
    };

    match catch_unwind(AssertUnwindSafe(|| queue_row(part, button as u32, ctrl))) {
        Ok(handled) => handled,
        Err(_) => {
            if !PANICKED.swap(true, Ordering::Relaxed) {
                log::error!("hf_cargo: the row click panicked; the click is swallowed");
            }
            true
        }
    }
}

/// True while either Ctrl is down.
///
/// Read at click time only, so the guarded-read cost rule does not apply. The engine's own modifier
/// is not usable here: our row clicks always reach `ObjectList_BuyPart` with a count of 1.
fn ctrl_held() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL};

    // SAFETY: a thread-safe user32 query with no arguments but the virtual-key code.
    unsafe { GetAsyncKeyState(VK_CONTROL as i32) < 0 }
}

/// Builds the call-site detour. `RCX`/`RDX`/`R8` still hold `Shop_BuyPart`'s arguments.
pub(crate) fn trampoline() -> Trampoline {
    let mut trampoline = Trampoline::new();
    trampoline.preserved_call(on_buy as *const (), &[], &[], ReturnType::Rax);
    trampoline.relative_jump(CONTINUATION);
    trampoline
}

/// Adds a manifest row's click amount to the reserve. Returns `false` for any other part.
///
/// `count` from the list is always `1` for our rows; the button and Ctrl decide the amount instead.
fn queue_row(part: usize, button: u32, ctrl: bool) -> bool {
    let Some(oid) = panel::row_oid(part) else {
        return false;
    };
    reset::play_button_click();
    let fleet = engine::player_fleet();
    let held = hold::count_oid(fleet, &oid);

    let queued = i64::from(reserve::queued(&oid));
    let free = i64::from(held) - queued;
    let delta = match (button, ctrl) {
        _ if free <= 0 => 0,
        (2, true) => free,
        (2, false) => (free + 1).div_euclid(2),
        (1, true) => free.min(10),
        _ => 1,
    };

    if delta == 0 {
        if config::verbose() {
            log::info!("hf_cargo: {oid} already fully queued ({queued}/{held})");
        }
    } else {
        let reserved = reserve::adjust(fleet, &oid, delta, held);
        if config::verbose() {
            log::info!("hf_cargo: {oid} queued {reserved}/{held} (+{delta}) for the next detach");
        }
    }

    // Update the row count and the badge grid in place. A full stock refresh would free the
    // row under the cursor and strand its part-info card (see `panel::refresh_counts`).
    panel::refresh_counts();
    true
}

/// `ObjectList_BuyPart`'s `Shop_BuyPart(part, count, linkedNode)` call, replaced.
///
/// `count` is the list's requested quantity, which is always `1` for our rows; the button and Ctrl
/// decide the amount instead. A manifest row consumes the click and queues the part type; rows
/// on `GUI_ClickFunc`'s ignore list are already handled by [`queue_slot_row`].
unsafe extern "C" fn on_buy(part: usize, count: i32, linked: usize) -> usize {
    let handled = catch_unwind(AssertUnwindSafe(|| {
        queue_row(part, BUTTON.load(Ordering::Relaxed), ctrl_held())
    }));

    match handled {
        // A manifest row: the click is consumed, nothing is taken from the stock.
        Ok(true) => 0,
        Ok(false) => {
            let buy: unsafe extern "C" fn(usize, i32, usize) -> usize =
                unsafe { std::mem::transmute(SHOP_BUY_PART) };
            // SAFETY: the same call the patched site makes, with the site's own registers.
            unsafe { buy(part, count, linked) }
        }
        Err(_) => {
            if !PANICKED.swap(true, Ordering::Relaxed) {
                log::error!("hf_cargo: the row click panicked; the click is swallowed");
            }
            0
        }
    }
}

/// `Shop_BuyPart`.
const SHOP_BUY_PART: usize = 0x1_4022_1400;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_site_is_the_list_buy_call() {
        assert_eq!(SITE, 0x14016301f);
        assert_eq!(CONTINUATION, 0x140163024);
        assert_eq!(STOLEN, [0xe8, 0xdc, 0xe3, 0x0b, 0x00]);
    }

    #[test]
    fn the_stolen_call_targets_shop_buy_part() {
        let displacement = i32::from_le_bytes([STOLEN[1], STOLEN[2], STOLEN[3], STOLEN[4]]);
        let target = (SITE as i64 + 5 + displacement as i64) as usize;
        assert_eq!(target, SHOP_BUY_PART);
    }

    #[test]
    fn the_stock_row_slot_layout_is_the_1163_one() {
        assert_eq!(ROW_SLOT_NAME, b"INV_SLOT\0");
        assert_eq!(ROW_SLOT_PART, 0xbc0);
        assert_eq!(CARGO_LIST_NAME, b"MAPMODE_CARGO_LIST\0");
        assert_eq!(NODE_MASTER_TARGET, 0x88);
    }

    #[test]
    fn the_map_mouse_and_launch_menu_sites_are_the_1163_ones() {
        assert_eq!(MOUSE_SITE, 0x140186ad0);
        assert_eq!(MOUSE_CONTINUATION, MOUSE_SITE + MOUSE_STOLEN.len());
        assert_eq!(BOTTOM_MENU_SITE, 0x14014074a);
        assert_eq!(
            BOTTOM_MENU_CONTINUATION,
            BOTTOM_MENU_SITE + BOTTOM_MENU_STOLEN.len()
        );
        let displacement = i32::from_le_bytes([
            BOTTOM_MENU_STOLEN[1],
            BOTTOM_MENU_STOLEN[2],
            BOTTOM_MENU_STOLEN[3],
            BOTTOM_MENU_STOLEN[4],
        ]);
        let target = (BOTTOM_MENU_SITE as i64 + 5 + displacement as i64) as usize;
        assert_eq!(target, GUI_BUILD_BOTTOM_MENU);
    }

    #[test]
    fn the_button_hook_is_the_click_dispatcher_entry() {
        assert_eq!(CLICK_SITE, 0x14012f120);
        assert_eq!(CLICK_CONTINUATION, CLICK_SITE + CLICK_STOLEN.len());
        assert_eq!(
            &CLICK_STOLEN[..5],
            [0x40, 0x55, 0x53, 0x56, 0x57],
            "PUSH RBP; PUSH RBX; PUSH RSI; PUSH RDI"
        );
    }
}
