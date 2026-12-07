//! Renders the Glacier's two snow overlay channels.
//!
//! Fixed ticks advance intensity and source UV offsets. The Glacier owner
//! triggers both channels when its storm threshold fires.

mod load;
mod present;

use load::load;

use crate::schedule::{WorldFixedUpdate, WorldPresent};
use crate::{
    lifecycle::WorldEnterSystems, session::WorldSimulation, sky::SkyMaterial, vm::WorldRuntime,
    world_scene_active, WorldFrameSystems, WorldMapKind, WorldPhase,
};
use lifestream_app::state::{AppLoadSystems, AppState};
use lifestream_app::vfs::VFS as GameVfs;

use bevy::prelude::*;
use std::f32::consts::TAU;

/// Maximum channel brightness in display-byte units.
const MAX_INTENSITY: i32 = 128;
/// Initial brightness change in display-byte units per world tick.
const FADE_STEP: i32 = 16;
/// Snow lifetime after a storm trigger, in world ticks.
const STORM_TICKS: u8 = 100;
/// Horizontal sway of the first channel, in source texture pixels.
const FIRST_SWAY: f32 = 512.0;
/// Horizontal sway of the second channel, in source texture pixels.
const SECOND_SWAY: f32 = 256.0;
/// Vertical source scroll of the first channel, in pixels per countdown tick.
const FIRST_SCROLL: f32 = 8.0;
/// Vertical source scroll of the second channel, in pixels per countdown tick.
const SECOND_SCROLL: f32 = 4.0;

/// Registers Glacier snow artwork, scene timing, and display systems.
pub(super) struct GlacierSnowPlugin;

impl Plugin for GlacierSnowPlugin {
    /// Registers boot loading, scene entry, fixed timing, and quad presentation.
    fn build(&self, app: &mut App) {
        app.add_systems(
            OnEnter(AppState::LoadRequiredResources),
            load_assets.in_set(AppLoadSystems::RequiredResources),
        )
        .add_systems(OnEnter(WorldPhase::InitVm), initialize)
        .add_systems(
            OnEnter(WorldPhase::Ready),
            spawn_scene.in_set(WorldEnterSystems::Display),
        )
        .add_systems(
            WorldFixedUpdate,
            tick.in_set(WorldFrameSystems::Late)
                .run_if(crate::simulation_running)
                .run_if(resource_exists::<GlacierSnow>),
        )
        .add_systems(
            WorldPresent,
            present::present
                .run_if(world_scene_active)
                .run_if(resource_exists::<GlacierSnow>),
        );
    }
}

/// Loads Glacier snow artwork during required-resource boot.
fn load_assets(
    vfs: Res<GameVfs>,
    mut images: ResMut<Assets<Image>>,
    mut commands: Commands,
) -> Result<()> {
    commands.insert_resource(load(&vfs.vfs, &mut images)?);
    Ok(())
}

/// Installs snow timing for Glacier and clears it for other world families.
fn initialize(mut commands: Commands, runtime: Res<WorldRuntime>) {
    if runtime.state.configuration.selection.family != WorldMapKind::Glacier {
        commands.remove_resource::<GlacierSnow>();
        return;
    }
    commands.insert_resource(GlacierSnow::default());
}

/// Creates Glacier snow quads when the accepted world enters gameplay.
fn spawn_scene(
    mut commands: Commands,
    assets: Res<SnowAssets>,
    runtime: Res<WorldRuntime>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<SkyMaterial>>,
) {
    if runtime.state.configuration.selection.family != WorldMapKind::Glacier {
        return;
    }
    present::spawn(&mut commands, &assets, &mut meshes, &mut materials);
}

/// Retains Glacier snow image handles across world entries.
#[derive(Resource)]
struct SnowAssets {
    /// Repeating image for the first overlay channel.
    first: Handle<Image>,
    /// Repeating image for the second overlay channel.
    second: Handle<Image>,
}

/// Retains a timed snow intensity and the next source sample.
struct SnowChannel {
    /// Grayscale intensity in display-byte units, clamped to 0..=128.
    intensity: i32,
    /// Signed intensity change in display-byte units per world tick.
    speed: i32,
    /// Remaining world ticks before fade-out begins.
    countdown: u8,
    /// Source U/V offset in repeating texture pixels.
    offset: Vec2,
}

impl Default for SnowChannel {
    /// Starts an inactive channel until the Glacier owner triggers a storm.
    fn default() -> Self {
        Self {
            intensity: 0,
            speed: 0,
            countdown: 0,
            offset: Vec2::ZERO,
        }
    }
}

impl SnowChannel {
    /// Advances the fade and countdown by one world tick.
    fn advance(&mut self) {
        self.intensity = (self.intensity + self.speed).clamp(0, MAX_INTENSITY);
        if self.intensity == 0 || self.intensity == MAX_INTENSITY {
            self.speed = 0;
        }
        if self.countdown > 0 {
            self.countdown -= 1;
            if self.countdown == 0 {
                self.speed = -FADE_STEP;
            }
        }
    }
}

/// Owns Glacier overlay timing while the accepted world scene remains active.
#[derive(Resource, Default)]
pub(crate) struct GlacierSnow {
    /// First snow channel triggered by the Glacier owner.
    first: SnowChannel,
    /// Second snow channel triggered by the Glacier owner.
    second: SnowChannel,
    /// Fixed callback count modulo 256, in 30 Hz world ticks.
    phase: u8,
}

impl GlacierSnow {
    /// Restarts both snow channels for 100 world ticks with a 16-unit fade step.
    pub(crate) fn trigger(&mut self) {
        for channel in [&mut self.first, &mut self.second] {
            channel.countdown = STORM_TICKS;
            channel.speed = FADE_STEP;
        }
    }
}

/// Advances snow intensity and computes UVs for the following fixed display sample.
fn tick(simulation: Res<WorldSimulation>, mut snow: ResMut<GlacierSnow>) {
    if !simulation.running() {
        return;
    }
    snow.phase = snow.phase.wrapping_add(1);
    let angle = f32::from(snow.phase) * TAU / 256.0;
    snow.first.advance();
    snow.second.advance();
    snow.first.offset = Vec2::new(
        (angle.sin() * FIRST_SWAY).round(),
        f32::from(snow.first.countdown) * FIRST_SCROLL,
    );
    snow.second.offset = Vec2::new(
        (angle.cos() * SECOND_SWAY).round(),
        f32::from(snow.second.countdown) * SECOND_SCROLL,
    );
}
