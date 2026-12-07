//! Prepares common shadow geometry and follows actor placement at the fixed clock.
//!
//! The stage owns geometry and the ground plane. Actors own shape bindings and
//! visible shadow materials. Fixed execution updates ground samples before
//! presentation interpolation; scene teardown retires all shadow entities.

use crate::{
    actor::{
        appearance::{
            fade::{self, TintFadeLease},
            status::{StatusScale, StatusTint},
            ActorTint,
        },
        program::AnimationBinding,
        staging::pose::{StageViews, StagedShadow},
    },
    catalog::BATTLE_SCALE,
    presentation::TransformSamples,
    state::BattleSceneRoot,
    turn::clock::TimerHolds,
};
use lifestream_app::vfs::VFS;
use lifestream_render::layer::SceneLayer;
use lifestream_render::model::{geometry::Geometry, ModelDepth, ModelLightingMode, ModelMaterial};

use crate::clock::BattleTime;
use anyhow::{ensure, Result};

use bevy::{camera::visibility::RenderLayers, prelude::*};
use lifestream_formats::battle::LmdMesh;
use log::error;
use std::f32::consts::TAU;

/// Supplies a model package's ground-shadow dimensions.
///
/// Actor registration attaches this shape to placement. Shadow construction
/// consumes added shapes; fixed execution uses them until scene teardown.
#[derive(Component, Clone, Copy)]
pub(crate) struct ShadowShape {
    /// X/Z multipliers converted from the actor member's unsigned Q12 words.
    pub scale: Vec2,
    /// Actor-local forward offset in Bevy battle world units; absence selects battle X/Z zero.
    pub offset: Option<f32>,
}

impl ShadowShape {
    /// Projects the animated model root onto the stage ground plane in Bevy battle world units.
    ///
    /// `root` is the root joint displacement of the current motion frame in
    /// placement-local Bevy battle units. Placement scale, rotation and translation
    /// carry it to the world, so root motion moves the shadow with the body.
    pub(crate) fn pose(&self, placement: &Transform, root: Vec3, ground: f32) -> Transform {
        let forward = placement.rotation * Vec3::Z;
        let rotation = Quat::from_rotation_y(forward.x.atan2(forward.z));
        let translation = match self.offset {
            Some(offset) => {
                let root = placement.transform_point(root);
                let offset = rotation * Vec3::new(0.0, 0.0, offset);
                Vec3::new(root.x + offset.x, ground, root.z + offset.z)
            }
            None => Vec3::new(0.0, ground, 0.0),
        };
        Transform {
            translation,
            rotation,
            scale: Vec3::new(
                placement.scale.x * self.scale.x,
                1.0,
                placement.scale.z * self.scale.y,
            ),
        }
    }
}

/// Retains common shadow geometry and the scene's ground plane until teardown.
#[derive(Component)]
pub(crate) struct ShadowGeometry {
    /// Stage-owned triangle geometry in Bevy model-local battle units.
    pub mesh: Handle<Mesh>,
    /// Ground Y in Bevy battle world units, selected before scene acceptance.
    pub ground: f32,
}

/// Binds a visible ground shadow to its actor placement until teardown.
///
/// The shadow reads the actor's current [`ShadowShape`], so a model replacement
/// such as Frog resizes it.
#[derive(Component)]
pub(crate) struct ActorShadow {
    /// Scene-owned placement entity supplying home movement, scale, shape and visibility.
    pub actor: Entity,
}

/// Builds the common ground shadow as a black disk with uniform alpha `0x60`.
///
/// `KAGE.DAT` holds a 16-segment fan of radius 900 native units around the
/// origin. Lifestream keeps its largest radius but draws [`SHADOW_SEGMENTS`]
/// segments, so the outline reads as a circle instead of a polygon.
///
/// On devices with Gouraud alpha blending the PC version gives the third vertex
/// of the mesh alpha `0xff`, which draws a darker wedge in one fan triangle.
/// Without that capability the shadow is uniform. Lifestream treats the wedge
/// as a PC renderer quirk and does not use the exceptional alpha.
pub(crate) fn prepare(vfs: &VFS) -> Result<Mesh> {
    let source: LmdMesh = vfs.get_parsed("ff7/data/battle/kage.dat")?;
    let radius = source
        .vertices
        .iter()
        .map(|[x, _, z]| Vec2::new(f32::from(*x), f32::from(*z)).length())
        .fold(0.0, f32::max)
        * BATTLE_SCALE;
    ensure!(radius > 0.0, "shadow mesh has no extent");
    let mut geometry = Geometry {
        positions: Vec::new(),
        normals: Vec::new(),
        colors: Vec::new(),
        uvs: None,
    };
    let rim = |segment: usize| {
        let angle = segment as f32 * TAU / SHADOW_SEGMENTS as f32;
        Vec3::new(angle.cos() * radius, 0.0, angle.sin() * radius)
    };
    for segment in 0..SHADOW_SEGMENTS {
        // The winding matches the source fan, whose faces point up in Bevy space.
        for position in [rim(segment), rim(segment + 1), Vec3::ZERO] {
            geometry.positions.push(position);
            geometry.normals.push(Vec3::Y);
            geometry.colors.push([0, 0, 0, 0x60]);
        }
    }
    geometry.mesh()
}

/// Number of fan segments in the ground shadow disk.
const SHADOW_SEGMENTS: usize = 64;

/// Constructs an actor's ground shadow in Last after model registration.
pub(crate) fn spawn(
    mut commands: Commands,
    scenes: Query<(Entity, &ShadowGeometry), With<BattleSceneRoot>>,
    actors: Query<
        (
            Entity,
            &ShadowShape,
            &TransformSamples,
            &Visibility,
            Option<&AnimationBinding>,
        ),
        Added<ShadowShape>,
    >,
    roots: Query<&TransformSamples>,
    mut materials: ResMut<Assets<ModelMaterial>>,
) {
    let Ok((scene, geometry)) = scenes.single() else {
        return;
    };
    for (actor, shape, placement, visible, binding) in &actors {
        let root = binding
            .and_then(|binding| roots.get(binding.player).ok())
            .map_or(Vec3::ZERO, |root| root.current.translation);
        let pose = shape.pose(&placement.current, root, geometry.ground);
        let mut material = ModelMaterial::new(AlphaMode::Blend, 1.0, 0.0, None);
        material.set_lighting_mode(ModelLightingMode::Unlit);
        // Shadows draw after the stage and before effects, which blend over them.
        material.depth = ModelDepth::Ground;
        commands.spawn((
            ActorShadow { actor },
            TransformSamples {
                previous: pose,
                current: pose,
            },
            pose,
            *visible,
            Mesh3d(geometry.mesh.clone()),
            MeshMaterial3d(materials.add(material)),
            RenderLayers::layer(SceneLayer::Battle.id()),
            ChildOf(scene),
        ));
    }
}

/// Updates ground samples in FixedUpdate after actor placement, motion and staging changes.
///
/// Placement and staged poses follow the root joint of the published motion
/// frame. Staging tracks can move the shadow off the staged pose or hide it.
pub(crate) fn advance(
    geometry: Query<&ShadowGeometry>,
    staging: StageViews,
    actors: Query<
        (
            &TransformSamples,
            &Visibility,
            &ShadowShape,
            Option<&StatusScale>,
            Option<&AnimationBinding>,
        ),
        Without<ActorShadow>,
    >,
    roots: Query<&TransformSamples, Without<ActorShadow>>,
    mut shadows: Query<(&ActorShadow, &mut TransformSamples, &mut Visibility)>,
) {
    let Ok(geometry) = geometry.single() else {
        return;
    };
    for (shadow, mut samples, mut visible) in &mut shadows {
        let Ok((placement, visibility, shape, status, binding)) = actors.get(shadow.actor) else {
            visible.set_if_neq(Visibility::Hidden);
            continue;
        };
        // Small and growth scale the shadow with the model.
        let ratio = status.map_or(1.0, |status| status.current + status.growth);
        let shape = ShadowShape {
            scale: shape.scale * ratio,
            offset: shape.offset,
        };
        let root = binding
            .and_then(|binding| roots.get(binding.player).ok())
            .map_or(Vec3::ZERO, |root| root.current.translation);
        samples.previous = samples.current;
        samples.current = match staging.shadow(shadow.actor, 1.0) {
            Ok(Some(StagedShadow::Pose(pose))) => shape.pose(&pose, root, geometry.ground),
            // Surface shadows lie at the staged root's height above the stage shadow height.
            // They are effect shadows below the actor position, so root motion does not move them.
            Ok(Some(StagedShadow::Surface(pose))) => {
                shape.pose(&pose, Vec3::ZERO, geometry.ground + pose.translation.y)
            }
            // Path shadows lie at native Y zero instead of the stage shadow height.
            Ok(Some(StagedShadow::Ground(pose))) => Transform {
                translation: Vec3::new(pose.translation.x, 0.0, pose.translation.z),
                rotation: Quat::IDENTITY,
                scale: Vec3::new(
                    pose.scale.x * shape.scale.x,
                    1.0,
                    pose.scale.z * shape.scale.y,
                ),
            },
            Ok(Some(StagedShadow::Hidden)) => {
                visible.set_if_neq(Visibility::Hidden);
                continue;
            }
            Ok(None) => shape.pose(&placement.current, root, geometry.ground),
            Err(failure) => {
                error!("Battle actor shadow unavailable: {failure:#}");
                visible.set_if_neq(Visibility::Hidden);
                continue;
            }
        };
        visible.set_if_neq(*visibility);
    }
}

/// Publishes interpolated actor fade to shadow material alpha in [`Update`].
///
/// The actor's RGB mix weight gives the complementary source-color weight.
/// Shadows use that weight as alpha over their prepared vertex alpha. A live effect fade lease supplies the
/// weight instead of the actor tint. Hidden actors retain their tint state.
pub(crate) fn present(
    time: BattleTime,
    roots: Query<&TimerHolds>,
    fades: Query<&TintFadeLease>,
    statuses: Query<&StatusTint>,
    actors: Query<&ActorTint>,
    shadows: Query<(&ActorShadow, &MeshMaterial3d<ModelMaterial>)>,
    mut materials: ResMut<Assets<ModelMaterial>>,
) {
    let leases = fade::strongest(time.overstep_fraction(), &roots, &fades, &statuses);
    for (shadow, handle) in &shadows {
        let weight = match leases.get(&shadow.actor) {
            Some((_, weight)) => *weight,
            None => {
                let Ok(tint) = actors.get(shadow.actor) else {
                    continue;
                };
                tint.previous.w + (tint.current.w - tint.previous.w) * time.overstep_fraction()
            }
        };
        if weight.is_finite() {
            let alpha = 1.0 - weight.clamp(0.0, 1.0);
            if let Some(mut material) = materials.get_mut(&handle.0) {
                // Every write re-prepares the material for rendering.
                if material.alpha() != alpha {
                    material.set_alpha(alpha);
                }
            }
        }
    }
}
