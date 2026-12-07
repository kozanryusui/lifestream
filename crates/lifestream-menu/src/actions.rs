//! Lets plugins bind buttons of the party menu's top level to actions.
//!
//! A plugin adds a [`PartyMenuActionBinding`] to [`PartyMenuActions`] at
//! startup. While the selector rests on the command list, the bound button
//! writes [`PartyMenuAction`] with the binding's id. The plugin opens its
//! screen above the party menu, for example an option list; the party menu
//! skips its input while an option list is open. Vanilla binds nothing.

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
