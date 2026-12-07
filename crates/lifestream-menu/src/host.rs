//! Defines gameplay requests and feedback for menu lifecycle adapters.
//!
//! Menus push and pop the menu scene themselves. They report script completion
//! and the Continue reveal as messages that application adapters forward.

use bevy::prelude::*;
use lifestream_app::scene::{Scene, SceneStack};
use lifestream_types::MenuType;

/// Identifies the scene retained beneath a party menu.
#[derive(Debug, Clone, Copy)]
pub enum PartyHost {
    /// The menu fades the field overlay out before mounting and in after closing.
    Field,
    /// The world fades itself; its request arrives once the scene is covered.
    World,
}

/// Cancels menu presentation when its gameplay host fails.
#[derive(Message)]
pub struct MenuAbort;

/// Requests party entry after the scene accepts menu input.
#[derive(Message)]
pub struct PartyMenuRequest {
    /// Scene that owns suspension until the menu returns.
    pub host: PartyHost,
}

/// Requests a scripted screen whose host waits for completion.
#[derive(Message)]
pub struct MenuRequest {
    /// Script-selected screen and opening operands.
    pub menu_type: MenuType,
}

/// Requests tutorial playback from a scene-selected resource.
#[derive(Message)]
pub struct TutorialRequest {
    /// VFS resource path selected by scene compatibility rules.
    pub path: &'static str,
    /// Zero-based entry within the resource.
    pub entry: usize,
    /// One-based script operand used in diagnostics.
    pub id: u8,
}

/// Completes the field script's waiting menu operation.
///
/// Menus write it when a scripted screen, a tutorial or a refused request
/// ends; the application forwards it to the field VM.
#[derive(Message)]
pub struct MenuCompleted;

/// Reports that the Continue browser finished revealing the loaded field.
///
/// The application releases the field input that Continue captured.
#[derive(Message)]
pub struct ContinueRevealed;

/// Orders menu lifecycle work around application scene adapters.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MenuHostSystems {
    /// Accepts party requests after input arbitration and before state update.
    PartyRequests,
    /// Accepts script requests after dispatch, then applies menu overlay fades.
    ScriptRequests,
    /// Advances transitions after fixed fade finalization.
    Advance,
    /// Closes screens before the Update adapter releases gameplay.
    Close,
    /// Accepts tutorials before menu input sampling and the Update adapter.
    Tutorial,
    /// Consumes field-hosted screen input after gameplay availability is published.
    Input,
}

/// Allows field-hosted screen input while the menu scene suspends the field.
pub(super) fn field_suspended(stack: Res<State<SceneStack>>) -> bool {
    stack.active == Scene::Menu && stack.suspended.last() == Some(&Scene::Field)
}
