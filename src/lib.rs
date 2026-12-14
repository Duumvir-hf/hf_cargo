//! HighFleet Steam 1.163 - **cargo**.
//!
//! Restores the scrapped strategic-map cargo bay as a per-fleet hold of real ship parts: the fleet's
//! capacity is computed from its configured cargo blocks, the hold's manifest is listed on the
//! game's own cargo panel, the fleet slows down when it carries more than it can, and a detachment
//! takes the part types the player queued plus its share of the repair parts.
//!
//! The hooks, in install order:
//! - `PlayerFleet_UpdatePartStock` entry (`0x140270cd0`): capacity + probe. See `stock.rs`.
//! - its `MapMode_BindCargoPanel` call (`0x140271195`): manifest rows. See `panel.rs`.
//! - `CALL addSalvageToPlayerInv` (`0x14027da16`): refresh after salvage. See `salvage.rs`.
//! - `Map_SetSelectedObject` entry (`0x1402521c0`): clear the panel for a non-fleet selection. See
//!   `selection.rs`.
//! - `Escadra_RecalculateAggregateStats` entry + its `RET` (`0x14011b450` / `0x14011b9f4`): the
//!   overload law. See `overload.rs`.
//! - `CALL Shop_BuyPart` in `ObjectList_BuyPart` (`0x14016301f`): a manifest row click queues part
//!   of that type. `GUI_ClickFunc`'s entry (`0x14012f120`): remembers the mouse button and handles
//!   the reset button and the queue badges. `Map_HandleMouseInput`'s entry (`0x140186ad0`) queues
//!   manifest rows before the click's panel rebuild clears the row's linked part. The
//!   `Gui_BuildBottomMenu` call in `mainMap` (`0x14014074a`) is skipped for cargo plane rows so
//!   they cannot open the launch/loadout menu. See `click.rs`.
//! - `Escadra_DetachShips` entry + its `RET` (`0x1402017a0` / `0x140202005`): the detach split. See
//!   `detach.rs`.
//!
//! The cargo panel also gets a `RESET` button that clears the detach queue and rebuilds the panel;
//! it is a fresh native `Gui` child whose art is an `{animation=}` cell in its rich label, switched
//! by the engine's own hover/press resolve event (`reset.rs`), and one badge per queued part type
//! right of it, showing the type's icon and count (`badges.rs`).
//!
//! Config: `Modloader/config/cargo.json`. Findings and open questions: `docs/DESIGN.md`.

highfleet_mod_api::export_logger!();

mod badges;
mod cargo;
mod click;
mod config;
mod detach;
mod engine;
mod hold;
mod mem;
mod overload;
mod panel;
mod reserve;
mod reset;
mod salvage;
mod selection;
mod stock;

use std::sync::atomic::{AtomicBool, Ordering};

use patchy::PatchSession;

const IMAGE_BASE: usize = engine::IMAGE_BASE;

static SUPPORTED_VERSION: AtomicBool = AtomicBool::new(false);
/// True only when the loader named a *different* known version; an unknown/empty string is treated
/// as the current build (the Modloader cannot always identify a repacked executable).
static KNOWN_OTHER_VERSION: AtomicBool = AtomicBool::new(false);
static INSTALLED: AtomicBool = AtomicBool::new(false);

/// Waits for `bytes` to appear at `address` (the Steam build unpacks itself during loader start).
fn wait_for(address: usize, bytes: &[u8]) -> Result<(), String> {
    let mut problem = String::from("not readable");

    for attempt in 0..=20 {
        if mem::readable(address, bytes.len()) {
            // SAFETY: just proved readable for exactly this length.
            let current = unsafe { std::slice::from_raw_parts(address as *const u8, bytes.len()) };
            if current == bytes {
                if attempt > 0 {
                    log::info!("hf_cargo: {address:#x} matched after {attempt} retr(ies)");
                }
                return Ok(());
            }
            problem = format!("bytes {current:02x?} differ from the Steam 1.163 build");
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }

    Err(format!("{address:#x}: {problem}; not patched"))
}

unsafe fn install() -> Result<(), String> {
    wait_for(stock::SITE, &stock::STOLEN)?;
    wait_for(panel::SITE, &panel::STOLEN)?;
    wait_for(salvage::SITE, &salvage::STOLEN)?;
    wait_for(selection::SITE, &selection::STOLEN)?;
    wait_for(overload::SITE, &overload::STOLEN)?;
    wait_for(overload::RET_SITE, &overload::RET_STOLEN)?;
    wait_for(click::SITE, &click::STOLEN)?;
    wait_for(click::CLICK_SITE, &click::CLICK_STOLEN)?;
    wait_for(click::MOUSE_SITE, &click::MOUSE_STOLEN)?;
    wait_for(click::BOTTOM_MENU_SITE, &click::BOTTOM_MENU_STOLEN)?;
    wait_for(reset::RESOLVE_SITE, &reset::RESOLVE_STOLEN)?;
    wait_for(detach::SITE, &detach::STOLEN)?;
    wait_for(detach::RET_SITE, &detach::RET_STOLEN)?;

    let mut session = PatchSession::new();

    // SAFETY: the stolen bytes were verified above.
    match unsafe {
        session.detour_trampoline(stock::SITE, stock::STOLEN.len(), stock::trampoline())
    } {
        Ok(_) => log::info!(
            "hf_cargo: stock refresh {:#x} hooked (resumes at {:#x})",
            stock::SITE,
            stock::CONTINUATION
        ),
        Err(error) => return Err(format!("stock refresh hook not prepared: {error}")),
    }

    // SAFETY: same, for the call site.
    match unsafe {
        session.detour_trampoline(panel::SITE, panel::STOLEN.len(), panel::trampoline())
    } {
        Ok(_) => log::info!(
            "hf_cargo: panel bind {:#x} hooked (resumes at {:#x})",
            panel::SITE,
            panel::CONTINUATION
        ),
        Err(error) => return Err(format!("panel hook not prepared: {error}")),
    }

    // SAFETY: same, for the salvage call site.
    match unsafe {
        session.detour_trampoline(salvage::SITE, salvage::STOLEN.len(), salvage::trampoline())
    } {
        Ok(_) => log::info!(
            "hf_cargo: salvage call {:#x} hooked (resumes at {:#x})",
            salvage::SITE,
            salvage::CONTINUATION
        ),
        Err(error) => return Err(format!("salvage hook not prepared: {error}")),
    }

    // SAFETY: same, for the map selection setter.
    match unsafe {
        session.detour_trampoline(
            selection::SITE,
            selection::STOLEN.len(),
            selection::trampoline(),
        )
    } {
        Ok(_) => log::info!(
            "hf_cargo: map selection {:#x} hooked (resumes at {:#x})",
            selection::SITE,
            selection::CONTINUATION
        ),
        Err(error) => return Err(format!("map selection hook not prepared: {error}")),
    }

    // SAFETY: same, for the aggregate-stat recalculation entry and its single RET.
    match unsafe {
        session.detour_trampoline(
            overload::SITE,
            overload::STOLEN.len(),
            overload::entry_trampoline(),
        )
    } {
        Ok(_) => log::info!(
            "hf_cargo: aggregate stats {:#x} hooked (resumes at {:#x})",
            overload::SITE,
            overload::CONTINUATION
        ),
        Err(error) => return Err(format!("overload entry hook not prepared: {error}")),
    }

    // SAFETY: same, for the RET.
    match unsafe {
        session.detour_trampoline(
            overload::RET_SITE,
            overload::RET_STOLEN.len(),
            overload::ret_trampoline(),
        )
    } {
        Ok(_) => log::info!(
            "hf_cargo: overload law applied at {:#x}",
            overload::RET_SITE
        ),
        Err(error) => return Err(format!("overload RET hook not prepared: {error}")),
    }

    // SAFETY: same, for the list row click.
    match unsafe {
        session.detour_trampoline(click::SITE, click::STOLEN.len(), click::trampoline())
    } {
        Ok(_) => log::info!(
            "hf_cargo: row clicks {:#x} hooked (resumes at {:#x})",
            click::SITE,
            click::CONTINUATION
        ),
        Err(error) => return Err(format!("row click hook not prepared: {error}")),
    }

    // SAFETY: same, for the click dispatcher entry that carries the mouse button.
    match unsafe {
        session.detour_trampoline(
            click::CLICK_SITE,
            click::CLICK_STOLEN.len(),
            click::click_trampoline(),
        )
    } {
        Ok(_) => log::info!(
            "hf_cargo: click button {:#x} hooked (resumes at {:#x})",
            click::CLICK_SITE,
            click::CLICK_CONTINUATION
        ),
        Err(error) => return Err(format!("click button hook not prepared: {error}")),
    }

    // SAFETY: same, for the map mouse dispatcher that sees the row before the panel rebuild.
    match unsafe {
        session.detour_trampoline(
            click::MOUSE_SITE,
            click::MOUSE_STOLEN.len(),
            click::mouse_trampoline(),
        )
    } {
        Ok(_) => log::info!(
            "hf_cargo: map mouse {:#x} hooked (resumes at {:#x})",
            click::MOUSE_SITE,
            click::MOUSE_CONTINUATION
        ),
        Err(error) => return Err(format!("map mouse hook not prepared: {error}")),
    }

    // SAFETY: same, for the aircraft launch menu call inside `mainMap`.
    match unsafe {
        session.detour_trampoline(
            click::BOTTOM_MENU_SITE,
            click::BOTTOM_MENU_STOLEN.len(),
            click::bottom_menu_trampoline(),
        )
    } {
        Ok(_) => log::info!(
            "hf_cargo: launch menu {:#x} hooked (resumes at {:#x})",
            click::BOTTOM_MENU_SITE,
            click::BOTTOM_MENU_CONTINUATION
        ),
        Err(error) => return Err(format!("launch menu hook not prepared: {error}")),
    }

    // SAFETY: same, for the GUI media-name resolve the engine uses for hover/press/restore.
    match unsafe {
        session.detour_trampoline(
            reset::RESOLVE_SITE,
            reset::RESOLVE_STOLEN.len(),
            reset::resolve_trampoline(),
        )
    } {
        Ok(_) => log::info!(
            "hf_cargo: GUI media resolve {:#x} hooked (resumes at {:#x})",
            reset::RESOLVE_SITE,
            reset::RESOLVE_CONTINUATION
        ),
        Err(error) => return Err(format!("GUI media resolve hook not prepared: {error}")),
    }

    // SAFETY: same, for the detach entry and its single RET.
    match unsafe {
        session.detour_trampoline(
            detach::SITE,
            detach::STOLEN.len(),
            detach::entry_trampoline(),
        )
    } {
        Ok(_) => log::info!(
            "hf_cargo: detach {:#x} hooked (resumes at {:#x})",
            detach::SITE,
            detach::CONTINUATION
        ),
        Err(error) => return Err(format!("detach entry hook not prepared: {error}")),
    }

    // SAFETY: same, for the RET.
    match unsafe {
        session.detour_trampoline(
            detach::RET_SITE,
            detach::RET_STOLEN.len(),
            detach::ret_trampoline(),
        )
    } {
        Ok(_) => log::info!("hf_cargo: detach split applied at {:#x}", detach::RET_SITE),
        Err(error) => return Err(format!("detach RET hook not prepared: {error}")),
    }

    // SAFETY: all eleven sites were verified above; the session installs as one batch.
    match unsafe { session.install_permanently() } {
        Ok(()) => Ok(()),
        Err(error) => Err(format!("not installed: {error}")),
    }
}

#[no_mangle]
unsafe extern "C" fn version(version: *const std::ffi::c_char) -> bool {
    // SAFETY: the loader passes a live NUL-terminated version string (or null).
    let name = if version.is_null() {
        String::new()
    } else {
        unsafe { std::ffi::CStr::from_ptr(version) }
            .to_string_lossy()
            .into_owned()
    };

    let supported = name == "Steam 1.163";
    let unknown = name.is_empty() || name.eq_ignore_ascii_case("unknown");
    SUPPORTED_VERSION.store(supported, Ordering::Relaxed);
    KNOWN_OTHER_VERSION.store(!supported && !unknown, Ordering::Relaxed);

    // Accept unless the loader named a different *known* version; the hook sites are byte-checked
    // anyway, and a repacked executable the loader cannot identify is still 1.163.
    !KNOWN_OTHER_VERSION.load(Ordering::Relaxed)
}

#[no_mangle]
unsafe extern "C" fn init() -> bool {
    // SAFETY: a null module name asks for the main module.
    let image_base =
        unsafe { windows_sys::Win32::System::LibraryLoader::GetModuleHandleA(std::ptr::null()) }
            as usize;
    let supported = SUPPORTED_VERSION.load(Ordering::Relaxed);

    log::info!(
        "hf_cargo v{}: image base {image_base:#x}, version {}",
        env!("CARGO_PKG_VERSION"),
        if supported {
            "Steam 1.163"
        } else if KNOWN_OTHER_VERSION.load(Ordering::Relaxed) {
            "a different known version"
        } else {
            "unreported (assuming Steam 1.163)"
        }
    );

    if KNOWN_OTHER_VERSION.load(Ordering::Relaxed) {
        log::error!("hf_cargo: the loader reported a different known game version; not started");
        return false;
    }
    if !supported {
        log::warn!(
            "hf_cargo: the Modloader could not identify the executable; continuing with the \
             compiled Steam 1.163 addresses (the hook sites are byte-checked)"
        );
    }
    if image_base != IMAGE_BASE {
        log::error!(
            "hf_cargo: unexpected image base {image_base:#x} (want {IMAGE_BASE:#x}); not started"
        );
        return false;
    }

    let config = config::load();
    for key in config.unknown.keys() {
        log::warn!(
            "hf_cargo: ignoring unknown config key '{key}' - valid keys: enabled, capacity_base, \
             default_part_cells, part_cells, capacity_parts, overload_floor, apply_overload, \
             split_repair_parts, insert_test_part, verbose_logging"
        );
    }

    if !config.enabled {
        log::info!("hf_cargo: disabled in {PATH}", PATH = config::PATH);
        return true;
    }
    if INSTALLED.load(Ordering::Relaxed) {
        return true;
    }

    log::info!(
        "hf_cargo: capacity base {}, default part {:.2} cell(s), {} part override(s), \
         {} cargo block(s), overload floor {:.2}, split repair parts {}, verbose={}",
        config.capacity_base,
        config.default_part_cells,
        config.part_cells.len(),
        config.capacity_parts.len(),
        config.overload_floor,
        config.split_repair_parts,
        config.verbose_logging
    );
    config::install(config);

    match unsafe { install() } {
        Ok(()) => {
            INSTALLED.store(true, Ordering::Relaxed);
            log::info!(
                "hf_cargo: installed; click a manifest row to reserve that part type for the next \
                 detach"
            );
            true
        }
        Err(error) => {
            log::error!("hf_cargo: not installed: {error}");
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_image_base_is_the_1163_one() {
        assert_eq!(IMAGE_BASE, 0x140000000);
    }
}
