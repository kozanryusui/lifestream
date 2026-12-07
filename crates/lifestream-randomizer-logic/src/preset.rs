//! Reads and writes option presets.
//!
//! A preset is a TOML file with an `[options]` table of option keys and
//! values, for example `goal = "sephiroth"` or `exp_percent = 200`. Toggles
//! are 0 or 1. Options that a preset lacks keep their current value.

use crate::rule::OptionValue;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Longest preset name in characters.
pub const MAX_PRESET_NAME: usize = 24;

/// Holds the option values of a preset.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OptionPreset {
    /// Option values by key.
    #[serde(default)]
    pub options: BTreeMap<String, OptionValue>,
}

impl OptionPreset {
    /// Parses the TOML text of a preset file.
    pub fn parse(text: &str) -> Result<Self> {
        toml_edit::de::from_str(text).context("preset file")
    }

    /// Returns the TOML text of the preset file.
    pub fn to_toml(&self) -> Result<String> {
        toml_edit::ser::to_string_pretty(self).context("preset file")
    }
}

/// Returns whether a preset name can serve as a file name.
///
/// Names hold 1 to [`MAX_PRESET_NAME`] letters, digits, spaces, `-` and
/// `_`, and do not start with a space, so no name leaves the preset folder.
pub fn valid_preset_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= MAX_PRESET_NAME
        && !name.starts_with(' ')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_'))
}
