//! Savemap snapshots use the canonical binary block in autosaves.

use lifestream_formats::{Savemap, SAVEMAP_SIZE};

use serde::{de::Error as _, ser::Error as _, Deserialize, Deserializer, Serialize, Serializer};

/// Serializes a savemap through its canonical binary representation.
pub(super) fn serialize<S>(savemap: &Savemap, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    savemap
        .to_savemap_bytes()
        .map_err(S::Error::custom)?
        .as_slice()
        .serialize(serializer)
}

/// Deserializes a canonical binary block into a savemap.
pub(super) fn deserialize<'de, D>(deserializer: D) -> Result<Savemap, D::Error>
where
    D: Deserializer<'de>,
{
    let bytes = Vec::<u8>::deserialize(deserializer)?;
    let bytes: [u8; SAVEMAP_SIZE] = bytes.try_into().map_err(|bytes: Vec<u8>| {
        D::Error::custom(format!(
            "savemap has {} bytes instead of {}",
            bytes.len(),
            SAVEMAP_SIZE
        ))
    })?;
    Savemap::from_savemap_bytes(&bytes).map_err(D::Error::custom)
}
