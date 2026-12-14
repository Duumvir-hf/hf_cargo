//! The queued-part badges: one tile per reserved part type, right of the reset button.
//!
//! ## One element, one button
//!
//! A badge is a **single** native `Gui` child of the cargo panel: its rich label draws the part
//! icon (`{animation=<icon>}`), and a small draw wrapper added to that element's vtable paints the
//! caption above the icon and the queued amount in the icon's bottom-left corner. That is exactly
//! how the stock cargo tiles are painted (`Gui_RenderElementPass` draws the caption and count with
//! `Text_DrawRotatedLabel` around the body's icon), so the badge is one click target with one hover
//! state and nothing extra to wire.
//!
//! ## Text
//!
//! Both texts use `flash_large_shadow` at scale 1.0 through `Font_SetupByName` +
//! `Text_DrawRotatedLabel`, the calls the tile pass itself makes. The caption is the engine's own
//! **single-byte glyph string** (`Gui_LookupStringByKey` with the `m_oid`) - CP1251 Cyrillic, not
//! UTF-8 - and is passed through raw. Long captions break into two lines at the space nearest the
//! middle (`@` is a line break in `Text_DrawRotatedLabel`).
//!
//! ## Interaction
//!
//! Rows only add to the queue, badges only remove. Left click un-queues one, Ctrl+left ten, right
//! click half of what is queued, Ctrl+right the whole type. The click arrives at the `GUI_ClickFunc`
//! entry hook (`click.rs`), which also reads Ctrl itself.
//!
//! ## Lifecycle
//!
//! `panel::on_bind` calls [`ensure`] after the vanilla bind, so every stock refresh re-reads the
//! queue. A badge is reused by identifier while it is a clean child of the panel; a slot that is no
//! longer needed is hidden (`+0x48 = 0`), never freed. The panel owns the grid, and a town
//! transition frees it, so the registry is rebuilt on every bind and never held across one.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use crate::{config, engine, hold, mem, panel, reserve, reset};

/// The most badges drawn at once. More queued types stay queued and are simply not shown; the
/// detach still takes them.
const SLOTS: usize = 10;
/// Badges per row; a second row sits above the first.
const COLUMNS: usize = 5;
/// Gap between the reset button and the first badge, and between two badges.
const GAP: f32 = 10.0;
const COLUMN_GAP: f32 = 6.0;
const ROW_GAP: f32 = 6.0;

/// The stock part icon's own size; its animation frame includes a transparent strip at the top for
/// the caption, so the badge's plate is 12 px larger than the art.
const ART: f32 = 98.0;
const ICON: f32 = 110.0;
/// The label/caption shift that keeps the art centred in the larger plate: the rich label's origin
/// is the hit box half, so a box 12 px larger moves it 6 px up and left. `ART_NUDGE_X` is the
/// user's requested nudge of the art to the left.
const SHIFT: f32 = (ICON - ART) / 2.0;
const ART_NUDGE_X: f32 = -5.0;

/// The shaded font the stock tiles use.
const LABEL_FONT: &[u8] = b"flash_large_shadow\0";
/// The font the icon cell's line metrics are laid out with; the cell ignores it otherwise.
const ICON_FONT: &[u8] = b"flash_large\0";
/// Font blend the native initialiser leaves at 2 in practice.
const FONT_BLEND: u32 = 2;

/// `HF_CARGO_Q0`..`HF_CARGO_Q9`; the digit is the last character before the terminator.
const IDENTIFIER: [u8; 12] = *b"HF_CARGO_Q0\0";
const DIGIT: usize = 10;

const PANEL_NAME: &[u8] = b"MAPMODE_CARGO_PANEL\0";
/// The label the build copies its stage and layer from.
const TEMPLATE_NAME: &[u8] = b"MAPMODE_RP\0";
const SHOWN: i32 = 2;

// The draw wrapper's own facts.
/// `Gui_Draw` - GUI vtable `+0x238`.
const GUI_DRAW: usize = 0x1_4016_6420;
/// `Font_SetupByName(char* name, float scale, int blend, uint colour)`.
const FONT_SETUP: usize = 0x1_401a_8710;
/// `Text_DrawRotatedLabel(font, x, y, alignment, text, outW, outH, shadow, angle)`.
const DRAW_LABEL: usize = 0x1_4016_eb40;
/// The `Gui_Draw` slot inside a GUI vtable.
const VTABLE_DRAW: usize = 0x238;
const VTABLE_BYTES: usize = 0x800;
/// `Body.screenPos`, written by `Body_UpdateRenderTransform` before the draw.
const SCREEN_X: usize = 0x95c;
const SCREEN_Y: usize = 0x960;
/// `Body.computedOpacity`: the alpha the tile pass uses for its text.
const COMPUTED_OPACITY: usize = 0x98c;
/// `Gui.textShift`: the rich label's origin offset.
const TEXT_SHIFT_X: usize = 0xdbc;
const TEXT_SHIFT_Y: usize = 0xdc0;

/// The caption strip is the icon frame's transparent top 28 px, from -49 to -21; the text block is
/// centred in it, with a 1 px upward nudge the user asked for.
const CAPTION_CENTRE: f32 = -35.0;
const LINE_HEIGHT: f32 = 13.0;
const CAPTION_NUDGE: f32 = -1.0;
/// The amount's line top and left edge, relative to the box centre.
const COUNT_TOP: f32 = 31.0;
const COUNT_LEFT: f32 = -38.0;

static PANICKED: AtomicBool = AtomicBool::new(false);
static DRAW_PANICKED: AtomicBool = AtomicBool::new(false);
static BLOCKED: AtomicBool = AtomicBool::new(false);
static OVERFLOW_WARNED: AtomicBool = AtomicBool::new(false);
static MISSING_ART_WARNED: AtomicBool = AtomicBool::new(false);
/// The badges this bind put on the panel.
static BADGES: Mutex<Vec<Slot>> = Mutex::new(Vec::new());
/// The last grid written to the log, so a bind only logs a change.
static LAST_GRID: Mutex<Option<String>> = Mutex::new(None);
/// The one-time copy of the GUI vtable whose draw slot is [`badge_draw`].
static BADGE_VTABLE: OnceLock<usize> = OnceLock::new();
/// The original `Gui_Draw` the copy replaced, so the wrapper can call it.
static ORIGINAL_DRAW: OnceLock<usize> = OnceLock::new();

/// One queued type's single element.
struct Slot {
    gui: usize,
    oid: String,
    /// The localized caption, `@` at the line break, NUL-terminated for the text call.
    caption: Vec<u8>,
    /// The queued amount, NUL-terminated.
    amount: Vec<u8>,
}

type DrawFn = unsafe extern "C" fn(usize, f32);
type FontSetupFn = unsafe extern "C" fn(*const u8, f32, u32, u32) -> usize;
type DrawLabelFn =
    unsafe extern "C" fn(usize, f32, f32, u32, *const u8, *mut f32, *mut f32, f32, f32) -> i32;

/// Builds or refreshes the badge grid after a panel bind.
///
/// Called from `panel::on_bind`, on the game thread, after `MapMode_BindCargoPanel` has run.
pub(crate) fn ensure() {
    if catch_unwind(AssertUnwindSafe(|| unsafe { run() })).is_err()
        && !PANICKED.swap(true, Ordering::Relaxed)
    {
        log::error!("hf_cargo: the queue badge grid panicked; the badges are left alone");
    }
}

unsafe fn run() {
    let panel = reset::element_named(PANEL_NAME);
    if panel == 0 || reset::element_state(panel) != Some(SHOWN) {
        clear_registry();
        return;
    }

    let queue = reserve::reserved();
    let fleet = engine::player_fleet();

    // Nothing is queued or the fleet is gone: hide whatever is drawn and stop.
    if queue.is_empty() || fleet == 0 {
        clear_registry();
        hide_unused(panel);
        log_grid(&[]);
        return;
    }

    if queue.len() > SLOTS && !OVERFLOW_WARNED.swap(true, Ordering::Relaxed) {
        log::warn!(
            "hf_cargo: {} part types are queued but only {SLOTS} badges fit; the rest stay queued \
             and will still be taken by the next detach",
            queue.len()
        );
    }

    let Some((button_x, button_y, button_width, _button_height)) = reset::control_geometry() else {
        return;
    };
    let template = reset::element_named(TEMPLATE_NAME);
    if template == 0 || reset::element_state(template) != Some(SHOWN) {
        return;
    }
    let Some(elements) = reset::all_elements() else {
        return;
    };

    let shown = queue.len().min(SLOTS);
    let mut registry = Vec::with_capacity(shown);
    let mut described = Vec::with_capacity(shown);

    for slot in 0..shown {
        let (oid, count) = &queue[slot];
        let icon = icon_for(fleet, oid);
        let caption = engine::localized_name(oid).unwrap_or_else(|| oid.clone().into_bytes());
        let markup = icon_markup(icon.as_deref());
        let name = slot_name(slot);
        let position = position(slot, button_x, button_y, button_width);

        let gui = match find_child(&elements, &name, panel) {
            Some(gui) => {
                reset::place_element(gui, position.0, position.1);
                // SAFETY: a registered child of this panel, on the game thread.
                unsafe { reset::layout_markup(gui, &markup) };
                reset::show_element(gui);
                gui
            }
            None => {
                if BLOCKED.load(Ordering::Relaxed) {
                    continue;
                }
                // SAFETY: the live panel and its own shown child, on the game thread.
                let built = unsafe {
                    reset::build_element(
                        panel, template, &name, &markup, ICON, ICON, true, position, ICON_FONT, 1.0,
                    )
                };
                match built {
                    Some(gui) => {
                        // SAFETY: the element this build just created.
                        unsafe { install_draw(gui) };
                        gui
                    }
                    None => {
                        BLOCKED.store(true, Ordering::Relaxed);
                        continue;
                    }
                }
            }
        };

        // The art stays at its own size inside a plate 12 px larger; the rich label's origin is the
        // hit box half, so shift the label back by the box growth. The plate is NOT the body mesh:
        // turning `meshRender` on replaced the rounded plate with a flat square, so it stays off.
        // SAFETY: a live badge element.
        unsafe {
            mem::write::<f32>(gui + TEXT_SHIFT_X, SHIFT + ART_NUDGE_X);
            mem::write::<f32>(gui + TEXT_SHIFT_Y, SHIFT);
        }

        registry.push(Slot {
            gui,
            oid: oid.clone(),
            caption: caption_markup(&caption),
            amount: amount_markup(*count),
        });
        described.push(match icon {
            Some(icon) => format!("{oid} x{count} [{icon}]"),
            None => format!("{oid} x{count} [no icon]"),
        });
    }

    *BADGES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = registry;
    log_grid(&described);
    hide_unused(panel);
}

/// Replaces the element's `Gui_Draw` slot with [`badge_draw`], which adds the caption and the
/// amount after the original draw.
///
/// # Safety
///
/// `gui` must be a live `Gui` created by `reset::build_element`.
unsafe fn install_draw(gui: usize) {
    let table = *BADGE_VTABLE.get_or_init(|| unsafe {
        let source = mem::read::<usize>(gui);
        if !mem::readable(source, VTABLE_BYTES) {
            // A vtable that cannot be copied means no text; the icon still draws.
            return 0;
        }
        let words = VTABLE_BYTES / 8;
        let mut copy = vec![0_usize; words];
        for (index, slot) in copy.iter_mut().enumerate() {
            *slot = mem::read::<usize>(source + index * 8);
        }
        let _ = ORIGINAL_DRAW.set(copy[VTABLE_DRAW / 8]);
        copy[VTABLE_DRAW / 8] = badge_draw as unsafe extern "C" fn(usize, f32) as usize;
        // The table outlives the process; leaking it keeps the pointer stable.
        Box::into_raw(copy.into_boxed_slice()) as *mut usize as usize
    });
    if table != 0 {
        unsafe { mem::write::<usize>(gui, table) };
    }
}

/// `Gui_Draw(gui, value)`: the original draw, then the badge's own caption and amount.
unsafe extern "C" fn badge_draw(gui: usize, value: f32) {
    let original = ORIGINAL_DRAW.get().copied().unwrap_or(GUI_DRAW);
    let original: DrawFn = unsafe { std::mem::transmute(original) };
    // SAFETY: the same element and argument the vtable call was given.
    unsafe { original(gui, value) };

    let drawn = catch_unwind(AssertUnwindSafe(|| unsafe { draw_texts(gui) }));
    if drawn.is_err() && !DRAW_PANICKED.swap(true, Ordering::Relaxed) {
        // Never panic out of the render pass; the icon has already been drawn.
        log::error!("hf_cargo: the queue badge text draw panicked");
    }
}

unsafe fn draw_texts(gui: usize) {
    if !mem::readable(gui + SCREEN_X, 12) {
        return;
    }

    let badges = BADGES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let Some(slot) = badges.iter().find(|slot| slot.gui == gui) else {
        return;
    };
    // SAFETY: the screen position and opacity were just proved readable.
    let (x, y, opacity) = unsafe {
        (
            mem::read::<f32>(gui + SCREEN_X),
            mem::read::<f32>(gui + SCREEN_Y),
            mem::read::<f32>(gui + COMPUTED_OPACITY),
        )
    };
    if !x.is_finite() || !y.is_finite() || !opacity.is_finite() {
        return;
    }

    let alpha = (opacity.clamp(0.0, 1.0) * 255.0) as u32;
    let colour = (alpha << 24) | 0x00ff_ffff;
    let setup: FontSetupFn = unsafe { std::mem::transmute(FONT_SETUP) };
    // SAFETY: a NUL-terminated static font name.
    let font = unsafe { setup(LABEL_FONT.as_ptr(), 1.0, FONT_BLEND, colour) };
    if font == 0 {
        return;
    }

    let draw: DrawLabelFn = unsafe { std::mem::transmute(DRAW_LABEL) };
    let lines = 1.0 + slot.caption.iter().filter(|byte| **byte == b'@').count() as f32;
    let top = CAPTION_CENTRE - lines * LINE_HEIGHT / 2.0 + CAPTION_NUDGE;
    // SAFETY: both strings are NUL-terminated buffers held by the registry.
    unsafe {
        draw(
            font,
            x,
            y + top,
            2,
            slot.caption.as_ptr(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            0.0,
            0.0,
        );
        draw(
            font,
            x + COUNT_LEFT,
            y + COUNT_TOP,
            0,
            slot.amount.as_ptr(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            0.0,
            0.0,
        );
    }
}

/// Hides every badge that the grid does not use this bind.
fn hide_unused(panel: usize) {
    let Some(elements) = reset::all_elements() else {
        return;
    };

    let registry = BADGES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    for gui in &elements {
        if registry.iter().any(|slot| slot.gui == *gui) {
            continue;
        }
        if !(0..SLOTS).any(|slot| reset::name_is_element(*gui, &slot_name(slot)))
            || !reset::is_child_of(*gui, panel)
        {
            continue;
        }
        reset::hide_element(*gui);
    }
}

/// The registered, cleanly attached badge with this identifier.
fn find_child(elements: &[usize], name: &[u8], panel: usize) -> Option<usize> {
    for &gui in elements {
        if !reset::name_is_element(gui, name) {
            continue;
        }
        if reset::is_child_of(gui, panel) {
            return Some(gui);
        }
        // A same-name element that is not a clean child must still not be duplicated.
        if reset::element_state(gui) != Some(1) {
            BLOCKED.store(true, Ordering::Relaxed);
        }
    }
    None
}

/// The `m_oid` of a badge this bind put on the panel, or `None` for any other element.
pub(crate) fn badge_oid(element: usize) -> Option<String> {
    if element == 0 {
        return None;
    }
    BADGES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .iter()
        .find(|slot| slot.gui == element)
        .map(|slot| slot.oid.clone())
}

/// Applies one click on a badge. Returns `false` when the element is not a badge.
///
/// The badges only ever remove: left one, Ctrl+left ten, right half of what is queued, Ctrl+right
/// the whole type. Every button on a badge is still swallowed so the map cannot act on it.
pub(crate) fn click(element: usize, button: usize, ctrl: bool) -> bool {
    let Some(oid) = badge_oid(element) else {
        return false;
    };

    let fleet = engine::player_fleet();
    let current = i64::from(reserve::queued(&oid));
    let delta = match (button, ctrl) {
        (1, false) => -1,
        (1, true) => -10,
        (2, false) => -(current + 1).div_euclid(2).max(1),
        (2, true) => -current,
        _ => 0,
    };
    if delta == 0 {
        return true;
    }

    reset::play_button_click();
    let held = hold::count_oid(fleet, &oid);
    let queued = reserve::adjust(fleet, &oid, delta, held);
    if config::verbose() {
        if queued == 0 {
            log::info!("hf_cargo: {oid} un-queued; nothing reserved for the next detach");
        } else {
            log::info!("hf_cargo: {oid} queued {queued}/{held} for the next detach (badge)");
        }
    }

    // Update the rows and the grid in place; a full stock refresh would free a row under the
    // cursor and strand its part-info card (see `panel::refresh_counts`).
    panel::refresh_counts();
    true
}

fn clear_registry() {
    BADGES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clear();
}

/// One badge's box centre: row 0 at the reset button, further rows above it.
fn position(slot: usize, button_x: f32, button_y: f32, button_width: f32) -> (f32, f32) {
    let column = slot % COLUMNS;
    let row = slot / COLUMNS;
    let x = button_x + button_width / 2.0 + GAP + ICON / 2.0 + column as f32 * (ICON + COLUMN_GAP);
    let y = button_y - row as f32 * (ICON + ROW_GAP);
    (x, y)
}

/// The icon's rich label: one animation cell, or nothing for a part with no icon.
fn icon_markup(icon: Option<&str>) -> Vec<u8> {
    let mut markup = Vec::with_capacity(48);
    if let Some(icon) = icon {
        markup.extend_from_slice(b"{animation=");
        markup.extend_from_slice(icon.as_bytes());
        markup.push(b'}');
    }
    markup.push(0);
    markup
}

/// The caption bytes, with `@` inserted at the space nearest the middle, NUL-terminated.
///
/// `Text_DrawRotatedLabel` treats `@` as a line break, so a long caption becomes two lines like the
/// stock tiles. The bytes are the engine's own glyph bytes, so the space is the plain `0x20` byte.
fn caption_markup(caption: &[u8]) -> Vec<u8> {
    let mut markup = Vec::with_capacity(caption.len() + 2);
    match middle_space(caption) {
        Some(index) => {
            markup.extend_from_slice(&caption[..index]);
            markup.push(b'@');
            markup.extend_from_slice(&caption[index + 1..]);
        }
        None => markup.extend_from_slice(caption),
    }
    markup.push(0);
    markup
}

/// The index of the space byte closest to the middle of `text`.
fn middle_space(text: &[u8]) -> Option<usize> {
    let middle = text.len() as isize;
    let mut best: Option<(isize, usize)> = None;
    for (index, byte) in text.iter().enumerate() {
        if *byte != b' ' {
            continue;
        }
        let distance = (index as isize * 2 - middle).abs();
        if best.is_none_or(|(closest, _)| distance < closest) {
            best = Some((distance, index));
        }
    }
    best.map(|(_, index)| index)
}

/// The queued amount as glyph bytes, NUL-terminated.
fn amount_markup(count: u32) -> Vec<u8> {
    let mut markup = count.to_string().into_bytes();
    markup.push(0);
    markup
}

/// The part's icon animation name, if the media manager can resolve it.
fn icon_for(fleet: usize, oid: &str) -> Option<String> {
    let icon = hold::icon_for(fleet, oid)?;
    if engine::animation_loaded(&icon) {
        Some(icon)
    } else {
        if !MISSING_ART_WARNED.swap(true, Ordering::Relaxed) {
            log::warn!(
                "hf_cargo: the queue badge for {oid} names the icon '{icon}', which the media \
                 manager does not resolve; the badge shows no icon"
            );
        }
        None
    }
}

fn slot_name(slot: usize) -> [u8; 12] {
    let mut name = IDENTIFIER;
    name[DIGIT] = b'0' + slot as u8;
    name
}

/// Logs the badge grid once per change, so a play check can say what the panel actually drew.
fn log_grid(described: &[String]) {
    let summary = if described.is_empty() {
        "none".to_string()
    } else {
        described.join(", ")
    };

    let mut last = LAST_GRID
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if last.as_deref() == Some(summary.as_str()) {
        return;
    }
    *last = Some(summary.clone());
    if config::verbose() {
        log::info!("hf_cargo: {SLOTS} queue badge slots; showing {summary}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_identifiers_are_short_and_unique() {
        for slot in 0..SLOTS {
            let name = slot_name(slot);
            assert_eq!(name.len() - 1, 11, "must stay in the inline SSO buffer");
            assert_eq!(*name.last().unwrap(), 0);
            assert_eq!(name[DIGIT], b'0' + slot as u8);
        }
        assert_ne!(slot_name(0), slot_name(1));
    }

    #[test]
    fn the_grid_wraps_and_rows_sit_above_the_button() {
        let first = position(0, 0.0, 0.0, 80.0);
        let fifth = position(4, 0.0, 0.0, 80.0);
        let second_row = position(5, 0.0, 0.0, 80.0);

        assert_eq!(first.1, 0.0);
        assert!(second_row.1 < first.1, "a second row is drawn above");
        assert_eq!(second_row.0, first.0, "same column");
        assert_eq!(fifth.0 - first.0, 4.0 * (ICON + COLUMN_GAP));
        assert_eq!(first.0, 40.0 + GAP + ICON / 2.0);
    }

    #[test]
    fn the_caption_breaks_at_the_space_nearest_the_middle() {
        // Captions are the engine's glyph bytes; ASCII is enough to pin the split.
        assert_eq!(caption_markup(b"BIG CABINS"), "BIG@CABINS\0".as_bytes());
        assert_eq!(caption_markup(b"SMALL"), "SMALL\0".as_bytes());
        assert_eq!(caption_markup(b"A B C"), "A B@C\0".as_bytes());
        let russian = b"\xC1\xCE\xCB\xDC\xD8\xC8\xC5 \xCA\xC0\xDE\xD2\xDB";
        let split = caption_markup(russian);
        assert_eq!(split.iter().filter(|byte| **byte == b'@').count(), 1);
        assert_eq!(split.len(), russian.len() + 1);
    }

    #[test]
    fn the_icon_label_is_one_cell_and_the_amount_is_digits() {
        assert_eq!(
            icon_markup(Some("MDL_ARMOR1X1_01")),
            b"{animation=MDL_ARMOR1X1_01}\0".to_vec()
        );
        assert_eq!(icon_markup(None), b"\0".to_vec());
        assert_eq!(amount_markup(12), b"12\0".to_vec());
    }

    #[test]
    fn a_badge_click_removes_and_a_row_click_adds() {
        // The arithmetic the click paths use, pinned without touching the queue.
        let current = 7_i64;
        assert_eq!(-(current + 1).div_euclid(2).max(1), -4, "half, rounded up");
        assert_eq!(-(1_i64 + 1).div_euclid(2).max(1), -1);
        assert_eq!(-0_i64.div_euclid(2).max(1), -1);
    }
}
