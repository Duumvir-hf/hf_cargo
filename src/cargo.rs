//! The cargo arithmetic, kept free of game pointers so it can be tested.
//!
//! Capacity is measured in cells, where one cell is one 3.5 m block length. A part's size is its
//! mesh footprint in those cells: the configured per-`m_oid` value when there is one, otherwise the
//! default. Which blocks **carry** cargo is its own table (`capacity_parts`): presence means the
//! block adds capacity, the value is how many cells it adds. Size and carrying are separate so a
//! cheap hull block can take little room and still be a cargo hold, and a gun can have a size
//! without carrying anything.

use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Settings {
    /// Capacity every fleet has before its cargo blocks (the design's base 0).
    pub base: i32,
    /// Cells of a part with no per-`m_oid` entry.
    pub default_cells: f32,
    /// Per-`m_oid` cell counts, for the hollow parts whose mesh footprint overstates them.
    pub cells: BTreeMap<String, f32>,
    /// Per-`m_oid` capacity: a key that is present makes the block carry cargo, and the value is the
    /// cells it adds.
    pub carrying: BTreeMap<String, f32>,
    /// Lowest overload factor, so a fleet with no capacity still moves.
    pub overload_floor: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            base: 0,
            default_cells: 1.0,
            cells: BTreeMap::new(),
            carrying: BTreeMap::new(),
            overload_floor: 0.05,
        }
    }
}

impl Settings {
    /// True when a part of this `m_oid` adds capacity.
    pub(crate) fn carries(&self, oid: &str) -> bool {
        self.capacity_of(oid) > 0.0
    }

    /// The cells a carrying block of this `m_oid` adds; `0` when it does not carry.
    pub(crate) fn capacity_of(&self, oid: &str) -> f32 {
        match self.carrying.get(oid).copied() {
            Some(cells) if cells.is_finite() && cells > 0.0 => cells,
            _ => 0.0,
        }
    }

    /// The cells one part of this `m_oid` takes.
    pub(crate) fn cells_of(&self, oid: &str) -> f32 {
        let cells = self.cells.get(oid).copied().unwrap_or(self.default_cells);
        if cells.is_finite() && cells > 0.0 {
            cells
        } else {
            self.default_cells.max(0.0)
        }
    }

    /// The capacity a set of carrying blocks provides.
    pub(crate) fn capacity<'a>(&self, cargo_parts: impl Iterator<Item = &'a str>) -> i32 {
        let cells: f32 = cargo_parts.map(|oid| self.capacity_of(oid)).sum();
        self.base.saturating_add(cells.round() as i32)
    }

    /// The cells a manifest occupies.
    pub(crate) fn used(&self, manifest: &[(String, u32)]) -> i32 {
        let cells: f32 = manifest
            .iter()
            .map(|(oid, count)| self.cells_of(oid) * *count as f32)
            .sum();
        cells.round() as i32
    }

    /// The overload factor applied to speed (multiplied) and fuel burn (divided).
    ///
    /// A fleet inside its capacity is not overloaded. A fleet with **no** capacity that carries
    /// anything runs at the floor: the design's `capacity / cargo` law, with the floor keeping the
    /// speed finite. A fleet carrying nothing is never overloaded, whatever its capacity.
    pub(crate) fn overload_factor(&self, used: i32, capacity: i32) -> f32 {
        if used <= 0 {
            return 1.0;
        }

        let floor = self.overload_floor.max(0.0);
        if capacity <= 0 {
            return floor;
        }

        if used <= capacity {
            return 1.0;
        }

        let factor = capacity as f32 / used as f32;
        factor.clamp(floor, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> Settings {
        let mut cells = BTreeMap::new();
        cells.insert("MDL_LCARGO_01".to_string(), 8.0);
        cells.insert("MDL_GUN_01".to_string(), 1.0);
        let mut carrying = BTreeMap::new();
        carrying.insert("MDL_LCARGO_01".to_string(), 8.0);
        Settings {
            base: 0,
            default_cells: 1.0,
            cells,
            carrying,
            overload_floor: 0.05,
        }
    }

    #[test]
    fn only_a_block_named_in_the_capacity_table_carries() {
        let settings = settings();
        assert!(settings.carries("MDL_LCARGO_01"));
        assert!(
            !settings.carries("MDL_GUN_01"),
            "a sized part does not carry by having a size"
        );
        assert!(
            !settings.carries("MDL_DECK_01"),
            "an unknown block carries nothing"
        );
        assert_eq!(settings.capacity_of("MDL_GUN_01"), 0.0);
    }

    #[test]
    fn the_capacity_table_value_is_what_the_block_adds() {
        let mut settings = settings();
        settings.carrying.insert("MDL_DECK_01".to_string(), 40.0);
        assert_eq!(settings.capacity_of("MDL_DECK_01"), 40.0);
        assert!(settings.carries("MDL_DECK_01"));
    }

    #[test]
    fn a_nonsense_capacity_value_does_not_carry() {
        let mut settings = settings();
        settings.carrying.insert("A".to_string(), 0.0);
        settings.carrying.insert("B".to_string(), -4.0);
        settings.carrying.insert("C".to_string(), f32::NAN);
        assert!(!settings.carries("A"));
        assert!(!settings.carries("B"));
        assert!(!settings.carries("C"));
    }

    #[test]
    fn a_configured_part_uses_its_own_size() {
        assert_eq!(settings().cells_of("MDL_LCARGO_01"), 8.0);
        assert_eq!(settings().cells_of("MDL_ARMOR2X1_01"), 1.0);
    }

    #[test]
    fn capacity_is_the_sum_of_the_carrying_blocks() {
        let mut settings = settings();
        settings.carrying.insert("MDL_DECK_01".to_string(), 20.0);
        let parts = ["MDL_LCARGO_01", "MDL_DECK_01", "MDL_ARMOR2X1_01"];
        assert_eq!(settings.capacity(parts.iter().copied()), 28);
    }

    #[test]
    fn the_manifest_size_counts_each_item() {
        let manifest = [
            ("MDL_LCARGO_01".to_string(), 2),
            ("MDL_ARMOR2X1_01".to_string(), 3),
        ];
        assert_eq!(settings().used(&manifest), 19);
    }

    #[test]
    fn a_fleet_inside_its_capacity_is_not_overloaded() {
        assert_eq!(settings().overload_factor(10, 20), 1.0);
        assert_eq!(settings().overload_factor(20, 20), 1.0);
    }

    #[test]
    fn a_fleet_with_no_capacity_runs_at_the_floor_when_it_carries_anything() {
        assert_eq!(settings().overload_factor(10, 0), 0.05);
        assert_eq!(settings().overload_factor(0, 0), 1.0);
        assert_eq!(settings().overload_factor(0, 20), 1.0);
    }

    #[test]
    fn overload_scales_with_the_ratio_and_stops_at_the_floor() {
        let settings = settings();
        assert!((settings.overload_factor(20, 10) - 0.5).abs() < 1e-6);
        assert!((settings.overload_factor(1000, 10) - 0.05).abs() < 1e-6);
    }
}
