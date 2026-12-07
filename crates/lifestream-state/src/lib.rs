//! Shared game memory layout used by VM implementations.
//!
//! [`FF7Memory`] owns persistent savemap data, script banks, runtime
//! configuration, temporary field variables, the Lifestream save extension,
//! and cross-module runtime state.
//! Domain modules implement typed operations without exposing storage layout to
//! VM or engine callers.

mod battle;
pub mod catalog;
mod character;
pub mod character_state;
mod configuration;
mod core;
mod inventory;
mod menu;
mod new_game_plus;
mod party;
mod persistence;
pub mod rules;
mod script;
mod world;

pub use world::selection::{
    HighwindModel, WorldMapArtwork, WorldMusicProfile, WorldResourceSelection,
};
pub use world::snapshot::{
    WorldEntityPosition, WorldMapKind, WorldMarkerPosition, WorldPlacementSlot, WorldSnapshot,
};
pub use world::vehicle::{VehiclePlacement, WorldVehicle};
pub use world::{WorldAccess, WorldStory};

/// Supplies snapshot-checked battle resource and inventory replacements.
pub use battle::{BattleCharacterUpdate, BattleInventoryUpdate};
pub use character::cloud_loadout::CloudLoadoutSnapshot;
pub use character::equipment_types::{
    CharacterDerivedVitals, EquipmentCategory, EquipmentId, EquipmentMateriaCapacity,
};
pub use character::item_effect::{CharacterItemEffect, SourceStat};
pub use character::limit::LimitSelectionResult;
pub use character::name_entry::CHOCOBO_NAME_BYTES;
pub use character::progress::CharacterProgressUpdate;
pub use character::record::StartingEquipment;
pub use character::recovery::{CharacterRecovery, ConditionChange, RecoveryCost};
pub use configuration::options::{
    AtbMode, BattleHelp, CameraMode, ControllerMode, CursorMode, MagicOrder,
};
pub use configuration::storage::{Config, MenuSettings, CONFIG_SIZE};
pub use core::FF7Memory;
pub use inventory::item::ItemSlotIndex;
pub use inventory::item_menu::KeyItemEntry;
pub use inventory::materia::{
    CharacterMateriaRow, CharacterMateriaSlot, EnemySkillSet, EquipmentMateriaRow,
    EquipmentMateriaSlot, MateriaInstance, MateriaSocketIndex, MateriaStockIndex,
};
pub use menu::display::{LimitGaugeCondition, LocationNameWriteResult};
pub use menu::policy::{PartyMenuCommand, PartyMenuStatus};
pub use new_game_plus::{CarriedCharacter, CarryOverSelection};
pub use party::selection::{
    PartySelectionPosition, PartySelectionResult, PartySelectionRoster, ReserveSlot,
};
pub use party::slots::{ActivePartySlot, PartyMutationResult};
pub use persistence::autosave;
pub use persistence::extension::{SaveExtension, SaveExtensionFile, SAVE_EXTENSION_VERSION};
pub use persistence::language_text::LanguageTextReset;
pub use persistence::native_view::{NativeResumeDestination, PcSavePreview};
pub use persistence::pc_save::PcSaveSlotIndex;
pub use persistence::snapshot::FF7MemorySnapshot;
pub use script::bank::BankId;
pub use script::countdown::CountdownTimer;
pub use script::guard::ScriptWriteGuard;
pub use script::minigame::{
    ChocoboJockey, ChocoboRaceClass, ChocoboRaceSetup, ChocoboRunnerStats, CondorResults,
    CondorShopUnlocks, SnowboardRecords, BIKE_HP_RATIO_COUNT,
};
pub use script::runtime::BattleResult;
pub use script::variables::FieldHelperDisplay;
