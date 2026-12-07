//! Draws the surface and underwater navigation maps from boot atlases.
//!
//! Boot loads artwork, and scene entry restores script-visible mode and creates
//! sprites. Render updates project authoritative actor X/Z into the logical
//! viewport without advancing simulation or RNG.
//!
//! The sprites draw on the world UI camera. The compact map keeps its original
//! distance to the window's right and bottom edges; the expanded map keeps frame
//! coordinates, so it stays centered horizontally.

pub(super) mod cone;
mod load;
mod marker;
mod present;
mod spawn;

use crate::{
    lifecycle::{WorldEnterSystems, WorldInitSystems},
    vm::WorldRuntime,
    world_scene_active, WorldPhase,
};
use lifestream_app::state::{AppLoadSystems, AppState};
use lifestream_ui::{camera::UiFrame, dialog::DialogPhase};
use marker::MarkerDefinition;

use anyhow::{bail, Result as AnyResult};
use bevy::prelude::*;
use lifestream_formats::world::snapshot::SavedNavigation;
use lifestream_state::WorldMapArtwork;

/// Registers navigation assets, mode initialization, and scene presentation.
pub(crate) struct WorldNavigationPlugin;

impl Plugin for WorldNavigationPlugin {
    /// Registers boot loading, initialization, and presentation systems.
    fn build(&self, app: &mut App) {
        app.add_systems(
            OnEnter(AppState::LoadRequiredResources),
            load::load.in_set(AppLoadSystems::RequiredResources),
        )
        .add_systems(
            OnEnter(WorldPhase::Load),
            initialize_mode.in_set(WorldInitSystems::Create),
        )
        .add_systems(
            OnEnter(WorldPhase::Ready),
            spawn::spawn.in_set(WorldEnterSystems::Display),
        )
        .add_systems(
            PostUpdate,
            (present::present, cone::present).run_if(world_scene_active),
        );
    }
}

/// Restores script-visible navigation mode before the first VM pass.
/// A failed restore removes the previous scene's mode before VM setup.
fn initialize_mode(mut commands: Commands, runtime: Res<WorldRuntime>) {
    commands.insert_resource(NavigationMode::from_saved(&runtime.state.saved.navigation));
}

/// Selects the script-visible navigation overlay for the active world scene.
/// VM camera commands update it; navigation presentation and world saves read it.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavigationMode {
    /// Mode 0 displays the compact map.
    Compact,
    /// Mode 1 displays the expanded map when dialog permits it.
    Expanded,
    /// Mode 2 suppresses the map and direction cone.
    Hidden,
    /// Mode 3 suppresses the map and direction cone with a distinct saved selector.
    HiddenAlternate,
}

impl NavigationMode {
    /// Converts a packed two-bit mode into a navigation state.
    pub fn from_raw(raw: u8) -> AnyResult<Self> {
        Ok(match raw {
            0 => Self::Compact,
            1 => Self::Expanded,
            2 => Self::Hidden,
            3 => Self::HiddenAlternate,
            _ => bail!("minimap mode outside 0..=3"),
        })
    }

    /// Restores the saved navigation overlay.
    pub fn from_saved(saved: &SavedNavigation) -> Self {
        match saved {
            SavedNavigation::Compact => Self::Compact,
            SavedNavigation::Expanded => Self::Expanded,
            SavedNavigation::Hidden => Self::Hidden,
            SavedNavigation::HiddenAlternate => Self::HiddenAlternate,
        }
    }

    /// Returns the navigation overlay for a world save.
    pub fn to_saved(&self) -> SavedNavigation {
        match self {
            Self::Compact => SavedNavigation::Compact,
            Self::Expanded => SavedNavigation::Expanded,
            Self::Hidden => SavedNavigation::Hidden,
            Self::HiddenAlternate => SavedNavigation::HiddenAlternate,
        }
    }

    /// Returns the two-bit mode used by scripts.
    pub fn to_raw(&self) -> u8 {
        match self {
            Self::Compact => 0,
            Self::Expanded => 1,
            Self::Hidden => 2,
            Self::HiddenAlternate => 3,
        }
    }

    /// Reports whether the map and markers remain visible.
    pub fn visible(&self) -> bool {
        matches!(self, Self::Compact | Self::Expanded)
    }

    /// Reports whether the expanded map is requested.
    pub(crate) fn expanded(&self) -> bool {
        matches!(self, Self::Expanded)
    }
}

/// Projects world X/Z positions into the logical navigation overlay.
struct NavigationLayout {
    /// Whether dialog permits the requested expanded artwork.
    expanded: bool,
    /// Logical pixels per native map cell.
    scale: f32,
    /// Top-left position of the displayed map in frame coordinates with Y down.
    origin: Vec2,
}

impl NavigationLayout {
    /// Selects the current artwork scale and origin from script, dialog and window state.
    fn new(mode: &NavigationMode, dialog: &DialogPhase, frame: &UiFrame) -> Self {
        let expanded = mode.expanded() && *dialog == DialogPhase::Idle;
        let scale = if expanded { 24.0 } else { 8.0 };
        // The compact map moves with the window's bottom-right corner. The
        // frame's right edge lies `-left` logical pixels inside the window's
        // right edge, and its bottom edge `-bottom_shift` pixels above the
        // window bottom; frame Y grows downward here.
        let corner = if expanded {
            Vec2::ZERO
        } else {
            Vec2::new(-frame.left(), -frame.bottom_shift())
        };
        Self {
            expanded,
            scale,
            origin: Vec2::new(316.0 - scale * 11.0, 220.0 - scale * 8.0) + corner,
        }
    }

    /// Projects a canonical world position into logical navigation pixels.
    fn point(&self, position: &Vec3) -> Vec2 {
        self.origin + Vec2::new(position.x, position.z) * (self.scale / 32768.0)
    }
}

/// Retains both expanded maps, the compact map, and markers from boot.
#[derive(Resource)]
pub(crate) struct NavigationAssets {
    /// Compact map displayed at 72 by 56 logical pixels.
    pub(crate) compact: Handle<Image>,
    /// Original expanded map displayed at 216 by 168 logical pixels.
    pub(crate) expanded_original: Handle<Image>,
    /// Updated expanded map displayed at 216 by 168 logical pixels.
    pub(crate) expanded_updated: Handle<Image>,
    /// Marker image used for actor position dots.
    pub(crate) markers: Handle<Image>,
}

/// Associates a navigation sprite with its map or actor marker role.
#[derive(Component)]
pub(super) struct NavigationBinding {
    /// Background map or ordered model marker slot.
    kind: NavigationKind,
}

/// Identifies the background and the six native marker positions.
enum NavigationKind {
    /// Compact or selected expanded texture quad.
    Map(WorldMapArtwork),
    /// Actor marker with its color and display cadence.
    Marker(MarkerDefinition),
}
