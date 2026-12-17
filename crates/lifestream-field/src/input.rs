//! Field input status and field-specific input permissions live here.
//!
//! Global input sampling is owned by [`lifestream_app::player_input`]. This module owns
//! field-local policy: movement-control state, the script-set player-menu
//! permission, and modal input owners. Gameplay systems combine
//! [`lifestream_app::player_input::FixedPlayerInput`] with [`FieldInputStatus`] so
//! physical input mapping stays global while field input gating stays local.

use super::{movie::FieldMovieState, FieldDataLoadedSystems, FieldFrameSystems, FieldPhase};
use crate::field_running;
use lifestream_app::scene::Scene;

use lifestream_app::player_input::{FixedPlayerInput, InputButton};

use bevy::prelude::*;

/// Requests the player-opened party-menu lifecycle after fixed input arbitration.
///
/// [`field_route_player_input`] writes this marker after capturing field input.
/// The game-menu handler consumes it through an `on_message` run condition
/// later in the same fixed field frame.
#[derive(Message, Debug, Clone, Copy)]
pub struct PartyMenuOpenRequest;

/// Identifies a modal owner that captures field player input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FieldInputOwner {
    /// The player-opened party menu owns input until field gameplay resumes.
    PartyMenu,
    /// Continue retains input until its loaded field has been revealed.
    Continue,
    /// A field debug menu owns input while it is open.
    #[cfg(feature = "dev-tools")]
    DebugMenu,
    /// The refusal window of a locked exit owns movement until it closes;
    /// dialog input stays open so OK closes the window.
    ExitRefusal,
    /// A script-opened shop, save, name entry or party selection menu owns
    /// input from its request until the menu reports completion.
    ScriptMenu,
}

/// Central field input permission state.
///
/// Systems that own an input-blocking condition update their field here. Input
/// consumers read [`Self::player_movement_allowed`] or related accessors
/// instead of reaching into each owner state. Dialog and VM script input have separate
/// gates because script movement control disables movement without disabling
/// dialog confirmation or script key polling. The player-menu permission is
/// reset for each field before init script calls may change it.
#[derive(Resource, Debug, Clone)]
pub struct FieldInputStatus {
    /// Whether the movement-control owner allows player movement input.
    movement_control_enabled: bool,
    /// Whether scripts allow field input to open the party menu.
    player_menu_enabled: bool,
    /// Modal owner that suppresses field player-input consumers.
    owner: Option<FieldInputOwner>,
    /// Whether the party menu captured input in the current fixed field frame.
    ///
    /// Scripts still read the keys in that frame, like the original, which runs
    /// its scripts before it opens the menu. Field `yougan2` polls the Menu key
    /// at its fake save point.
    menu_captured_this_frame: bool,
}

impl Default for FieldInputStatus {
    /// Builds input status with player and menu input enabled and no input owner.
    fn default() -> Self {
        Self {
            movement_control_enabled: true,
            player_menu_enabled: true,
            owner: None,
            menu_captured_this_frame: false,
        }
    }
}

impl FieldInputStatus {
    /// Captures field input during Continue's successful gameplay handoff.
    pub fn capture_for_continue(&mut self) {
        self.owner = Some(FieldInputOwner::Continue);
    }

    /// Releases Continue's input ownership after its overlay disappears.
    pub fn release_continue(&mut self) {
        if matches!(self.owner, Some(FieldInputOwner::Continue)) {
            self.owner = None;
        }
    }
    /// Stores the movement-control permission owned by the movement subsystem.
    pub(crate) fn set_movement_control_enabled(&mut self, enabled: bool) {
        self.movement_control_enabled = enabled;
    }

    /// Captures field player input while a debug menu is open and releases it after.
    ///
    /// Opening a debug menu does not take input from another owner, and
    /// closing it releases only the debug capture.
    #[cfg(feature = "dev-tools")]
    pub(crate) fn set_debug_menu_capture(&mut self, open: bool) {
        match (&self.owner, open) {
            (None, true) => self.owner = Some(FieldInputOwner::DebugMenu),
            (Some(FieldInputOwner::DebugMenu), false) => self.owner = None,
            _ => {}
        }
    }

    /// Stores whether field input may open the party menu.
    pub(crate) fn set_player_menu_enabled(&mut self, enabled: bool) {
        self.player_menu_enabled = enabled;
    }

    /// Returns whether field policy accepts a player Menu press.
    pub(crate) fn party_menu_open_allowed(&self) -> bool {
        self.player_menu_enabled && !self.is_captured()
    }

    /// Captures field player input for the player-opened party-menu lifecycle.
    pub(crate) fn capture_for_party_menu(&mut self) {
        self.owner = Some(FieldInputOwner::PartyMenu);
        self.menu_captured_this_frame = true;
    }

    /// Returns whether a modal owner currently captures field player input.
    fn is_captured(&self) -> bool {
        self.owner.is_some()
    }

    /// Captures field player input from a script menu request until
    /// [`Self::release_script_menu`].
    ///
    /// The menu scene starts some frames after the request; the capture stops
    /// movement in those frames.
    pub(crate) fn capture_for_script_menu(&mut self) {
        self.owner = Some(FieldInputOwner::ScriptMenu);
    }

    /// Releases the capture of a script-opened menu after the menu completes.
    pub fn release_script_menu(&mut self) {
        if matches!(self.owner, Some(FieldInputOwner::ScriptMenu)) {
            self.owner = None;
        }
    }

    /// Captures field movement while the refusal window of a locked exit shows.
    pub(crate) fn capture_for_exit_refusal(&mut self) {
        if self.owner.is_none() {
            self.owner = Some(FieldInputOwner::ExitRefusal);
        }
    }

    /// Releases the capture of the refusal window of a locked exit.
    pub(crate) fn release_exit_refusal(&mut self) {
        if matches!(self.owner, Some(FieldInputOwner::ExitRefusal)) {
            self.owner = None;
        }
    }

    /// Returns whether field movement and trigger systems may consume player input.
    pub(crate) fn player_movement_allowed(&self) -> bool {
        self.movement_control_enabled && !self.is_captured()
    }

    /// Returns whether the VM movement-control owner allows player movement.
    ///
    /// Input owners do not affect this value. Compatibility behavior
    /// that reads the raw player-lock state uses this accessor.
    pub(crate) fn movement_control_enabled(&self) -> bool {
        self.movement_control_enabled
    }

    /// Returns whether dialog windows may consume player input.
    pub(crate) fn dialog_input_allowed(&self) -> bool {
        matches!(self.owner, None | Some(FieldInputOwner::ExitRefusal))
    }

    /// Returns whether field VM scripts may consume player input.
    ///
    /// Scripts keep the input of the frame in which the party menu captured it.
    pub(crate) fn vm_input_allowed(&self) -> bool {
        !self.is_captured() || self.menu_captured_this_frame
    }
}

/// Plugin that initializes field-local input status.
pub(super) struct FieldInputPlugin;

impl Plugin for FieldInputPlugin {
    /// Registers field-local input status initialization.
    fn build(&self, app: &mut App) {
        app.init_resource::<FieldInputStatus>()
            .add_message::<PartyMenuOpenRequest>()
            .add_systems(
                OnEnter(FieldPhase::Load),
                field_input_initialize.in_set(FieldDataLoadedSystems::ClearTransient),
            )
            .add_systems(
                FixedUpdate,
                field_route_player_input
                    .in_set(FieldFrameSystems::InputArbitration)
                    .in_set(FieldInputSystems)
                    .run_if(field_running),
            )
            .add_systems(
                FixedUpdate,
                field_input_end_frame
                    .in_set(FieldFrameSystems::Simulation)
                    .run_if(field_running),
            )
            .add_systems(OnEnter(Scene::Field), field_input_release_party_menu);
    }
}

/// Releases the party-menu input capture when the field becomes the active scene again.
///
/// The menu scene pops when the return fade-in starts.
fn field_input_release_party_menu(mut input_status: ResMut<FieldInputStatus>) {
    if matches!(input_status.owner, Some(FieldInputOwner::PartyMenu)) {
        input_status.owner = None;
    }
}

/// Ends the script read of a party-menu press after the VM tick of its frame.
fn field_input_end_frame(mut input_status: ResMut<FieldInputStatus>) {
    if input_status.menu_captured_this_frame {
        input_status.menu_captured_this_frame = false;
    }
}

/// Initializes field input status at the start of field setup.
///
/// This runs before init script calls apply so init-time movement-control
/// commands can overwrite movement input permission during the same data-loaded
/// pass.
fn field_input_initialize(mut commands: Commands) {
    commands.insert_resource(FieldInputStatus::default());
}

/// Gives an accepted Menu press ownership before field input consumers run.
///
/// A held Menu button counts, so a button held while the menu closes opens it
/// again in the first field frame. This system runs first in the fixed field
/// frame. The capture remains
/// authoritative until the menu scene pops and the field scene is active again.
fn field_route_player_input(
    input: Res<FixedPlayerInput>,
    movie_state: Res<FieldMovieState>,
    mut input_status: ResMut<FieldInputStatus>,
    mut requests: MessageWriter<PartyMenuOpenRequest>,
) {
    if !input_status.party_menu_open_allowed()
        || movie_state.is_active()
        || !input.is_held(InputButton::Menu)
    {
        return;
    }

    input_status.capture_for_party_menu();
    requests.write(PartyMenuOpenRequest);
}

/// Routes player menu input before field gameplay consumes the fixed snapshot.
///
/// The menu host gates this set while its lifecycle owns input. Field input
/// arbitration runs it before state update and movement consumers.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FieldInputSystems;
