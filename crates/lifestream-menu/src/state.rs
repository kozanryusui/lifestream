//! Typed menu lifecycles own gameplay pause and fade progress.
//!
//! Party entry waits for a field pause handoff. Script-requested screens share
//! overlay phases, but retain their distinct completion notification timing.

use bevy::prelude::*;
use lifestream_types::{NameEntryTarget, PartySelectMode};

/// Stores the menu flow authoritative until its gameplay return fade completes.
#[derive(Resource, Debug, Clone)]
pub(super) enum ActiveMenuTransition {
    /// Advances the player- or script-opened party screen and gameplay handoff.
    Party {
        /// Scene that remains authoritative while the party screen owns input.
        host: PartyHost,
        /// Party-owned phase authoritative until the next lifecycle transition.
        phase: PartyPhase,
        /// Whether a field script waits for the party screen to close.
        ///
        /// Set for script-opened main menus; closing the screen then writes
        /// [`MenuCompleted`](super::host::MenuCompleted).
        script_waits: bool,
    },
    /// Advances a script-requested screen through the common overlay lifecycle.
    Scripted {
        /// Accepted screen identity retained until completion notification.
        menu: ScriptedMenu,
        /// Overlay phase advanced by fixed-frame fade completion.
        phase: ScriptedPhase,
    },
}

pub(super) use super::host::PartyHost;

/// Identifies a script-requested screen and its opening data.
#[derive(Debug, Clone)]
pub(super) enum ScriptedMenu {
    /// Opens native Save and completes when field gameplay resumes.
    Save,
    /// Selects party members and reports completion after menu cleanup.
    PartySelect {
        /// Script-owned wording and required party count retained until completion.
        mode: PartySelectMode,
    },
    /// Edits a character or Chocobo name and reports completion after field fade-in.
    NameEntry {
        /// Character record or Chocobo whose name is edited.
        target: NameEntryTarget,
    },
    /// Opens a shop and reports completion when field gameplay resumes.
    Shop {
        /// Embedded shop-table identifier validated before screen construction.
        shop_id: u8,
    },
}

/// Tracks the party screen's field handoff without script-menu overlay phases.
#[derive(Debug, Clone, Copy)]
pub(super) enum PartyPhase {
    /// Waits for the 18-field-frame fade-out before requesting pause.
    FieldFadeOut,
    /// Allows the field pause request to apply before screen construction.
    PauseHandoff,
    /// Constructs the screen on the following fixed frame.
    Mount,
    /// Lets the party screen own input and panel closing until its closure message.
    Interactive,
    /// Waits for the return field fade while gameplay has resumed.
    FieldFadeIn,
}

/// Tracks the overlay lifecycle shared by name entry and shops.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ScriptedPhase {
    /// Waits for the field overlay to become black while the field is paused.
    FieldFadeOut,
    /// Waits for an opaque menu overlay before constructing screen entities.
    MenuOverlayBlack,
    /// Waits for menu fade-in before enabling input.
    MenuFadeIn,
    /// Lets the selected screen consume input until it starts closing.
    Interactive,
    /// Waits for the menu overlay to hide the screen before cleanup.
    MenuFadeOut,
    /// Allows exit schedules to remove screen entities before field resume.
    MenuCleanup,
    /// Waits for field fade-in after gameplay resumes.
    FieldFadeIn,
}
