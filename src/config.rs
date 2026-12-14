//! `Modloader/config/cargo.json`.
//!
//! Unknown keys are reported at load time instead of rejecting the file, and non-finite numbers fall
//! back to their defaults because a NaN size would silently empty the hold.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::cargo::Settings;

pub(crate) const PATH: &str = "Modloader/config/cargo.json";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Config {
    /// Master switch.
    pub enabled: bool,
    /// Capacity every fleet has before its cargo parts.
    pub capacity_base: i32,
    /// Cells taken by a part with no `part_cells` entry.
    pub default_part_cells: f32,
    /// Cells per `m_oid`, for the parts whose mesh footprint overstates their volume.
    pub part_cells: BTreeMap<String, f32>,
    /// Cargo blocks: a key that is present makes that `m_oid` carry cargo, and the value is the
    /// cells of capacity it adds. Size (`part_cells`) and carrying are separate questions.
    pub capacity_parts: BTreeMap<String, f32>,
    /// Lowest overload factor, so a fleet with no capacity still moves.
    pub overload_floor: f32,
    /// Apply the overload law at the end of `Escadra_RecalculateAggregateStats`.
    pub apply_overload: bool,
    /// Give a detached fleet its ship-count share of the parent's repair parts.
    pub split_repair_parts: bool,
    /// Feasibility probe: put one part of this `m_oid` into the selected fleet's hold once.
    /// Empty disables it. Use a real part id such as `MDL_ARMOR2X1_01`.
    pub insert_test_part: String,
    /// Diagnostic logging: panel refresh details, queue/badge/reset interactions, and button
    /// diagnostics.
    pub verbose_logging: bool,
    /// Keys the mod does not know.
    #[serde(flatten)]
    pub unknown: BTreeMap<String, serde_json::Value>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: true,
            capacity_base: 0,
            default_part_cells: 1.0,
            part_cells: BTreeMap::from([
                ("MDL_DECK_01".to_string(), 8.0),
                ("MDL_LCARGO_01".to_string(), 8.0),
            ]),
            capacity_parts: BTreeMap::from([
                ("MDL_DECK_01".to_string(), 8.0),
                ("MDL_LCARGO_01".to_string(), 8.0),
            ]),
            overload_floor: 0.05,
            apply_overload: true,
            split_repair_parts: true,
            insert_test_part: String::new(),
            verbose_logging: false,
            unknown: BTreeMap::new(),
        }
    }
}

impl Config {
    /// The config reduced to what the arithmetic needs.
    pub(crate) fn settings(&self) -> Settings {
        let defaults = Config::default();
        let finite = |value: f32, fallback: f32| {
            if value.is_finite() {
                value
            } else {
                fallback
            }
        };

        let mut cells = BTreeMap::new();
        for (oid, value) in &self.part_cells {
            if value.is_finite() && *value > 0.0 {
                cells.insert(oid.clone(), *value);
            }
        }

        let mut carrying = BTreeMap::new();
        for (oid, value) in &self.capacity_parts {
            if value.is_finite() && *value > 0.0 {
                carrying.insert(oid.clone(), *value);
            }
        }

        let mut default_cells = finite(self.default_part_cells, defaults.default_part_cells);
        if default_cells < 0.0 {
            default_cells = 0.0;
        }

        Settings {
            base: self.capacity_base,
            default_cells,
            cells,
            carrying,
            overload_floor: finite(self.overload_floor, defaults.overload_floor).clamp(0.0, 1.0),
        }
    }
}

static CURRENT: OnceLock<Config> = OnceLock::new();

/// The live config for the hooks. Defaults before `install` is called.
pub(crate) fn get() -> &'static Config {
    CURRENT.get_or_init(Config::default)
}

/// The arithmetic view of the live config.
pub(crate) fn settings() -> Settings {
    get().settings()
}

/// True when diagnostic logging is enabled.
pub(crate) fn verbose() -> bool {
    get().verbose_logging
}

/// Stores the config read by `init`, before any hook can run.
pub(crate) fn install(config: Config) {
    let _ = CURRENT.set(config);
}

pub(crate) fn load() -> Config {
    let config = match std::fs::read_to_string(PATH) {
        Ok(text) => {
            let text = text.trim_start_matches('\u{feff}');
            serde_json::from_str(text).unwrap_or_else(|error| {
                log::error!("hf_cargo: bad {PATH}: {error}; using defaults");
                Config::default()
            })
        }
        Err(_) => {
            let config = Config::default();
            if let Ok(text) = serde_json::to_string_pretty(&config) {
                let _ = std::fs::write(PATH, text);
            }
            config
        }
    };

    for (oid, value) in &config.part_cells {
        if !value.is_finite() || *value <= 0.0 {
            log::warn!(
                "hf_cargo: part_cells.{oid} = {value} is not a positive number; that part uses \
                 default_part_cells instead"
            );
        }
    }

    for (oid, value) in &config.capacity_parts {
        if !value.is_finite() || *value <= 0.0 {
            log::warn!(
                "hf_cargo: capacity_parts.{oid} = {value} is not a positive number; that block \
                 will not carry cargo"
            );
        }
    }

    if !config.default_part_cells.is_finite() || config.default_part_cells < 0.0 {
        log::warn!(
            "hf_cargo: default_part_cells {} is not a non-negative number; using 1",
            config.default_part_cells
        );
    }

    if !config.overload_floor.is_finite() || !(0.0..=1.0).contains(&config.overload_floor) {
        log::warn!(
            "hf_cargo: overload_floor {} is outside 0..=1; clamping at use",
            config.overload_floor
        );
    }

    if !config.insert_test_part.is_empty() {
        log::warn!(
            "hf_cargo: insert_test_part '{}' is set; one part will be added to the selected \
             fleet's hold. Clear it after the check.",
            config.insert_test_part
        );
    }

    config
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_are_the_agreed_ones() {
        let config = Config::default();
        assert!(config.enabled);
        assert_eq!(config.capacity_base, 0);
        assert_eq!(config.default_part_cells, 1.0);
        assert_eq!(config.part_cells.len(), 2);
        assert_eq!(config.part_cells["MDL_DECK_01"], 8.0);
        assert_eq!(config.part_cells["MDL_LCARGO_01"], 8.0);
        assert_eq!(config.capacity_parts.len(), 2);
        assert_eq!(config.capacity_parts["MDL_DECK_01"], 8.0);
        assert_eq!(config.capacity_parts["MDL_LCARGO_01"], 8.0);
        assert_eq!(config.overload_floor, 0.05);
        assert!(config.apply_overload);
        assert!(config.split_repair_parts);
        assert!(config.insert_test_part.is_empty());
        assert!(!config.verbose_logging);
        assert!(config.unknown.is_empty());
    }

    #[test]
    fn the_shipped_config_parses_and_matches_the_shipped_values() {
        let config: Config =
            serde_json::from_str(include_str!("../release/Modloader/config/cargo.json"))
                .expect("the shipped config parses");
        assert_eq!(config.part_cells.len(), 5);
        assert_eq!(config.part_cells["MDL_COMBRIDGE_01"], 100.0);
        assert_eq!(config.part_cells["MDL_FERMA2X2_01"], 0.2);
        assert_eq!(config.part_cells["MDL_FERMA2X1_01"], 0.1);
        assert_eq!(config.part_cells["MDL_HARD2X2_01"], 0.3);
        assert_eq!(config.part_cells["MDL_HARD2X1_01"], 0.15);
        assert_eq!(config.capacity_parts.len(), 2);
        assert_eq!(config.capacity_parts["MDL_DECK_01"], 8.0);
        assert_eq!(config.capacity_parts["MDL_LCARGO_01"], 8.0);
        assert!(!config.verbose_logging);
    }

    #[test]
    fn a_partial_file_keeps_the_other_defaults() {
        let config: Config = serde_json::from_str(
            r#"{ "default_part_cells": 2.0, "part_cells": { "MDL_LCARGO_01": 8 } }"#,
        )
        .expect("parses");
        assert_eq!(config.default_part_cells, 2.0);
        assert_eq!(config.part_cells["MDL_LCARGO_01"], 8.0);
        assert_eq!(config.overload_floor, 0.05);
        assert!(config.unknown.is_empty());
    }

    #[test]
    fn unknown_keys_are_kept_for_the_warning() {
        let config: Config = serde_json::from_str(r#"{ "cargo_capacity": 10 }"#).expect("parses");
        assert!(config.unknown.contains_key("cargo_capacity"));
    }

    #[test]
    fn a_nonsense_size_falls_back_in_the_settings() {
        let config = Config {
            default_part_cells: f32::NAN,
            part_cells: [("BAD".to_string(), f32::INFINITY)].into(),
            overload_floor: f32::NAN,
            ..Config::default()
        };
        let settings = config.settings();
        assert_eq!(settings.default_cells, 1.0);
        assert!(settings.cells.is_empty());
        assert_eq!(settings.overload_floor, 0.05);
    }

    #[test]
    fn a_nonsense_capacity_value_does_not_carry() {
        let config: Config =
            serde_json::from_str(r#"{ "capacity_parts": { "A": 0, "B": -3, "C": 12 } }"#)
                .expect("parses");
        let settings = config.settings();
        assert!(!settings.carries("A"));
        assert!(!settings.carries("B"));
        assert_eq!(settings.capacity_of("C"), 12.0);
    }
}
