//! Party top-menu command presentation lives here.
//!
//! Memory owns command availability. This module owns display order, labels,
//! and row placement for the top-level screen.

use lifestream_localization::game::MenuCommands;
use lifestream_state::PartyMenuCommand;

/// Defines top-menu commands in selector traversal order.
pub(super) const PARTY_MENU_COMMANDS: [PartyMenuCommand; 11] = [
    PartyMenuCommand::Item,
    PartyMenuCommand::Magic,
    PartyMenuCommand::Materia,
    PartyMenuCommand::Equip,
    PartyMenuCommand::Status,
    PartyMenuCommand::Order,
    PartyMenuCommand::Limit,
    PartyMenuCommand::Config,
    PartyMenuCommand::Phs,
    PartyMenuCommand::Save,
    PartyMenuCommand::Quit,
];

/// Returns the label drawn for `command`.
pub(super) fn label(text: &MenuCommands, command: &PartyMenuCommand) -> &'static str {
    match command {
        PartyMenuCommand::Item => text.item,
        PartyMenuCommand::Magic => text.magic,
        PartyMenuCommand::Materia => text.materia,
        PartyMenuCommand::Equip => text.equip,
        PartyMenuCommand::Status => text.status,
        PartyMenuCommand::Order => text.order,
        PartyMenuCommand::Limit => text.limit,
        PartyMenuCommand::Config => text.config,
        PartyMenuCommand::Phs => text.phs,
        PartyMenuCommand::Save => text.save,
        PartyMenuCommand::Quit => text.quit,
    }
}

/// Returns the label baseline for `command` in command-window-local native menu pixels.
pub(super) fn label_y(command: &PartyMenuCommand) -> f32 {
    match command {
        PartyMenuCommand::Item => 13.0,
        PartyMenuCommand::Magic => 39.0,
        PartyMenuCommand::Materia => 65.0,
        PartyMenuCommand::Equip => 91.0,
        PartyMenuCommand::Status => 117.0,
        PartyMenuCommand::Order => 143.0,
        PartyMenuCommand::Limit => 169.0,
        PartyMenuCommand::Config => 195.0,
        PartyMenuCommand::Phs => 221.0,
        PartyMenuCommand::Save => 247.0,
        PartyMenuCommand::Quit => 273.0,
    }
}

/// Returns the adjacent command in selector traversal order.
pub(super) fn adjacent_command(
    command: &PartyMenuCommand,
    forward: bool,
) -> Option<&'static PartyMenuCommand> {
    if forward {
        let mut commands = PARTY_MENU_COMMANDS.iter().chain(PARTY_MENU_COMMANDS.iter());
        commands.find(|candidate| *candidate == command)?;
        commands.next()
    } else {
        let mut commands = PARTY_MENU_COMMANDS
            .iter()
            .rev()
            .chain(PARTY_MENU_COMMANDS.iter().rev());
        commands.find(|candidate| *candidate == command)?;
        commands.next()
    }
}
