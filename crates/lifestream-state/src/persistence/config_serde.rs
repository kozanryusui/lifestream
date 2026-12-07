//! Autosave serialization for [`Config`] lives here.
//!
//! [`crate::FF7MemorySnapshot`] stores the fixed-size configuration block while
//! this adapter remains private to the game state crate.

use crate::{Config, CONFIG_SIZE};

use serde::{de::Error as _, ser::Error as _, Deserialize, Deserializer, Serialize, Serializer};

/// Serializes configuration through its canonical binary representation.
pub(super) fn serialize<S>(config: &Config, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    config
        .to_config_bytes()
        .map_err(S::Error::custom)?
        .as_slice()
        .serialize(serializer)
}

/// Deserializes a canonical binary block into configuration.
pub(super) fn deserialize<'de, D>(deserializer: D) -> Result<Config, D::Error>
where
    D: Deserializer<'de>,
{
    let bytes = Vec::<u8>::deserialize(deserializer)?;
    let bytes: [u8; CONFIG_SIZE] = bytes.try_into().map_err(|bytes: Vec<u8>| {
        D::Error::custom(format!(
            "configuration has {} bytes instead of {}",
            bytes.len(),
            CONFIG_SIZE
        ))
    })?;
    Config::from_config_bytes(&bytes).map_err(D::Error::custom)
}
