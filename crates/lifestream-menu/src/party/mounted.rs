//! Active party screens own their interaction state and drawing resources.
//!
//! [`ActivePartyScreen`] is authoritative until the host replaces it. Each
//! variant pairs state with handles and releases its resources through cleanup.

use super::config::{ConfigMenuState, ConfigMenuUi};
use super::item::{ItemMenuState, ItemMenuUi};
use super::magic::{MagicMenuState, MagicMenuUi};
use super::save::SaveMenuUi;
use super::status::{StatusMenuState, StatusMenuUi};
use super::{
    equip::{EquipMenuState, EquipMenuUi},
    limit::{LimitMenuState, LimitMenuUi},
    materia::{MateriaMenuState, MateriaMenuUi},
};
use crate::save_browser::SaveBrowser;

use crate::party_select::{PartySelectState, PartySelectUi};
use lifestream_ui::{
    handles::{UiCursorHandle, UiScreenHandle, UiTextHandle, UiWindowHandle},
    window::UiWindowSurface,
};

use bevy::prelude::*;
use lifestream_ui::LifestreamUi;

/// Owns the active party screen's interaction state and entity handles.
///
/// Screen constructors produce this resource. Input, animation, and transition
/// systems consume its active variant until the screen root is replaced or the
/// party-menu session closes.
#[derive(Resource, Debug)]
pub(crate) enum ActivePartyScreen {
    /// Owns Save's party transition anchors; the browser owns selection.
    Save(SaveMenuUi),
    /// Owns Config and its nested editors.
    Config {
        /// Interaction state owned for this screen's lifetime.
        state: ConfigMenuState,
        /// Entity handles owned for this screen's lifetime.
        ui: ConfigMenuUi,
    },
    /// Owns the Item submenu.
    Item {
        /// Interaction state owned for this screen's lifetime.
        state: ItemMenuState,
        /// Entity handles owned for this screen's lifetime.
        ui: ItemMenuUi,
    },
    /// Owns the Magic submenu.
    Magic {
        /// Interaction state owned for this screen's lifetime.
        state: MagicMenuState,
        /// Entity handles owned for this screen's lifetime.
        ui: MagicMenuUi,
    },
    /// Owns the top-level party screen.
    Main(PartyMainUi),
    /// Owns the Equip submenu.
    Equip {
        /// Interaction state owned for this screen's lifetime.
        state: EquipMenuState,
        /// Entity handles owned for this screen's lifetime.
        ui: EquipMenuUi,
    },
    /// Owns the Materia submenu.
    Materia {
        /// Interaction state owned for this screen's lifetime.
        state: MateriaMenuState,
        /// Entity handles owned for this screen's lifetime.
        ui: MateriaMenuUi,
    },
    /// Owns the Limit submenu.
    Limit {
        /// Interaction state owned for this screen's lifetime.
        state: LimitMenuState,
        /// Entity handles owned for this screen's lifetime.
        ui: LimitMenuUi,
    },
    /// Owns the Status submenu.
    Status {
        /// Interaction state owned for this screen's lifetime.
        state: StatusMenuState,
        /// Entity handles owned for this screen's lifetime.
        ui: StatusMenuUi,
    },
    /// Owns the PHS submenu.
    Phs {
        /// Interaction state owned for this screen's lifetime.
        state: PartySelectState,
        /// Entity handles owned for this screen's lifetime.
        ui: PartySelectUi,
    },
}

/// Owns top-menu entities.
#[derive(Debug, Clone)]
pub(crate) struct PartyMainUi {
    /// Confirmation root retained until Quit is dismissed or Main is removed.
    pub(super) quit: Option<UiScreenHandle>,
    /// Root owning all party-menu windows.
    pub(crate) screen: UiScreenHandle,
    /// Party-detail window and its animation root.
    pub(super) party: UiWindowHandle,
    /// Command window and its animation root.
    pub(super) commands: UiWindowHandle,
    /// Time-and-gil window and its animation root.
    pub(super) time: UiWindowHandle,
    /// Location window and its animation root.
    pub(super) location: UiWindowHandle,
    /// Replaceable content root containing party rows.
    pub(super) party_content: UiWindowSurface,
    /// Replaceable content root containing play time and gil.
    pub(super) time_content: UiWindowSurface,
    /// Clock display that [`Self::time_content`] shows: seconds and whether the hours colon is lit.
    pub(super) time_shown: (u32, bool),
    /// Replaceable command labels used by submenu transitions.
    pub(super) command_content: UiWindowSurface,
    /// Screen-local selected command label present only during submenu transitions.
    pub(super) transition_command: Option<UiTextHandle>,
    /// Hand cursor for the command selector.
    pub(super) command_cursor: UiCursorHandle,
    /// Hand cursor for party targeting and Order.
    pub(super) party_cursor: UiCursorHandle,
    /// Blinking hand cursor for the selected Order source.
    pub(super) order_source_cursor: UiCursorHandle,
}

impl PartyMainUi {
    /// Releases screen-owned materials and entities after the host hides this screen.
    pub(crate) fn unmount(&self, commands: &mut Commands, _ui: &mut LifestreamUi) {
        commands.entity(self.screen.root).despawn();
    }
}

impl ActivePartyScreen {
    /// Resolves the screen root and command window used by host transitions.
    pub(super) fn transition_surfaces(&self) -> (&UiScreenHandle, &UiWindowHandle) {
        match self {
            Self::Save(ui) => (&ui.screen, &ui.command),
            Self::Main(ui) => (&ui.screen, &ui.commands),
            Self::Config { ui, .. } => (&ui.screen, &ui.command),
            Self::Item { ui, .. } => (&ui.screen, &ui.command),
            Self::Magic { ui, .. } => (&ui.screen, &ui.command),
            Self::Equip { ui, .. } => (&ui.screen, &ui.command),
            Self::Materia { ui, .. } => (&ui.screen, &ui.command),
            Self::Limit { ui, .. } => (&ui.screen, &ui.command),
            Self::Status { ui, .. } => (&ui.screen, &ui.command),
            Self::Phs { ui, .. } => (&ui.screen, &ui.command),
        }
    }

    /// Releases resources through the active screen's owner before replacement.
    pub(crate) fn unmount(
        &self,
        commands: &mut Commands,
        toolkit: &mut LifestreamUi,
        browser: Option<&SaveBrowser>,
    ) {
        match self {
            Self::Save(ui) => ui.unmount(commands, browser),
            Self::Main(ui) => ui.unmount(commands, toolkit),
            Self::Config { ui, .. } => ui.unmount(commands, toolkit),
            Self::Item { ui, .. } => ui.unmount(commands, toolkit),
            Self::Magic { ui, .. } => ui.unmount(commands, toolkit),
            Self::Equip { ui, .. } => ui.unmount(commands, toolkit),
            Self::Materia { ui, .. } => ui.unmount(commands, toolkit),
            Self::Limit { ui, .. } => ui.unmount(commands, toolkit),
            Self::Status { ui, .. } => ui.unmount(commands, toolkit),
            Self::Phs { ui, .. } => ui.unmount(commands, toolkit),
        }
    }
}
