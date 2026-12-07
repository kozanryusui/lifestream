//! Autosave snapshot composition lives here.
//!
//! Deserialization validates every bank's dimensions before a snapshot can be
//! applied. Applying an accepted snapshot replaces every represented region.

use crate::persistence::savemap_snapshot::SavemapSnapshots;
use crate::{
    persistence::{extension::SaveExtension, savemap_snapshot::SavemapSnapshot},
    script::runtime::BattleResult,
    Config, FF7Memory,
};

use serde::{de::Error as _, Deserialize, Deserializer, Serialize, Serializer};

/// Serialized state for [`FF7Memory`] autosaves.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FF7MemorySnapshot {
    /// Persistent savemap state.
    savemap: SavemapSnapshot,
    /// Five persistent field script banks with 256 bytes per bank.
    #[serde(
        serialize_with = "serialize_banks",
        deserialize_with = "deserialize_banks"
    )]
    field_banks: [[u8; 256]; 5],
    /// Runtime configuration state.
    #[serde(with = "crate::persistence::config_serde")]
    config: Config,
    /// Temporary field variable bank with 256 bytes.
    #[serde(
        serialize_with = "serialize_bank",
        deserialize_with = "deserialize_bank"
    )]
    field_temp: [u8; 256],
    /// Previously active field map id from `maplist`.
    last_field_id: u16,
    /// Result of the most recent battle encounter.
    last_battle_result: BattleResult,
    /// Lifestream slot data; snapshots without it restore an empty extension.
    #[serde(default)]
    extension: SaveExtension,
}

impl FF7Memory {
    /// Creates an autosave snapshot from current memory.
    pub fn snapshot(&self) -> FF7MemorySnapshot {
        FF7MemorySnapshot {
            savemap: self.savemap.snapshot(),
            field_banks: self.field_banks,
            config: self.config.clone(),
            field_temp: self.field_temp,
            last_field_id: self.last_field_id,
            last_battle_result: self.last_battle_result,
            extension: self.persisted_extension(),
        }
    }

    /// Restores every represented memory region without gameplay reconciliation.
    /// The host calls [`Self::prepare_for_gameplay`] before activating saved gameplay.
    pub fn apply_snapshot(&mut self, snapshot: FF7MemorySnapshot) {
        self.savemap.apply_snapshot(snapshot.savemap);
        self.field_banks = snapshot.field_banks;
        self.config = snapshot.config;
        self.field_temp = snapshot.field_temp;
        self.last_field_id = snapshot.last_field_id;
        self.last_battle_result = snapshot.last_battle_result;
        self.extension = snapshot.extension;
        self.restore_extended_equipment();
    }
}

/// Serializes persistent banks as the autosave's nested byte sequences.
fn serialize_banks<S: Serializer>(
    banks: &[[u8; 256]; 5],
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.collect_seq(banks.iter().map(|bank| bank.as_slice()))
}

/// Rejects persistent-bank payloads unless they contain five banks of 256 bytes.
fn deserialize_banks<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<[[u8; 256]; 5], D::Error> {
    let banks = Vec::<Vec<u8>>::deserialize(deserializer)?;
    let banks: [Vec<u8>; 5] = banks.try_into().map_err(|banks: Vec<Vec<u8>>| {
        D::Error::custom(format!(
            "snapshot has {} field banks instead of 5",
            banks.len()
        ))
    })?;
    let mut validated = [[0u8; 256]; 5];
    for (index, (target, source)) in validated.iter_mut().zip(banks).enumerate() {
        *target = source.try_into().map_err(|bytes: Vec<u8>| {
            D::Error::custom(format!(
                "snapshot field bank {index} has {} bytes instead of 256",
                bytes.len()
            ))
        })?;
    }
    Ok(validated)
}

/// Serializes the temporary bank as the autosave's byte sequence.
fn serialize_bank<S: Serializer>(bank: &[u8; 256], serializer: S) -> Result<S::Ok, S::Error> {
    bank.as_slice().serialize(serializer)
}

/// Rejects temporary-bank payloads unless they contain 256 bytes.
fn deserialize_bank<'de, D: Deserializer<'de>>(deserializer: D) -> Result<[u8; 256], D::Error> {
    let bytes = Vec::<u8>::deserialize(deserializer)?;
    bytes.try_into().map_err(|bytes: Vec<u8>| {
        D::Error::custom(format!(
            "snapshot temporary bank has {} bytes instead of 256",
            bytes.len()
        ))
    })
}
