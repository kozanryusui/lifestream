//! Projects ability text and targeting and retains kernel battle action definitions.
//!
//! Catalog loading owns these definitions. Menus resolve materia-granted names
//! and field recovery; battle preparation resolves the kernel attack table.

use super::ItemCatalog;

use crate::MagicOrder;
use lifestream_formats::battle::action::{ActionDefinition, TargetDefinition};
use lifestream_formats::common::text::Character;
use lifestream_formats::kernel::kernel1::types::TargetFlags;
use lifestream_formats::{MagicId, MateriaAbility};

impl ItemCatalog {
    /// Projects learned spells into configured three-column menu cells.
    ///
    /// The kernel positions and the positions of the Wind spells define four
    /// groups of 24 cells. Empty rows
    /// disappear; holes beside learned spells retain their columns. The returned
    /// list has a multiple of three cells and contains no trailing empty rows.
    pub fn magic_menu_cells(
        &self,
        order: &MagicOrder,
        learned: &[MagicId],
    ) -> Vec<Option<MagicId>> {
        let permutations = [
            [0, 1, 2, 3],
            [0, 2, 1, 3],
            [2, 0, 1, 3],
            [1, 0, 2, 3],
            [1, 2, 0, 3],
            [2, 1, 0, 3],
        ];
        let Some(permutation) = permutations.get(order.index()) else {
            return Vec::new();
        };
        let mut cells = [None; 4 * 24];
        for (index, position) in self.magic_menu_positions.iter().enumerate() {
            let Some(position) = position else {
                continue;
            };
            let Some(group) = permutation.get(usize::from(position.group)) else {
                continue;
            };
            let Some(cell) = cells.get_mut(group * 24 + usize::from(position.cell)) else {
                continue;
            };
            *cell = learned
                .iter()
                .find(|ability| usize::from(ability.raw()) == index)
                .cloned();
        }
        cells
            .chunks_exact(3)
            .filter(|row| row.iter().any(Option::is_some))
            .flatten()
            .cloned()
            .collect()
    }
}

/// Stores target-selection properties used by menu and battle projections.
#[derive(Debug, Clone, Copy, Default)]
pub struct AbilityTarget {
    /// Whether the player can choose a target.
    pub selection_enabled: bool,
    /// Whether enemy targets are selected initially.
    pub select_enemies: bool,
    /// Whether a target row is selected initially.
    pub select_row: bool,
    /// Whether input can toggle between individual and multiple targets.
    pub can_toggle_single_multi: bool,
    /// Whether target selection stays on its initial side.
    pub forced_side: bool,
    /// Whether the action is restricted to short range.
    pub short_range: bool,
    /// Whether the action selects every target.
    pub select_all: bool,
    /// Whether the action chooses a random target.
    pub random: bool,
}

impl From<&TargetFlags> for AbilityTarget {
    /// Projects parser target flags into the runtime catalog.
    fn from(flags: &TargetFlags) -> Self {
        Self {
            selection_enabled: flags.selection_enabled,
            select_enemies: flags.select_enemies,
            select_row: flags.select_row,
            can_toggle_single_multi: flags.can_toggle_single_multi,
            forced_side: flags.forced_side,
            short_range: flags.short_range,
            select_all: flags.select_all,
            random: flags.random,
        }
    }
}

/// Stores display and targeting data for an ability.
#[derive(Debug)]
pub struct AbilityDefinition {
    /// Encoded ability name.
    pub name: Vec<Character>,
    /// Encoded ability description.
    pub description: Vec<Character>,
    /// Base MP cost in magic points.
    pub mp_cost: u16,
    /// Explicit recovery behavior available outside battle.
    pub menu_effect: Option<MenuRecovery>,
    /// Target-selection properties.
    pub target: AbilityTarget,
}

/// Stores the battle targeting and cameras a command imposes on its loaded attack.
#[derive(Debug, Clone, Default)]
pub struct CommandMechanics {
    /// Command targeting replacing the attack's targeting; absent keeps the attack's.
    pub targets: Option<TargetDefinition>,
    /// Camera ids for one and several recipients; absent entries keep the attack's camera.
    pub cameras: [Option<u16>; 2],
}

/// Defines recovery formulas permitted by menu actions.
#[derive(Debug, Clone, Copy)]
pub enum MenuRecovery {
    /// Restores living recipients using caster Magic and level plus HP points.
    Cure(
        /// Base recovery in HP points before caster scaling.
        u16,
    ),
    /// Revives using each recipient's maximum HP divided by four or eight.
    Life,
    /// Revives by 10000 HP points, or 5000 for party targeting.
    Life2,
    /// Restores 10000 HP points to a living recipient.
    FullCure,
}

/// Stores Magic, Summon, and Command ability definitions.
#[derive(Debug)]
pub(super) struct AbilityCatalog {
    /// Battle mechanics in kernel attack-identity order, including Enemy Skills and Limits.
    pub(super) attacks: Vec<ActionDefinition>,
    /// Magic definitions in magic identity order.
    pub(super) magic: Vec<AbilityDefinition>,
    /// Summon definitions in summon identity order.
    summons: Vec<AbilityDefinition>,
    /// Command definitions in serialized command-table order.
    commands: Vec<AbilityDefinition>,
    /// Command battle mechanics in serialized command-table order.
    mechanics: Vec<CommandMechanics>,
}

impl AbilityCatalog {
    /// Creates the ability catalog from projected definition tables.
    pub(super) fn new(
        magic: Vec<AbilityDefinition>,
        summons: Vec<AbilityDefinition>,
        commands: Vec<AbilityDefinition>,
        mechanics: Vec<CommandMechanics>,
        attacks: Vec<ActionDefinition>,
    ) -> Self {
        Self {
            magic,
            summons,
            commands,
            mechanics,
            attacks,
        }
    }

    /// Returns the definition for a materia-granted ability.
    pub(super) fn get(&self, ability: &MateriaAbility) -> Option<&AbilityDefinition> {
        match ability {
            MateriaAbility::Magic(id) => self.magic.get(usize::from(id.raw())),
            MateriaAbility::Summon(id) => self.summons.get(usize::from(id.raw())),
            MateriaAbility::Command(command) => self.commands.get(usize::from(command.raw())),
        }
    }

    /// Returns an encoded Magic or Enemy Skill name by skill-table index.
    pub(super) fn magic_name(&self, index: usize) -> Option<&[Character]> {
        self.magic
            .get(index)
            .map(|definition| definition.name.as_slice())
    }

    /// Resolves an encoded battle command name by its kernel command byte.
    pub(super) fn command_name(&self, command: u8) -> Option<&[Character]> {
        self.command(command)
            .map(|definition| definition.name.as_slice())
    }

    /// Resolves a battle command's text and targeting by its kernel command byte.
    pub(super) fn command(&self, command: u8) -> Option<&AbilityDefinition> {
        self.commands.get(usize::from(command))
    }

    /// Resolves a battle command's targeting and camera overrides by its kernel command byte.
    pub(super) fn command_mechanics(&self, command: u8) -> Option<&CommandMechanics> {
        self.mechanics.get(usize::from(command))
    }
}
