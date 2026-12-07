//! Registers world effect assets, particle timing, and scene presentation.
//!
//! Required-resource boot retains DFX and shadow materials. Fixed systems own
//! particle motion; display systems create state-scoped meshes from live records.

use super::{render, shadow, EffectCommand, WorldEffects};
use crate::schedule::{WorldFixedUpdate, WorldPresent};
use crate::{model, session, vm::WorldRuntime, world_scene_active, WorldFrameSystems, WorldPhase};
use lifestream_app::state::{AppLoadSystems, AppState};
use lifestream_app::vfs::VFS as GameVfs;
use lifestream_render::model::UnlitMaterial;

use bevy::prelude::*;
use log::error;

/// Registers effect asset loading, simulation, and display systems.
pub(crate) struct WorldEffectsPlugin;

impl Plugin for WorldEffectsPlugin {
    /// Registers the shadow material, required assets and scene-scoped effect systems.
    fn build(&self, app: &mut App) {
        app.add_plugins(shadow::WorldShadowMaterialPlugin)
            .add_systems(
                OnEnter(AppState::LoadRequiredResources),
                load_assets.in_set(AppLoadSystems::RequiredResources),
            )
            .add_systems(OnEnter(WorldPhase::InitAudio), initialize)
            .add_systems(
                WorldFixedUpdate,
                apply_requests.in_set(WorldFrameSystems::VmActions),
            )
            .add_systems(
                WorldFixedUpdate,
                render::tick
                    .in_set(WorldFrameSystems::Late)
                    .after(session::animate)
                    .run_if(crate::simulation_running),
            )
            .add_systems(
                WorldPresent,
                (
                    render::reconcile,
                    render::present,
                    shadow::reconcile,
                    shadow::present,
                )
                    .chain()
                    .after(model::presentation::present)
                    .run_if(world_scene_active),
            );
    }
}

/// Creates scene effect state after audio initialization.
/// Success advances to [`WorldPhase::InitEffects`]; failure enters [`WorldPhase::Failed`].
fn initialize(
    mut commands: Commands,
    mut runtime: ResMut<WorldRuntime>,
    mut next: ResMut<NextState<WorldPhase>>,
) {
    let mut effects = WorldEffects::default();
    if let Err(error) = drain_requests(&mut runtime, &mut effects) {
        error!("world effect initialization failed: {error:#}");
        next.set(WorldPhase::Failed);
        return;
    }
    commands.insert_resource(effects);
    next.set(WorldPhase::InitEffects);
}

/// Applies script particle requests before effect timing advances.
fn apply_requests(mut runtime: ResMut<WorldRuntime>, mut effects: ResMut<WorldEffects>) {
    if let Err(error) = drain_requests(&mut runtime, &mut effects) {
        error!("world effect request failed: {error:#}");
    }
}

/// Consumes effect requests in interpreter order.
fn drain_requests(runtime: &mut WorldRuntime, effects: &mut WorldEffects) -> anyhow::Result<()> {
    let commands = std::mem::take(&mut runtime.commands.effects);
    let mut failure = None;
    for command in commands {
        match command {
            EffectCommand::Burst(spawns) => {
                for spawn in spawns {
                    if failure.is_none() {
                        if let Err(error) = effects.spawn(
                            spawn.kind,
                            spawn.position,
                            spawn.velocity,
                            spawn.gravity,
                            spawn.heading,
                        ) {
                            failure = Some(error);
                        }
                    }
                }
            }
            EffectCommand::Repeat {
                slot,
                effect,
                period,
                model,
            } => effects.repeat(slot, effect, period, model),
            EffectCommand::Stop(slot) => effects.stop(slot),
        }
    }
    match failure {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

/// Loads particle and shadow materials during required-resource boot.
fn load_assets(
    vfs: Res<GameVfs>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<UnlitMaterial>>,
    mut shadow_materials: ResMut<Assets<shadow::WorldShadowMaterial>>,
    mut commands: Commands,
) -> Result<()> {
    let effects = render::load(&vfs.vfs, &mut images, &mut materials)?;
    let shadows = shadow::load(&vfs.vfs, &mut images, &mut shadow_materials)?;
    commands.insert_resource(effects);
    commands.insert_resource(shadows);
    Ok(())
}
