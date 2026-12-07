//! Top-level party-menu command policy lives here.
//!
//! Script-visible masks, world handoffs, and the flashback restriction determine
//! whether each command is hidden, disabled, or enabled.

use crate::{BankId, FF7Memory, WorldMapKind};

/// Selects the top-level party-menu visibility mask.
const PARTY_MENU_VISIBLE_OFFSET: u8 = 0x1C;
/// Selects the top-level party-menu disabled mask.
const PARTY_MENU_DISABLED_OFFSET: u8 = 0x1E;
/// Command bits disabled by the Nibelheim-flashback restriction.
const PARTY_MENU_FLASHBACK_DISABLED_BITS: u16 = 0x0041;
/// PHS and Save bits in the persistent 16-bit disabled mask; field loads set
/// them and surface or underwater world entry clears them.
const PARTY_MENU_WORLD_COMMAND_BITS: u16 = 0x0300;

/// Identifies a command on the top-level party menu in display order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartyMenuCommand {
    /// Opens the Item submenu.
    Item,
    /// Opens the Magic submenu after party targeting.
    Magic,
    /// Opens the Materia submenu after party targeting.
    Materia,
    /// Opens the Equip submenu after party targeting.
    Equip,
    /// Opens the Status submenu after party targeting.
    Status,
    /// Changes active-party order or battle row.
    Order,
    /// Opens the Limit submenu after party targeting.
    Limit,
    /// Opens the Config submenu.
    Config,
    /// Opens the PHS submenu.
    Phs,
    /// Opens the Save submenu.
    Save,
    /// Requests application exit.
    Quit,
}

impl PartyMenuCommand {
    /// Returns the command bit in script-visible party-menu masks.
    fn mask(&self) -> u16 {
        match self {
            Self::Item => 0x0001,
            Self::Magic => 0x0002,
            Self::Materia => 0x0004,
            Self::Equip => 0x0008,
            Self::Status => 0x0010,
            Self::Order => 0x0020,
            Self::Limit => 0x0040,
            Self::Config => 0x0080,
            Self::Phs => 0x0100,
            Self::Save => 0x0200,
            Self::Quit => 0x0400,
        }
    }
}

/// Describes whether a top-level party-menu command can be shown and entered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartyMenuStatus {
    /// Selector traversal retains the row while its label and confirmation are suppressed.
    Hidden,
    /// Label is gray and confirmation is suppressed.
    Disabled,
    /// Label is visible and confirmation is accepted.
    Enabled,
}

/// Applies party-menu defaults to persistent field banks.
pub(crate) fn initialize_field_banks(field_banks: &mut [[u8; 256]; 5]) {
    field_banks[0][usize::from(PARTY_MENU_VISIBLE_OFFSET)] = u8::MAX;
    field_banks[0][usize::from(PARTY_MENU_VISIBLE_OFFSET) + 1] = u8::MAX;
}

impl FF7Memory {
    /// Clears PHS and Save restrictions on surface or underwater world entry.
    /// [`WorldMapKind::Glacier`] retains the incoming disabled mask.
    pub fn apply_world_menu_entry_policy(&mut self, family: &WorldMapKind) {
        if *family == WorldMapKind::Glacier {
            return;
        }
        let disabled = self.read_u16(&BankId::Bank1U16, u16::from(PARTY_MENU_DISABLED_OFFSET));
        self.write_u16(
            &BankId::Bank1U16,
            PARTY_MENU_DISABLED_OFFSET,
            disabled & !PARTY_MENU_WORLD_COMMAND_BITS,
        );
    }

    /// Disables PHS and Save when a field loads, before its init scripts run.
    ///
    /// Save points enable Save again while the player touches them, and
    /// scripts can change the mask afterwards.
    pub fn apply_field_menu_entry_policy(&mut self) {
        let disabled = self.read_u16(&BankId::Bank1U16, u16::from(PARTY_MENU_DISABLED_OFFSET));
        self.write_u16(
            &BankId::Bank1U16,
            PARTY_MENU_DISABLED_OFFSET,
            disabled | PARTY_MENU_WORLD_COMMAND_BITS,
        );
    }

    /// Disables PHS and Save when world gameplay hands control to another
    /// module.
    pub fn apply_world_menu_exit_policy(&mut self) {
        let disabled = self.read_u16(&BankId::Bank1U16, u16::from(PARTY_MENU_DISABLED_OFFSET));
        self.write_u16(
            &BankId::Bank1U16,
            PARTY_MENU_DISABLED_OFFSET,
            disabled | PARTY_MENU_WORLD_COMMAND_BITS,
        );
    }

    /// Shows a top-level party-menu command and enables or disables it, as the
    /// script masks would.
    pub fn set_menu_command_enabled(&mut self, command: &PartyMenuCommand, enabled: bool) {
        let mask = command.mask();
        let visible = self.read_u16(&BankId::Bank1U16, u16::from(PARTY_MENU_VISIBLE_OFFSET));
        self.write_u16(&BankId::Bank1U16, PARTY_MENU_VISIBLE_OFFSET, visible | mask);
        let disabled = self.read_u16(&BankId::Bank1U16, u16::from(PARTY_MENU_DISABLED_OFFSET));
        let disabled = if enabled {
            disabled & !mask
        } else {
            disabled | mask
        };
        self.write_u16(&BankId::Bank1U16, PARTY_MENU_DISABLED_OFFSET, disabled);
    }

    /// Shows or hides a top-level party-menu command and leaves its disabled
    /// state to the field and world rules.
    pub fn set_menu_command_visible(&mut self, command: &PartyMenuCommand, visible: bool) {
        let mask = command.mask();
        let current = self.read_u16(&BankId::Bank1U16, u16::from(PARTY_MENU_VISIBLE_OFFSET));
        let next = if visible {
            current | mask
        } else {
            current & !mask
        };
        if next != current {
            self.write_u16(&BankId::Bank1U16, PARTY_MENU_VISIBLE_OFFSET, next);
        }
    }

    /// Resolves a top-level party-menu command from script masks and restrictions.
    pub fn menu_status(&self, command: &PartyMenuCommand) -> PartyMenuStatus {
        if matches!(command, PartyMenuCommand::Quit) {
            return PartyMenuStatus::Enabled;
        }
        let mask = command.mask();
        let visible = self.read_u16(&BankId::Bank1U16, u16::from(PARTY_MENU_VISIBLE_OFFSET));
        if visible & mask == 0 {
            return PartyMenuStatus::Hidden;
        }
        let mut disabled = self.read_u16(&BankId::Bank1U16, u16::from(PARTY_MENU_DISABLED_OFFSET));
        if self.flashback_restriction_active() {
            disabled |= PARTY_MENU_FLASHBACK_DISABLED_BITS;
        }
        if disabled & mask != 0 {
            PartyMenuStatus::Disabled
        } else {
            PartyMenuStatus::Enabled
        }
    }
}
