//! Lets plugins bind buttons of the party menu's top level to actions, and add
//! a row to the Options screen.
//!
//! A plugin adds a [`PartyMenuActionBinding`] to [`PartyMenuActions`] at
//! startup. While the selector rests on the command list, the bound button
//! writes [`PartyMenuAction`] with the binding's id. The plugin opens its
//! screen above the party menu, for example an option list; the party menu
//! skips its input while an option list is open. [`OptionsExtraRow`] works the
//! same way for Options. Vanilla binds nothing and adds no row.

use lifestream_app::player_input::InputButton;

use bevy::prelude::*;

/// Binds a button of the party menu's top level to an action id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PartyMenuActionBinding {
    /// Button that starts the action; it must have no other use on the top level.
    pub button: InputButton,
    /// Id that [`PartyMenuAction`] reports.
    pub id: u16,
}

/// Lists the bound actions of the party menu's top level.
#[derive(Resource, Debug, Clone, Default)]
pub struct PartyMenuActions(pub Vec<PartyMenuActionBinding>);

/// Reports a bound button pressed on the party menu's top level.
///
/// The party menu writes it; the plugin that registered the id reads it.
#[derive(Message, Debug, Clone, Copy)]
pub struct PartyMenuAction(pub u16);

/// Adds a row of a plugin above the language row while it exists.
///
/// OK on the row reports [`OptionsExtraRowActivated`]. The plugin can open an
/// option list above Options, which skips its input while the list is open.
#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct OptionsExtraRow {
    /// Label in the left column.
    pub label: String,
    /// Help text while the row is selected.
    pub help: String,
    /// Text in the value column; a change draws the screen again.
    pub value: String,
}

/// Reports OK on the [`OptionsExtraRow`].
#[derive(Message, Debug, Clone, Copy)]
pub struct OptionsExtraRowActivated;
