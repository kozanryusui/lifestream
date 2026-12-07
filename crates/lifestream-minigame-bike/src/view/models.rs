//! Spawns and updates the rigid and animated models of the bike scene.
//!
//! Scenery models follow the road slice ring. Actors have a root entity at
//! their placement with animated rider and vehicle models, attached rigid
//! nodes and per-frame effect models. Sparks of crashing enemies respawn
//! every frame.

use super::{scene_entity, scene_layer, to_bevy, transform};
use crate::{
    assets::{BikeAssets, RigidModel, SkeletonModel, NAMESPACE},
    sim::{Actor, AnimRequest, Attachment, BikeSim, ModelAnim, Slot, SLOT_COUNT},
};
use lifestream_render::model::{animation, update_model_uniform, ModelMaterial};

use bevy::{camera::visibility::RenderLayers, ecs::system::SystemParam, prelude::*};
use lifestream_formats::MODEL_FPS;
use std::f32::consts::PI;

/// Color offset of a hit flash in 8-bit color units: `0.3 * 255`, rounded.
const FLASH_OFFSET: f32 = 77.0;

/// Uniform scale of the animated models relative to the road and the rigid
/// models (`0x40133333` as `f32`).
const SKELETON_SCALE: f32 = 2.3;

/// Holds the entities that present the simulation.
#[derive(Resource, Default)]
pub(crate) struct ModelViews {
    /// Scenery model entities by ring slot.
    pub scenery: Vec<Vec<Entity>>,
    /// Actor views in [`Slot::ALL`] order.
    pub actors: [Option<ActorView>; SLOT_COUNT],
    /// Spark effect entities of the current frame.
    pub sparks: Vec<Entity>,
}

/// Holds the entities of an actor.
pub(crate) struct ActorView {
    /// Serial of the presented actor; a new serial respawns the view.
    serial: u32,
    /// Root entity at the actor placement.
    root: Entity,
    /// Rider model.
    rider: Option<SkeletonView>,
    /// Vehicle model.
    vehicle: Option<SkeletonView>,
    /// Rigid node entities for nodes `1..`.
    nodes: Vec<Entity>,
    /// Effect model entities of the current frame.
    effects: Vec<Entity>,
}

/// Holds an animated model instance and its playback state.
pub(crate) struct SkeletonView {
    /// Entity with the animation player.
    player: Entity,
    /// Skeleton instance index.
    instance: usize,
    /// Per-instance materials that hit flashes change.
    materials: Vec<Handle<ModelMaterial>>,
    /// Clip shown in the last frame.
    clip: usize,
    /// Frame shown in the last frame.
    frame: i32,
}

/// Spawns a rigid model at a transform and returns its root entity.
pub(crate) fn spawn_rigid(
    commands: &mut Commands,
    model: &RigidModel,
    transform: Transform,
    parent: Option<Entity>,
    layers: RenderLayers,
) -> Entity {
    let mut root = commands.spawn((transform, Visibility::default(), scene_entity()));
    if let Some(parent) = parent {
        root.insert(ChildOf(parent));
    }
    let root = root.id();
    for part in &model.parts {
        commands.spawn((
            Mesh3d(part.mesh.clone()),
            MeshMaterial3d(part.material.clone()),
            layers.clone(),
            ChildOf(root),
        ));
    }
    root
}

/// Spawns an animated model below a parent entity.
fn spawn_skeleton(
    commands: &mut Commands,
    materials: &mut Assets<ModelMaterial>,
    model: &SkeletonModel,
    instance: usize,
    parent: Entity,
) -> SkeletonView {
    // Animated models face the opposite way of their nodes and draw larger.
    let player = commands
        .spawn((
            Transform::from_rotation(Quat::from_rotation_y(PI))
                .with_scale(Vec3::splat(SKELETON_SCALE)),
            Visibility::default(),
            AnimationPlayer::default(),
            AnimationGraphHandle(model.graph.clone()),
            ChildOf(parent),
        ))
        .id();
    let root = commands
        .spawn((Transform::default(), Visibility::default(), ChildOf(player)))
        .id();
    let joints = model.skeleton.spawn(commands, root);
    for joint in &joints {
        commands.entity(*joint).insert(Visibility::default());
    }
    animation::bind(
        commands,
        NAMESPACE,
        player,
        root,
        joints.iter().cloned().enumerate(),
    );
    let mut handles = Vec::with_capacity(model.parts.len());
    for part in &model.parts {
        let Some(parent) = joints.get(part.joint) else {
            continue;
        };
        let Some(source) = materials.get(&part.material).cloned() else {
            continue;
        };
        let material = materials.add(source);
        handles.push(material.clone());
        commands.spawn((
            Mesh3d(part.mesh.clone()),
            MeshMaterial3d(material),
            scene_layer(),
            ChildOf(*parent),
        ));
    }
    SkeletonView {
        player,
        instance,
        materials: handles,
        clip: usize::MAX,
        frame: -1,
    }
}

/// Replaces the scenery models of the regenerated ring slots.
pub(crate) fn sync_scenery(
    commands: &mut Commands,
    views: &mut ModelViews,
    sim: &BikeSim,
    assets: &BikeAssets,
) {
    for slot in &sim.new_slices {
        let Some(entities) = views.scenery.get_mut(*slot) else {
            continue;
        };
        for entity in entities.drain(..) {
            commands.entity(entity).despawn();
        }
        let Some(models) = sim.scenery_models.get(*slot) else {
            continue;
        };
        for model in models {
            if let Some(Some(rigid)) = assets.models.get(usize::from(model.model)) {
                entities.push(spawn_rigid(
                    commands,
                    rigid,
                    transform(&model.placement),
                    None,
                    scene_layer(),
                ));
            }
        }
    }
}

/// Groups the assets and components that actor views update.
#[derive(SystemParam)]
pub(crate) struct ActorAccess<'w, 's> {
    /// Per-instance materials that hit flashes change.
    materials: ResMut<'w, Assets<ModelMaterial>>,
    /// Actor root transforms.
    transforms: Query<'w, 's, &'static mut Transform>,
    /// Node visibilities.
    visibilities: Query<'w, 's, &'static mut Visibility>,
    /// Animation players of the animated models.
    players: Query<'w, 's, &'static mut AnimationPlayer>,
}

/// Spawns, updates and removes the actor views.
pub(crate) fn sync_actors(
    commands: &mut Commands,
    views: &mut ModelViews,
    sim: &BikeSim,
    assets: &BikeAssets,
    access: &mut ActorAccess,
) {
    let ActorAccess {
        materials,
        transforms,
        visibilities,
        players,
    } = access;
    for (slot, view_slot) in Slot::ALL.iter().zip(&mut views.actors) {
        let actor = sim.actors.get(slot);
        let stale = match (actor, view_slot.as_ref()) {
            (Some(actor), Some(view)) => view.serial != actor.serial,
            (None, Some(_)) => true,
            _ => false,
        };
        if stale {
            if let Some(view) = view_slot.take() {
                commands.entity(view.root).despawn();
            }
        }
        let Some(actor) = actor else {
            continue;
        };
        let view = view_slot.get_or_insert_with(|| spawn_actor(commands, materials, actor, assets));
        if let Ok(mut root) = transforms.get_mut(view.root) {
            *root = transform(&actor.look.placement);
        }
        for (index, entity) in view.nodes.iter().enumerate() {
            if let Ok(mut visibility) = visibilities.get_mut(*entity) {
                *visibility = if index + 1 < actor.look.visible_nodes {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                };
            }
        }
        for entity in view.effects.drain(..) {
            commands.entity(entity).despawn();
        }
        for effect in &actor.look.effects {
            if let Some(entity) = spawn_attachment(commands, assets, effect, view.root) {
                view.effects.push(entity);
            }
        }
        let pairs = [
            (view.rider.as_mut(), actor.look.rider.as_ref()),
            (view.vehicle.as_mut(), actor.look.vehicle.as_ref()),
        ];
        for (skeleton_view, model) in pairs {
            if let (Some(skeleton_view), Some(model)) = (skeleton_view, model) {
                animate(skeleton_view, model, assets, materials, players);
            }
        }
    }
}

/// Spawns the view of an actor.
fn spawn_actor(
    commands: &mut Commands,
    materials: &mut Assets<ModelMaterial>,
    actor: &Actor,
    assets: &BikeAssets,
) -> ActorView {
    let root = commands
        .spawn((
            transform(&actor.look.placement),
            Visibility::default(),
            scene_entity(),
        ))
        .id();
    let mut skeleton = |anim: Option<&ModelAnim>| {
        let anim = anim?;
        let model = assets.skeletons.get(anim.instance)?;
        Some(spawn_skeleton(
            commands,
            materials,
            model,
            anim.instance,
            root,
        ))
    };
    let rider = skeleton(actor.look.rider.as_ref());
    let vehicle = skeleton(actor.look.vehicle.as_ref());
    let nodes = actor
        .look
        .nodes
        .iter()
        .skip(1)
        .map(|node| {
            spawn_attachment(commands, assets, node, root).unwrap_or_else(|| {
                commands
                    .spawn((Transform::default(), Visibility::Hidden, ChildOf(root)))
                    .id()
            })
        })
        .collect();
    ActorView {
        serial: actor.serial,
        root,
        rider,
        vehicle,
        nodes,
        effects: Vec::new(),
    }
}

/// Spawns a rigid attachment below an actor root.
fn spawn_attachment(
    commands: &mut Commands,
    assets: &BikeAssets,
    attachment: &Attachment,
    root: Entity,
) -> Option<Entity> {
    let model = assets.models.get(usize::from(attachment.model))?.as_ref()?;
    Some(spawn_rigid(
        commands,
        model,
        Transform::from_translation(to_bevy(attachment.offset)),
        Some(root),
        scene_layer(),
    ))
}

/// Shows the requested animation frame and flash of an animated model.
fn animate(
    view: &mut SkeletonView,
    model: &ModelAnim,
    assets: &BikeAssets,
    materials: &mut Assets<ModelMaterial>,
    players: &mut Query<&mut AnimationPlayer>,
) {
    let Some(skeleton) = assets.skeletons.get(view.instance) else {
        return;
    };
    let (clip, frame) = match &model.request {
        AnimRequest::Loop { clip } => (*clip, view.frame + 1),
        AnimRequest::Frame { clip, frame } => (*clip, *frame),
    };
    let Some(count) = skeleton
        .frames
        .get(clip)
        .copied()
        .filter(|count| *count > 0)
    else {
        return;
    };
    let frame = match &model.request {
        AnimRequest::Loop { .. } => frame.rem_euclid(count as i32),
        AnimRequest::Frame { .. } => frame.clamp(0, count as i32 - 1),
    };
    let Some(node) = skeleton.nodes.get(clip).copied() else {
        return;
    };
    if let Ok(mut player) = players.get_mut(view.player) {
        if clip != view.clip {
            player.stop_all();
        }
        player.play(node).seek_to(frame as f32 / MODEL_FPS).pause();
    }
    view.clip = clip;
    view.frame = frame;
    let offset = if model.flash { FLASH_OFFSET } else { 0.0 };
    for material in &view.materials {
        update_model_uniform(materials, material, |uniform| {
            uniform.color_offset = Vec3::splat(offset);
        });
    }
}

/// Respawns the spark effects of the current frame.
pub(crate) fn sync_sparks(
    commands: &mut Commands,
    views: &mut ModelViews,
    sim: &BikeSim,
    assets: &BikeAssets,
) {
    for entity in views.sparks.drain(..) {
        commands.entity(entity).despawn();
    }
    for spark in &sim.effects.sparks {
        if let Some(Some(model)) = assets.models.get(usize::from(spark.model)) {
            views.sparks.push(spawn_rigid(
                commands,
                model,
                transform(&spark.placement),
                None,
                scene_layer(),
            ));
        }
    }
}
