//! Materia submenu interaction state lives here.
//!
//! Selectors and focus are screen-owned. Character records and materia remain
//! authoritative in memory.

use lifestream_formats::CharacterId;
use lifestream_localization::{game::MateriaText, Localization};
use lifestream_state::{
    ActivePartySlot, CharacterMateriaRow, CharacterMateriaSlot, EquipmentMateriaRow,
    EquipmentMateriaSlot, MateriaSocketIndex,
};

/// Identifies a nested Check ability family.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MateriaAbilityFamily {
    /// Displays learned Magic abilities.
    Magic,
    /// Displays learned Summon abilities.
    Summon,
    /// Displays learned Command abilities.
    Command,
}

impl MateriaAbilityFamily {
    /// Returns the number of columns used by this family's ability list.
    pub(crate) fn columns(&self) -> usize {
        match self {
            Self::Magic => 3,
            Self::Summon => 1,
            Self::Command => 2,
        }
    }

    /// Returns the fixed Check label for this ability family.
    pub fn label(&self, text: &Localization) -> &'static str {
        match self {
            Self::Magic => text.game.magic.magic,
            Self::Summon => text.game.magic.summon,
            Self::Command => text.lifestream.materia.command,
        }
    }
}

/// Identifies an Arrange popup command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MateriaArrangeCommand {
    /// Sorts the party materia stock.
    Arrange,
    /// Opens the Exchange screen.
    Exchange,
    /// Returns the selected character's installed materia to stock.
    RemoveAll,
    /// Opens the stock discard selector.
    Trash,
}

/// Arrange commands in displayed row order.
pub(crate) const MATERIA_ARRANGE_COMMANDS: [MateriaArrangeCommand; 4] = [
    MateriaArrangeCommand::Arrange,
    MateriaArrangeCommand::Exchange,
    MateriaArrangeCommand::RemoveAll,
    MateriaArrangeCommand::Trash,
];

impl MateriaArrangeCommand {
    /// Returns the displayed row in Arrange popup rows.
    pub fn row(&self) -> usize {
        match self {
            Self::Arrange => 0,
            Self::Exchange => 1,
            Self::RemoveAll => 2,
            Self::Trash => 3,
        }
    }

    /// Returns the fixed popup label.
    pub fn label(&self, text: &MateriaText) -> &'static str {
        match self {
            Self::Arrange => text.popup_arrange,
            Self::Exchange => text.exchange,
            Self::RemoveAll => text.remove_all,
            Self::Trash => text.trash,
        }
    }

    /// Returns the preceding wrapped popup command.
    pub fn previous(&self) -> Self {
        match self {
            Self::Arrange => Self::Trash,
            Self::Exchange => Self::Arrange,
            Self::RemoveAll => Self::Exchange,
            Self::Trash => Self::RemoveAll,
        }
    }

    /// Returns the following wrapped popup command.
    pub fn next(&self) -> Self {
        match self {
            Self::Arrange => Self::Exchange,
            Self::Exchange => Self::RemoveAll,
            Self::RemoveAll => Self::Trash,
            Self::Trash => Self::Arrange,
        }
    }
}

/// Identifies a Trash confirmation choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MateriaTrashChoice {
    /// Confirms discarding the selected materia.
    Confirm,
    /// Keeps the selected materia.
    Cancel,
}

/// Trash confirmation choices in displayed row order.
pub(crate) const MATERIA_TRASH_CHOICES: [MateriaTrashChoice; 2] =
    [MateriaTrashChoice::Confirm, MateriaTrashChoice::Cancel];

impl MateriaTrashChoice {
    /// Returns the displayed row in confirmation rows.
    pub fn row(&self) -> usize {
        match self {
            Self::Confirm => 0,
            Self::Cancel => 1,
        }
    }

    /// Returns the fixed confirmation label.
    pub fn label(&self, text: &MateriaText) -> &'static str {
        match self {
            Self::Confirm => text.confirm,
            Self::Cancel => text.cancel,
        }
    }

    /// Returns the other confirmation choice.
    pub(crate) fn toggled(&self) -> Self {
        match self {
            Self::Confirm => Self::Cancel,
            Self::Cancel => Self::Confirm,
        }
    }
}

/// Identifies a whole-character or equipment-row Exchange operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MateriaExchangeRowOperation {
    /// Selects both equipment materia rows.
    Loadout,
    /// Selects the weapon materia row.
    Weapon,
    /// Selects the armor materia row.
    Armor,
}

impl MateriaExchangeRowOperation {
    /// Returns the displayed row in Exchange row-operation rows.
    pub fn row(&self) -> usize {
        match self {
            Self::Loadout => 0,
            Self::Weapon => 1,
            Self::Armor => 2,
        }
    }

    /// Returns the preceding row, or [`None`] at the first row.
    pub fn previous(&self) -> Option<Self> {
        match self {
            Self::Loadout => None,
            Self::Weapon => Some(Self::Loadout),
            Self::Armor => Some(Self::Weapon),
        }
    }

    /// Returns the following row, or [`None`] at the final row.
    pub fn next(&self) -> Option<Self> {
        match self {
            Self::Loadout => Some(Self::Weapon),
            Self::Weapon => Some(Self::Armor),
            Self::Armor => None,
        }
    }
}

/// Identifies the active Exchange selector.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MateriaExchangeFocus {
    /// Selects a character equipment position.
    Equipment,
    /// Selects a party materia stock position as a destination.
    Stock,
    /// Selects whole-loadout, weapon-row, or armor-row operations.
    RowOperation {
        /// Selected whole-character or equipment-row operation.
        operation: MateriaExchangeRowOperation,
    },
}

/// Identifies a held Exchange source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MateriaExchangeSource {
    /// Holds an individual equipment materia position.
    Slot(CharacterMateriaSlot),
    /// Holds a weapon or armor materia row.
    Row(CharacterMateriaRow),
    /// Holds both materia rows for a playable character.
    Loadout(CharacterId),
}

/// Stores Exchange character, equipment, stock, and held-source selectors.
#[derive(Debug)]
pub(crate) struct MateriaExchangeState {
    /// Zero-based index into PHS-available playable characters.
    pub(crate) character_index: usize,
    /// Zero-based first visible character index.
    pub(crate) first_character: usize,
    /// Selected weapon or armor row.
    pub row: EquipmentMateriaRow,
    /// Selected zero-based serialized equipment position.
    pub slot: MateriaSocketIndex,
    /// Zero-based selected party materia stock position.
    pub(crate) stock: usize,
    /// Zero-based first visible party materia stock position.
    pub(crate) first_stock: usize,
    /// Selector that owns directional input.
    pub(crate) focus: MateriaExchangeFocus,
    /// Equipment source retained until a destination is confirmed or canceled.
    pub source: Option<MateriaExchangeSource>,
}

/// Identifies the selected header command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MateriaHeaderCommand {
    /// Opens the character's derived battle-command view.
    Check,
    /// Opens stock-management actions.
    Arrange,
}

/// Stores the normal stock-list selector across equipment socket choices.
#[derive(Debug)]
pub(crate) struct MateriaStockSelector {
    /// Zero-based selected party materia position in the `0..200` range.
    pub selected: usize,
    /// Zero-based first visible party materia position.
    pub(crate) first_visible: usize,
}

/// Identifies the active Materia interaction depth.
#[derive(Debug)]
pub(crate) enum MateriaMenuFocus {
    /// Selects a weapon or armor materia position.
    Sockets(EquipmentMateriaSlot),
    /// Selects Check or Arrange in the header.
    Header(MateriaHeaderCommand),
    /// Selects a party materia stock position for the retained equipment position.
    Stock {
        /// Equipment position swapped on confirmation.
        slot: EquipmentMateriaSlot,
    },
    /// Selects an Arrange popup action.
    Arrange {
        /// Selected popup command.
        command: MateriaArrangeCommand,
    },
    /// Displays the selected character's derived command categories.
    Check {
        /// Zero-based selected available ability family.
        selected: usize,
    },
    /// Selects learned abilities within a Check family.
    Abilities {
        /// Ability family displayed by the nested list.
        family: MateriaAbilityFamily,
        /// Zero-based selected ability entry.
        selected: usize,
        /// Zero-based first visible ability row.
        first_visible: usize,
    },
    /// Selects a materia stock position to discard.
    Trash {
        /// Zero-based selected stock position in the `0..200` range.
        selected: usize,
        /// Zero-based first visible stock position.
        first_visible: usize,
    },
    /// Confirms or rejects discarding the selected stock position.
    TrashConfirm {
        /// Zero-based stock position pending deletion.
        selected: usize,
        /// Selected confirmation action.
        choice: MateriaTrashChoice,
    },
    /// Displays the equipment and stock Exchange surface.
    Exchange(MateriaExchangeState),
}

/// Stores the selected party member and Materia selectors.
#[derive(Debug)]
pub(crate) struct MateriaMenuState {
    /// Active-party slot whose record is displayed and mutated.
    pub(crate) party_slot: ActivePartySlot,
    /// Equipment row retained while header commands own focus.
    pub(crate) equipment_row: EquipmentMateriaRow,
    /// Normal stock selector retained until the Materia screen closes.
    pub(crate) stock: MateriaStockSelector,
    /// Input depth that receives Materia controls.
    pub(crate) focus: MateriaMenuFocus,
}

impl MateriaMenuState {
    /// Creates weapon-socket focus for a selected active-party slot.
    pub fn new(party_slot: ActivePartySlot) -> Self {
        let Some(index) = MateriaSocketIndex::new(0) else {
            return Self {
                party_slot,
                equipment_row: EquipmentMateriaRow::Weapon,
                stock: MateriaStockSelector {
                    selected: 0,
                    first_visible: 0,
                },
                focus: MateriaMenuFocus::Check { selected: 0 },
            };
        };
        Self {
            party_slot,
            equipment_row: EquipmentMateriaRow::Weapon,
            stock: MateriaStockSelector {
                selected: 0,
                first_visible: 0,
            },
            focus: MateriaMenuFocus::Sockets(EquipmentMateriaSlot {
                row: EquipmentMateriaRow::Weapon,
                index,
            }),
        }
    }
}
