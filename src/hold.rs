//! The fleet's hold, reduced to the two questions the panel asks: what is in it, and how big is the
//! fleet's capacity.

use crate::cargo::Settings;
use crate::engine;

/// What one walk of the selected fleet found, for the log.
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct Scan {
    pub ships: usize,
    pub parts: usize,
    pub cargo_parts: usize,
    /// Cargo part `m_oid`s, in ship order.
    pub cargo_oids: Vec<String>,
    /// One `(ship name, parts, cargo parts)` entry per ship.
    pub per_ship: Vec<(String, usize, usize)>,
}

/// The hold grouped into `(m_oid, count)` rows, sorted by `m_oid`.
///
/// The count is the sum of the held stacks' `m_count`, not the number of list children: the hold
/// stores stacks, so one child can be several parts (the part library's own prototype carries a
/// placeholder count).
pub(crate) fn manifest(fleet: usize) -> Vec<(String, u32)> {
    let inventory = engine::inventory(fleet);
    if inventory == 0 {
        return Vec::new();
    }

    let mut rows: Vec<(String, u32)> = Vec::new();
    for part in engine::children(inventory) {
        if let Some(oid) = engine::oid(part) {
            rows.push((oid, engine::part_count(part)));
        }
    }

    let mut grouped: Vec<(String, u32)> = Vec::new();
    for (oid, count) in rows {
        match grouped.iter_mut().find(|(name, _)| *name == oid) {
            Some((_, total)) => *total = total.saturating_add(count),
            None => grouped.push((oid, count)),
        }
    }
    grouped.sort_by(|a, b| a.0.cmp(&b.0));
    grouped
}

/// Walks the fleet once: ships, parts, and which parts provide capacity.
pub(crate) fn scan(fleet: usize, settings: &Settings) -> Scan {
    let mut scan = Scan::default();
    for ship in engine::ships(fleet) {
        scan.ships += 1;

        let name = engine::ship_name(ship).unwrap_or_else(|| "?".to_string());
        let mut ship_parts = 0_usize;
        let mut ship_cargo = 0_usize;

        for part in engine::parts(ship) {
            scan.parts += 1;
            ship_parts += 1;

            // Which blocks carry is the config's own table, so the `m_oid` decides, not a category
            // bit in the game data. One `m_oid` read per part is cheap at this event's rate.
            let Some(oid) = engine::oid(part) else {
                continue;
            };
            if !settings.carries(&oid) {
                continue;
            }

            ship_cargo += 1;
            scan.cargo_parts += 1;
            scan.cargo_oids.push(oid);
        }

        scan.per_ship.push((name, ship_parts, ship_cargo));
    }

    scan
}

/// The capacity a scan provides.
pub(crate) fn capacity(scan: &Scan, settings: &Settings) -> i32 {
    settings.capacity(scan.cargo_oids.iter().map(String::as_str))
}

/// The number of parts of one `m_oid` in a fleet's hold, summed over its stacks.
pub(crate) fn count_oid(fleet: usize, oid: &str) -> u32 {
    engine::children(engine::inventory(fleet))
        .into_iter()
        .filter(|part| engine::oid(*part).as_deref() == Some(oid))
        .map(engine::part_count)
        .sum()
}

/// One held part's icon animation name for `oid`, if the hold has such a type and its stats name
/// one. The queue badges use it; the blocks with no `m_icon_name` fall back to a number-only badge.
pub(crate) fn icon_for(fleet: usize, oid: &str) -> Option<String> {
    engine::children(engine::inventory(fleet))
        .into_iter()
        .find(|part| engine::oid(*part).as_deref() == Some(oid))
        .and_then(engine::icon_name)
}
