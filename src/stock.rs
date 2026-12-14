//! The selected fleet's stock refresh, and the feasibility probe that writes into a hold.
//!
//! ## The hook
//!
//! `PlayerFleet_UpdatePartStock` (`0x140270cd0`) is the game's own "the selected fleet changed"
//! event: `MapUi_SelectFleet`, merge, detach, aircraft merge, reinforcement and the map GUI start
//! all run it, and it ends by rebinding the cargo panel. Its entry is used as the recompute point
//! for the fleet's capacity:
//!
//! ```text
//! 0x140270cd0  48 89 5C 24 10   MOV [RSP+0x10],RBX
//! 0x140270cd5  48 89 6C 24 18   MOV [RSP+0x18],RBP
//! ```
//!
//! The detour steals those ten bytes, runs [`on_refresh`] and resumes at `0x140270cda`.
//!
//! ## The probe
//!
//! `insert_test_part` builds one part from the part library and hands it to
//! `Escadra_TransferShopItems`, which is the game's own route into `m_inventory` (the merge and the
//! battle extraction both use it). The check is that the part survives a save and reload and shows
//! up in the shipworks hold.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use patchy::{ReturnType, Trampoline};

use crate::{config, engine, hold};

/// `PlayerFleet_UpdatePartStock`, first instruction.
pub(crate) const SITE: usize = 0x1_4027_0cd0;
pub(crate) const STOLEN: [u8; 10] = [
    0x48, 0x89, 0x5c, 0x24, 0x10, // MOV [RSP+0x10],RBX
    0x48, 0x89, 0x6c, 0x24, 0x18, // MOV [RSP+0x18],RBP
];
pub(crate) const CONTINUATION: usize = 0x1_4027_0cda;

const _: () = assert!(SITE == 0x140270cd0);
const _: () = assert!(CONTINUATION == 0x140270cda);

const SUB_RSP_8: [u8; 4] = [0x48, 0x83, 0xec, 0x08];
const ADD_RSP_8: [u8; 4] = [0x48, 0x83, 0xc4, 0x08];

static REENTRANT: AtomicBool = AtomicBool::new(false);
static PANICKED: AtomicBool = AtomicBool::new(false);
static PROBED: AtomicBool = AtomicBool::new(false);
static LAST: Mutex<Option<String>> = Mutex::new(None);

/// Builds the function-entry detour.
pub(crate) fn trampoline() -> Trampoline {
    let mut trampoline = Trampoline::new();

    // A function entry is 8 mod 16, so pad by 8 for the callback.
    trampoline.bytes(&SUB_RSP_8);
    trampoline.preserved_call(on_refresh as *const (), &[], &[], ReturnType::None);
    trampoline.bytes(&ADD_RSP_8);

    trampoline.bytes(&STOLEN);
    trampoline.relative_jump(CONTINUATION);

    trampoline
}

unsafe extern "C" fn on_refresh() {
    if REENTRANT.swap(true, Ordering::Relaxed) {
        return;
    }

    if catch_unwind(AssertUnwindSafe(|| unsafe { run() })).is_err()
        && !PANICKED.swap(true, Ordering::Relaxed)
    {
        log::error!("hf_cargo: the refresh hook panicked; the panel is left to vanilla");
    }

    REENTRANT.store(false, Ordering::Relaxed);
}

/// Rebuilds the cargo panel for the selected fleet by re-running the game's own stock refresh.
///
/// This is what the salvage hook and any future "reset" button call. It is skipped while a refresh
/// is already running, so a refresh that itself triggers a refresh cannot recurse.
pub(crate) fn refresh_panel() {
    if REENTRANT.load(Ordering::Relaxed) {
        return;
    }

    if engine::player_fleet() == 0 {
        return;
    }

    let refresh: unsafe extern "C" fn() =
        unsafe { std::mem::transmute(engine::PLAYER_FLEET_UPDATE_PART_STOCK) };
    // SAFETY: the game's own refresh entry, on the game thread, with the map live.
    unsafe { refresh() };
}

/// # Safety
///
/// Called from the game's own stock refresh, on the game thread, with the map live.
unsafe fn run() {
    let fleet = engine::player_fleet();
    if fleet == 0 {
        return;
    }

    let settings = config::settings();
    let scan = hold::scan(fleet, &settings);
    let capacity = hold::capacity(&scan, &settings);

    // SAFETY: the fleet is the game's selected one and this is the game's refresh point.
    unsafe { engine::set_capacity(fleet, capacity) };
    // The overload hook reads this instead of walking the parts again on every recalculation.
    crate::overload::remember(fleet, capacity);

    let mut manifest = hold::manifest(fleet);

    // The probe runs once per session, and only when the part is not already in the hold, so a
    // reload does not pile up copies.
    let probe = config::get().insert_test_part.clone();
    if !probe.is_empty() && !PROBED.swap(true, Ordering::Relaxed) {
        if manifest.iter().any(|(oid, _)| *oid == probe) {
            log::info!("hf_cargo: the hold already contains {probe}; the probe adds nothing");
        } else {
            // SAFETY: `new_part` returns an unmounted copy and the transfer path is the game's own.
            match engine::new_part(&probe) {
                Some(part) => {
                    // The library prototype carries a placeholder count; an item is one part.
                    // SAFETY: `part` is the fresh copy.
                    unsafe { engine::set_count(part, 1) };
                    let placed = unsafe { engine::put_in_hold(fleet, part) };
                    log::info!(
                        "hf_cargo: probe inserted {probe} into the hold: {}",
                        if placed {
                            "done"
                        } else {
                            "no hold to put it in"
                        }
                    );
                }
                None => log::error!(
                    "hf_cargo: probe could not build {probe}; is that a part id in OL.seria?"
                ),
            }
            manifest = hold::manifest(fleet);
        }
    }

    let used = settings.used(&manifest);
    let factor = settings.overload_factor(used, capacity);
    let summary = format!(
        "capacity {capacity}, cargo {used}, overload {factor:.2}, speed {:.1}, parts {:.0}, rows {}, \
         ships {}, parts {}, cargo parts {}",
        engine::speed(fleet),
        engine::spare_parts(fleet),
        manifest.len(),
        scan.ships,
        scan.parts,
        scan.cargo_parts
    );

    let changed = {
        let mut last = LAST.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let changed = last.as_deref() != Some(summary.as_str());
        *last = Some(summary.clone());
        changed
    };

    if changed || config::get().verbose_logging {
        let manifest_text = manifest
            .iter()
            .map(|(oid, count)| format!("{oid} x{count}"))
            .collect::<Vec<_>>()
            .join(", ");
        log::info!(
            "hf_cargo: {summary}; hold: {}",
            if manifest_text.is_empty() {
                "empty"
            } else {
                manifest_text.as_str()
            }
        );

        // A capacity of zero is either a fleet with no cargo blocks or a broken part walk; the
        // per-ship counts say which.
        if capacity == 0 || config::get().verbose_logging {
            for (name, ship_parts, ship_cargo) in &scan.per_ship {
                log::info!(
                    "hf_cargo: ship {name}: {ship_parts} part(s), {ship_cargo} cargo part(s)"
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_site_is_the_stock_refresh() {
        assert_eq!(SITE, 0x140270cd0);
        assert_eq!(CONTINUATION, 0x140270cda);
        assert_eq!(STOLEN.len(), 10);
    }

    #[test]
    fn the_stolen_bytes_are_the_two_saves() {
        assert_eq!(&STOLEN[..5], &[0x48, 0x89, 0x5c, 0x24, 0x10]);
        assert_eq!(&STOLEN[5..], &[0x48, 0x89, 0x6c, 0x24, 0x18]);
    }
}
