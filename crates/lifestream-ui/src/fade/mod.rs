//! Fullscreen fade overlays for game contexts.
//!
//! The fade module renders one fullscreen overlay per "fade layer" so
//! different game contexts (field, battle, menu, ...) can each drive
//! their own fade independently of the others. A layer-tagged
//! [`FadeMessage`] from any sender mutates the matching overlay's
//! state during the fixed frame. The owner of each layer advances its fade
//! by a 30 Hz frame per fixed tick; a per-frame system samples the fade
//! between ticks and pushes the resulting color and blend mode into a
//! custom 2D material.
//!
//! Every request names its [`FadeOwner`]. When a fade ends, the layer host
//! emits a [`FadeCompletionMessage`] tagged with the layer and the owner of
//! that fade. A fade ends when it reaches its endpoint, when it completes at
//! once, or when a request of another owner or an overlay reset replaces it
//! before its endpoint. Each consumer reads only the completions of its own
//! owner, so a fade of one owner cannot end the wait of another.
//!
//! Field map transitions target a dedicated overlay fade layer with a
//! [`FadeRequestMessage`] variant so the fade state can preserve script-owned
//! fades, reverse an engine load fade-in, and hold completed fade-outs while
//! signalling completion without restarting the transition fade.
//! Field-load fade-ins use another dedicated variant so startup script
//! fades can replace the automatic fade-in. The field crate applies the
//! field layer requests, including known field-local fade cancellations,
//! and the menu crate applies the menu layer requests.
//! Field-load setup resets the overlay to opaque black and immediately
//! pushes that sample into the render material before field content can
//! become visible.
//!
//! # Coordinate space
//!
//! Each overlay fills the whole viewport of its camera. Field fades render
//! through the field UI camera, which covers the window; the menu fade renders through
//! the menu UI camera. [`FadeLayer::FieldVm`] uses the
//! [`UiPlane::Field`] z band so VM fades cover the field scene but
//! not field windows. [`FadeLayer::FieldOverlay`] uses the
//! [`UiPlane::Field`] z band so map transitions and menu-entry
//! transitions cover field windows too. [`FadeLayer::MenuOverlay`] uses the
//! [`UiPlane::Menu`] layer and z band so menu transitions can
//! cover menu UI while the field remains hidden by the field overlay.
//!
//! [`UiPlane::Field`]: lifestream_render::layer::UiPlane::Field
//! [`UiPlane::Field`]: lifestream_render::layer::UiPlane::Field
//! [`UiPlane::Field`]: lifestream_render::layer::UiPlane::Field
//! [`UiPlane::Menu`]: lifestream_render::layer::UiPlane::Menu

mod material;
mod overlay;
mod sample;
mod state;

pub use state::{FadeColor, FadeRequest};

pub(crate) use material::FadeOverlayMaterialPlugin;
pub use material::{FadeOverlayBlendMode, FadeOverlayMaterial, FULL_REGION};
use overlay::fade_spawn_overlay;
pub use overlay::{fade_overlay_sync_materials, FadeOverlay, FULL_VIEWPORT};
pub use state::FadeState;

use bevy::prelude::*;
use lifestream_types::FrameDuration;
use std::time::Duration;

/// Identifies which game context's fade overlay a message targets.
///
/// Adding a new context (e.g. battle or menu) means extending this
/// enum, adding a z-band mapping in [`lifestream_render::layer`], and spawning the
/// corresponding overlay entity in [`FadePlugin::build`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FadeLayer {
    /// VM/script overlay rendered above the field scene and below field windows.
    FieldVm,
    /// Engine overlay rendered above the field scene and field windows.
    FieldOverlay,
    /// Menu overlay rendered above menu UI.
    MenuOverlay,
}

/// Requests a fade operation on a specific overlay.
///
/// Most requests replace the active fade state. Field map-transition
/// requests let the fade state decide whether the map-jump fade latch
/// allows the engine fade-to-black, reverses an engine field-load
/// fade-in, or completes immediately because an explicit fade owns the
/// overlay. Field-load fade-in requests run only while no explicit fade
/// owns the overlay.
#[derive(Message, Debug, Clone)]
pub struct FadeMessage {
    /// Which fade overlay the request applies to.
    pub layer: FadeLayer,
    /// Requester of the fade, echoed by its [`FadeCompletionMessage`].
    pub owner: FadeOwner,
    /// Operation requested on the targeted overlay.
    pub request: FadeRequestMessage,
}

/// Requester of a fade.
///
/// The owner travels with the fade from its [`FadeMessage`] to its
/// [`FadeCompletionMessage`]. A request of an owner that replaces the running
/// fade of the same owner ends that fade without a completion; the owner
/// waits for the new fade instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FadeOwner {
    /// Field script fades.
    Script,
    /// The engine fade-in that reveals the field after a field load or a battle.
    FieldLoad,
    /// The field fade-out before a map jump or a world jump.
    MapJump,
    /// Menu, scripted menu and tutorial transitions.
    Menu,
}

/// Operation requested on a [`FadeLayer`].
#[derive(Debug, Clone, PartialEq)]
pub enum FadeRequestMessage {
    /// Fades a black engine overlay over a wall-clock duration.
    BlackTransition {
        /// Whether black fades away rather than covering the screen.
        opening: bool,
        /// Host-owned fade duration in seconds, independent of field-frame units.
        duration: Duration,
    },
    /// Apply a resolved script or engine fade request.
    Request {
        /// Resolved fade payload.
        request: FadeRequest,
    },
    /// Start the field map-transition fade-to-black when the map-jump fade latch allows it.
    FieldMapTransitionToBlack {
        /// Duration of the engine transition fade in field frames.
        duration: FrameDuration,
    },
    /// Start the field-load fade-in from black when no explicit fade owns the overlay.
    FieldLoadFadeIn {
        /// Duration of the engine fade-in in field frames.
        duration: FrameDuration,
    },
}

/// Reports that the fade of an owner ended on a layer.
///
/// The layer host emits it once per fade: in the fixed frame where the fade
/// reaches its endpoint, in the frame of a request that completes at once, or
/// when a request of another owner or an overlay reset replaces the fade.
/// Consumers treat all three alike and read only their own [`FadeOwner`].
#[derive(Message, Debug, Clone)]
pub struct FadeCompletionMessage {
    /// Which fade overlay the fade ran on.
    pub layer: FadeLayer,
    /// Requester of the fade that ended.
    pub owner: FadeOwner,
}

/// Ordered fade sets used by fixed-frame fade systems.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, SystemSet)]
pub enum FadeSystems {
    /// Applies queued fade requests to authoritative fade state.
    ApplyRequests,
    /// Emits fade completion messages after visual fade progress reaches its endpoint.
    FinalizeCompletion,
}

/// Plugin that owns all fade overlays.
///
/// Spawns one overlay entity per supported [`FadeLayer`] at startup, registers
/// the custom 2D material, and advances fades and their materials in [`Update`].
/// Scene adapters register fixed-frame request and completion handlers.
pub struct FadePlugin;

impl Plugin for FadePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(FadeOverlayMaterialPlugin)
            .add_message::<FadeMessage>()
            .add_message::<FadeCompletionMessage>()
            .add_systems(Startup, fade_spawn_initial_overlays)
            .add_systems(Update, fade_overlay_sync_materials);
    }
}

/// Spawns one overlay entity per supported fade layer at startup.
fn fade_spawn_initial_overlays(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<FadeOverlayMaterial>>,
) {
    fade_spawn_overlay(
        &mut commands,
        &mut meshes,
        &mut materials,
        FadeLayer::FieldVm,
    );
    fade_spawn_overlay(
        &mut commands,
        &mut meshes,
        &mut materials,
        FadeLayer::FieldOverlay,
    );
    fade_spawn_overlay(
        &mut commands,
        &mut meshes,
        &mut materials,
        FadeLayer::MenuOverlay,
    );
}
