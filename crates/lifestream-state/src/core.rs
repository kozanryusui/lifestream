//! Central memory storage and construction live here.
//!
//! [`FF7Memory`] owns storage. Bank, party, inventory, menu, and snapshot
//! modules add domain operations through separate implementation blocks.

use crate::{
    character::ensure_active_party_available, menu::policy, party::field,
    persistence::extension::SaveExtension, script::runtime, Config, MenuSettings,
};
use lifestream_formats::{Kernel1, MateriaCategory, Savemap};

/// Shared memory backing used by script VMs and engine systems.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FF7Memory {
    /// Kernel materia categories used when acquisition unlocks menu commands.
    /// Definitions remain authoritative across save loads and are not save state.
    /// [`Self::from_kernel`] initializes them; [`Self::for_inspection`] leaves them absent.
    pub(crate) materia_categories: Vec<MateriaCategory>,
    /// Persistent savemap data.
    pub(crate) savemap: Savemap,
    /// Five persistent field script banks with 256 bytes per bank.
    pub(crate) field_banks: [[u8; 256]; 5],
    /// Runtime configuration data.
    pub(crate) config: Config,
    /// Temporary field variable bank with 256 bytes, reset on field transitions.
    pub(crate) field_temp: [u8; 256],
    /// Previously active field map id from `maplist`, owned by the field host.
    pub(crate) last_field_id: u16,
    /// Result of the most recent battle, owned by the battle host until field consumption.
    pub(crate) last_battle_result: runtime::BattleResult,
    /// Lifestream slot data stored in the side file next to native saves and
    /// in autosaves.
    pub extension: SaveExtension,
}

impl FF7Memory {
    /// Creates storage for inspecting saves without gameplay kernel definitions.
    /// Use [`Self::from_kernel`] before executing gameplay or acquiring materia.
    pub fn for_inspection() -> Self {
        let mut field_banks = [[0; 256]; 5];
        runtime::initialize_field_banks(&mut field_banks);
        policy::initialize_field_banks(&mut field_banks);
        field::initialize_field_banks(&mut field_banks);
        Self {
            materia_categories: Vec::new(),
            savemap: Savemap::default(),
            field_banks,
            config: Config::default(),
            field_temp: [0; 256],
            last_field_id: 0,
            last_battle_result: runtime::BattleResult::Victory,
            extension: SaveExtension::default(),
        }
    }
}

impl FF7Memory {
    /// Creates VM memory initialized from [`Kernel1`] initial-state fields.
    ///
    /// Character records, inventory, and gil come from kernel data. Clocks,
    /// field banks, and runtime configuration start at defaults.
    /// Initially owned materia unlocks the corresponding Magic categories.
    pub fn from_kernel(kernel: &Kernel1) -> Self {
        let mut memory = Self {
            materia_categories: kernel
                .materia
                .iter()
                .map(|materia| *materia.category())
                .collect(),
            savemap: Savemap::from_kernel(kernel),
            ..Self::for_inspection()
        };
        ensure_active_party_available(&mut memory);
        memory.reconcile_magic_category_unlocks();
        memory
    }

    /// Returns immutable access to typed savemap data.
    pub fn savemap(&self) -> &Savemap {
        &self.savemap
    }

    /// Returns immutable access to typed runtime configuration.
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// Borrows player-editable settings without exposing party masks or reserved data.
    pub fn settings_mut(&mut self) -> &mut MenuSettings {
        &mut self.config.settings
    }
}
