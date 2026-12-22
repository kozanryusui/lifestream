//! Save extensions store Lifestream slot data that native saves cannot hold.
//!
//! The host keeps a JSON side file next to each native container and reads and
//! writes it together with the container. Each slot entry records the checksum
//! of the slot it belongs to. A slot whose checksum differs, for example after
//! the original game overwrote it, loads without extension data.
//!
//! New sections are optional fields of [`SaveExtension`] that default when
//! absent, so side files written before a section existed stay readable.
//! Crates outside this one keep their data in named sections, which
//! [`FF7Memory::save_section`] and [`FF7Memory::set_save_section`] read and
//! write as their own types.

use crate::catalog::ExtItemId;
use crate::character::RecordSlot;
use crate::inventory::extended::ExtendedStack;
use crate::party::leader::RestingParty;
use crate::{
    new_game_plus::CarriedCharacter, EquipmentCategory, FF7Memory, PcSaveSlotIndex,
    ScriptWriteGuard,
};

use anyhow::{ensure, Context, Result};
use lifestream_formats::kernel::kernel1::init::CharacterRecord;
use lifestream_formats::world::snapshot::WorldEntityPosition;
use lifestream_formats::{CharacterId, Equipped, PcSave};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// Current side-file schema version; newer files are rejected.
pub const SAVE_EXTENSION_VERSION: u16 = 1;

/// Holds the Lifestream data of a save slot.
///
/// [`FF7Memory`] owns the active value. Native loading replaces it with the
/// slot's side-file entry, and native writing stores it with the slot.
/// Autosave snapshots include it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveExtension {
    /// New Game+ values that wait for their characters to join.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) carried_characters: Vec<CarriedCharacter>,
    /// Data of other crates by section name, such as the randomizer state.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) sections: BTreeMap<String, Value>,
    /// Field bank bytes that bank writes leave unchanged, such as the game
    /// moment of a randomizer game. Saves keep it, so it applies from the first
    /// field script after a load.
    #[serde(default, skip_serializing_if = "ScriptWriteGuard::is_empty")]
    pub write_guard: ScriptWriteGuard,
    /// World map positions of vehicles whose placement slot holds another
    /// vehicle, at most one per model. The original game never owns two
    /// vehicles of one slot; the randomizer does.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) extra_world_entities: Vec<WorldEntityPosition>,
    /// Extension items that the key item menu lists after the owned key
    /// items, in display order. Their owner keeps the list current; the
    /// catalog holds their names and descriptions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub listed_key_items: Vec<ExtItemId>,
    /// Character record of Sephiroth as a playable character. Savemap record 7
    /// holds the flashback guest and later Vincent, so the playable record
    /// needs its own storage. [`FF7Memory::add_playable_sephiroth`] creates it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) sephiroth: Option<GuestRecord>,
    /// Party leader of a game where any character can lead; absent when Cloud
    /// always leads. [`FF7Memory::seat`] applies it to script identities.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) leader: Option<CharacterId>,
    /// Leader and party that return after a scene with a party of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) resting_party: Option<RestingParty>,
    /// Extended equipment of the inventory with its counts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) extended_items: Vec<ExtendedStack>,
    /// Extended equipment in character slots, written with saves.
    ///
    /// Native records hold the stand-ins of these items. Saves fill the list
    /// from the records and loads put the items back; between them memory
    /// keeps the list empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) equipped: Vec<ExtendedSlot>,
}

/// Holds an extended item that a character slot holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ExtendedSlot {
    /// Record that holds the item.
    pub(crate) record: RecordSlot,
    /// Slot of the record.
    pub(crate) category: EquipmentCategory,
    /// Extended item identity.
    pub(crate) id: ExtItemId,
}

/// Holds a character record that the savemap has no room for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct GuestRecord {
    /// Record in the layout of a savemap character record.
    #[serde(
        serialize_with = "crate::new_game_plus::serialize_record",
        deserialize_with = "crate::new_game_plus::deserialize_record"
    )]
    pub(crate) record: CharacterRecord,
}

impl SaveExtension {
    /// Reports whether the extension holds no data, so writing can omit it.
    fn is_empty(&self) -> bool {
        self.carried_characters.is_empty()
            && self.sections.is_empty()
            && self.write_guard.is_empty()
            && self.extra_world_entities.is_empty()
            && self.listed_key_items.is_empty()
            && self.sephiroth.is_none()
            && self.leader.is_none()
            && self.resting_party.is_none()
            && self.extended_items.is_empty()
            && self.equipped.is_empty()
    }
}

impl FF7Memory {
    /// Returns the extension that saves write: the current extension with the
    /// extended equipment of every character slot.
    pub(crate) fn persisted_extension(&self) -> SaveExtension {
        let mut extension = self.extension.clone();
        let records = (0..self.savemap.character_records.len())
            .map(RecordSlot::Savemap)
            .chain(
                self.has_playable_sephiroth()
                    .then_some(RecordSlot::Sephiroth),
            );
        for record in records {
            let Some(character) = self.record_at(record) else {
                continue;
            };
            let slots = [
                (EquipmentCategory::Weapon, extended_id(&character.weapon)),
                (EquipmentCategory::Armor, extended_id(&character.armor)),
                (
                    EquipmentCategory::Accessory,
                    character.accessory.as_ref().and_then(extended_id),
                ),
            ];
            for (category, id) in slots {
                if let Some(id) = id {
                    extension.equipped.push(ExtendedSlot {
                        record,
                        category,
                        id,
                    });
                }
            }
        }
        extension
    }

    /// Puts the extended equipment of a loaded extension back into the records.
    ///
    /// Each slot keeps its native item as the stand-in of the extended item.
    /// Entries for records that do not exist are dropped.
    pub(crate) fn restore_extended_equipment(&mut self) {
        for slot in std::mem::take(&mut self.extension.equipped) {
            let Some(record) = self.record_at_mut(slot.record) else {
                continue;
            };
            match slot.category {
                EquipmentCategory::Weapon => {
                    record.weapon = Equipped::Extended {
                        id: slot.id,
                        stand_in: record.weapon.native().cloned(),
                    }
                }
                EquipmentCategory::Armor => {
                    record.armor = Equipped::Extended {
                        id: slot.id,
                        stand_in: record.armor.native().cloned(),
                    }
                }
                EquipmentCategory::Accessory => {
                    record.accessory = Some(Equipped::Extended {
                        id: slot.id,
                        stand_in: record
                            .accessory
                            .as_ref()
                            .and_then(Equipped::native)
                            .cloned(),
                    })
                }
            }
        }
    }

    /// Returns the save extension section `name`, or `None` when the save has none.
    ///
    /// Fails when the stored section does not have the shape of `T`.
    pub fn save_section<T: DeserializeOwned>(&self, name: &str) -> Result<Option<T>> {
        self.extension
            .sections
            .get(name)
            .map(|value| serde_json::from_value(value.clone()))
            .transpose()
            .with_context(|| format!("save extension section {name}"))
    }

    /// Stores the save extension section `name`; the next save writes it.
    pub fn set_save_section<T: Serialize>(&mut self, name: &str, value: &T) -> Result<()> {
        let value = serde_json::to_value(value)
            .with_context(|| format!("save extension section {name}"))?;
        self.extension.sections.insert(name.to_string(), value);
        Ok(())
    }

    /// Returns whether the save extension has the section `name`.
    pub fn has_save_section(&self, name: &str) -> bool {
        self.extension.sections.contains_key(name)
    }

    /// Removes the save extension section `name`.
    pub fn remove_save_section(&mut self, name: &str) {
        self.extension.sections.remove(name);
    }
}

/// Holds the extension entries of a native container's slots.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveExtensionFile {
    /// Schema version, at most [`SAVE_EXTENSION_VERSION`].
    version: u16,
    /// Entries of slots with extension data, at most one per slot.
    #[serde(default)]
    slots: Vec<SlotExtension>,
}

impl Default for SaveExtensionFile {
    /// Creates a current-version file without entries.
    fn default() -> Self {
        Self {
            version: SAVE_EXTENSION_VERSION,
            slots: Vec::new(),
        }
    }
}

/// Binds extension data to the slot data it was written with.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct SlotExtension {
    /// Zero-based container slot in `0..15`.
    slot: usize,
    /// Payload checksum of the slot when the entry was written.
    checksum: u16,
    /// Extension data of the slot.
    extension: SaveExtension,
}

impl SaveExtensionFile {
    /// Decodes a side file and rejects versions newer than [`SAVE_EXTENSION_VERSION`].
    pub fn from_json(bytes: &[u8]) -> Result<Self> {
        let file: Self = serde_json::from_slice(bytes).context("decode save extension")?;
        ensure!(
            file.version <= SAVE_EXTENSION_VERSION,
            "save extension version {} is newer than {SAVE_EXTENSION_VERSION}",
            file.version
        );
        Ok(file)
    }

    /// Returns whether no slot has an entry.
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    /// Encodes the side file at the current version.
    pub fn to_json(&self) -> Result<Vec<u8>> {
        let file = Self {
            version: SAVE_EXTENSION_VERSION,
            slots: self.slots.clone(),
        };
        serde_json::to_vec_pretty(&file).context("encode save extension")
    }
}

impl FF7Memory {
    /// Installs the extension of a loaded slot.
    ///
    /// Call it after [`Self::load_pc_save_slot`] with the same container and
    /// slot. A missing entry or a checksum that does not match the slot leaves
    /// the extension empty.
    pub fn load_save_extension(
        &mut self,
        file: &SaveExtensionFile,
        save: &PcSave,
        index: &PcSaveSlotIndex,
    ) {
        let checksum = save.slots[index.0].payload_checksum();
        self.extension = file
            .slots
            .iter()
            .find(|entry| entry.slot == index.0 && entry.checksum == checksum)
            .map(|entry| entry.extension.clone())
            .unwrap_or_default();
        self.restore_extended_equipment();
    }

    /// Stores the current extension as the entry of a written slot.
    ///
    /// `save` is the container after [`Self::write_pc_save`] wrote the slot.
    /// An empty extension removes the slot's entry.
    pub fn store_save_extension(
        &self,
        file: &mut SaveExtensionFile,
        save: &PcSave,
        index: &PcSaveSlotIndex,
    ) {
        file.slots.retain(|entry| entry.slot != index.0);
        let extension = self.persisted_extension();
        if !extension.is_empty() {
            file.slots.push(SlotExtension {
                slot: index.0,
                checksum: save.slots[index.0].payload_checksum(),
                extension,
            });
        }
    }
}

/// Returns the extended item of a character slot, or [`None`] for a game data item.
fn extended_id<T>(item: &Equipped<T>) -> Option<ExtItemId> {
    match item {
        Equipped::Kernel(_) => None,
        Equipped::Extended { id, .. } => Some(*id),
    }
}
