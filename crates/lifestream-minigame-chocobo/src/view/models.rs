//! Spawns and updates the chocobo, jockey and course object models.
//!
//! Every model instance of the course spawns once. During the race, runner
//! chocobos and jockeys follow their runner; course objects show while the
//! simulation draws them. A model shows the animation frame that the
//! simulation selected. The ticket screen shows the chocobo and the jockey
//! of the runner page at the course origin; the result screen shows no
//! models.
//!
//! # Model transform
//!
//! The race places an instance at its position, turns it by
//! `-(yaw_byte * 360 / 250)` degrees about Y (plus 180 degrees for flagged
//! instances) and by `-180` degrees about Z, which stands the Y-down model
//! upright in the Y-up course. The `250` divisor of the original makes the
//! model turn slightly faster than the heading; the view keeps it. Jockeys
//! sit 10 units below their position.

use super::{scene_entity, scene_layer};
use crate::{
    assets::{namespace, ChocoboAssets},
    data::{LONG_OBJECTS, PLAYER_TINTS, RUNNER_TINTS, SHORT_OBJECTS},
    sim::{runner::RUNNER_COUNT, ChocoboSim},
};
use lifestream_render::model::{
    animation, archive::SkeletonModel, texture::blend, update_model_uniform, ModelMaterial,
};

use bevy::{ecs::system::SystemParam, prelude::*};
use lifestream_formats::{minigame::chocobo::ChocoboCourseId, MaterialBlendMode, MODEL_FPS};
use std::{f32::consts::PI, sync::Arc};

/// First jockey instance.
const FIRST_JOCKEY: usize = 6;
/// Instance after the last jockey.
const END_JOCKEY: usize = 16;

/// Uniform model scale: every instance stores the raw field scale `0x280`,
/// so `0x280 / 4096 * 30.4309`.
const MODEL_SCALE: f32 = 640.0 / 4096.0 * 30.4309;

/// Height offset of the jockeys below their runner position.
const JOCKEY_DROP: f32 = 10.0;

/// Short course instances that turn an extra 180 degrees.
const SHORT_TURNED_INSTANCES: [usize; 4] = [0x11, 0x13, 0x16, 0x1f];

/// Tint of the rival chocobo: `-0.390625` per channel, in 1/256 units.
const RIVAL_TINT: i32 = -100;

/// Tints of the other jockeys by runner strategy in 1/256 units.
const JOCKEY_TINTS: [[i32; 3]; 4] = [[0, 0, 0], [0x40, 0x40, 0], [0x40, 0x10, 0], [0, 0x10, 0x40]];

/// Holds an animated model instance and its playback state.
pub(crate) struct InstanceView {
    /// Root entity at the instance placement.
    root: Entity,
    /// Entity with the animation player.
    player: Entity,
    /// Per-instance materials that tints change.
    materials: Vec<Handle<ModelMaterial>>,
    /// Clip shown in the last frame.
    clip: usize,
}

/// Holds the model entities by instance index.
#[derive(Resource, Default)]
pub(crate) struct ModelViews {
    /// Instance views; `None` for instances without a model.
    instances: Vec<Option<InstanceView>>,
}

/// Returns the turn of an instance in radians in Bevy axes.
///
/// `byte` is the yaw byte of the race in `256` units per turn.
pub(crate) fn instance_turn(byte: u8, turned: bool) -> f32 {
    let mut degrees = -(f32::from(byte) * 360.0 / 250.0);
    if turned {
        degrees += 180.0;
    }
    PI - degrees.to_radians()
}

/// Spawns every model instance of the course.
pub(crate) fn spawn(
    commands: &mut Commands,
    assets: &ChocoboAssets,
    sim: &ChocoboSim,
    materials: &mut Assets<ModelMaterial>,
) -> ModelViews {
    let mut instances = Vec::with_capacity(assets.instances.len());
    for (index, model) in assets.instances.iter().enumerate() {
        let Some(model) = model else {
            instances.push(None);
            continue;
        };
        let additive = assets.additive.get(index).copied().unwrap_or(false);
        let skeleton = assets.skeletons.get(index).copied().unwrap_or_default();
        let view = spawn_instance(commands, materials, model, additive, &namespace(skeleton));
        tint(materials, &view, instance_tint(sim, index));
        instances.push(Some(view));
    }
    ModelViews { instances }
}

/// Returns the color offset of an instance in 1/256 units.
fn instance_tint(sim: &ChocoboSim, instance: usize) -> [i32; 3] {
    let setup = &sim.setup;
    if instance < RUNNER_COUNT {
        if setup.rival && instance == 1 {
            return [RIVAL_TINT; 3];
        }
        if setup.player_rides && instance == 0 {
            let tint = PLAYER_TINTS
                .get(usize::from(setup.player.color))
                .copied()
                .unwrap_or([0; 3]);
            return tint.map(i32::from);
        }
        return RUNNER_TINTS
            .get(instance)
            .copied()
            .unwrap_or([0; 3])
            .map(i32::from);
    }
    if (FIRST_JOCKEY..END_JOCKEY).contains(&instance) {
        let runner = sim.runners.iter().enumerate().find(|(index, runner)| {
            runner.jockey == instance
                && !(setup.player_rides && *index == 0)
                && !(setup.rival && *index == 1)
        });
        if let Some((_, runner)) = runner {
            return JOCKEY_TINTS
                .get(runner.strategy.index())
                .copied()
                .unwrap_or([0; 3]);
        }
    }
    [0; 3]
}

/// Applies a color offset in 1/256 units to the materials of an instance.
fn tint(materials: &mut Assets<ModelMaterial>, view: &InstanceView, offset: [i32; 3]) {
    // The race adds `offset / 256` to the 0..1 vertex colors; the material
    // offset uses 8-bit channel units, so the value scales by 255 / 256.
    let offset = Vec3::new(offset[0] as f32, offset[1] as f32, offset[2] as f32) * (255.0 / 256.0);
    for material in &view.materials {
        update_model_uniform(materials, material, |uniform| {
            uniform.color_offset = offset;
        });
    }
}

/// Spawns an animated model instance.
fn spawn_instance(
    commands: &mut Commands,
    materials: &mut Assets<ModelMaterial>,
    model: &SkeletonModel,
    additive: bool,
    namespace: &str,
) -> InstanceView {
    let root = commands
        .spawn((Transform::default(), Visibility::Hidden, scene_entity()))
        .id();
    let player = commands
        .spawn((
            Transform::default(),
            Visibility::default(),
            AnimationPlayer::default(),
            AnimationGraphHandle(model.graph.clone()),
            ChildOf(root),
        ))
        .id();
    let skeleton_root = commands
        .spawn((Transform::default(), Visibility::default(), ChildOf(player)))
        .id();
    let joints = model.skeleton.spawn(commands, skeleton_root);
    for joint in &joints {
        commands.entity(*joint).insert(Visibility::default());
    }
    animation::bind(
        commands,
        namespace,
        player,
        skeleton_root,
        joints.iter().cloned().enumerate(),
    );
    let mut handles = Vec::with_capacity(model.parts.len());
    for part in &model.parts {
        let Some(parent) = joints.get(part.joint) else {
            continue;
        };
        let Some(mut source) = materials.get(&part.material).cloned() else {
            continue;
        };
        if additive {
            if let Some((mode, alpha, _)) = blend(&MaterialBlendMode::AddHalf) {
                source.set_alpha_mode(mode);
                source.set_alpha(alpha);
            }
        }
        let material = materials.add(source);
        handles.push(material.clone());
        commands.spawn((
            Mesh3d(part.mesh.clone()),
            MeshMaterial3d(material),
            scene_layer(),
            ChildOf(*parent),
        ));
    }
    InstanceView {
        root,
        player,
        materials: handles,
        clip: usize::MAX,
    }
}

/// Groups the components that model views update.
#[derive(SystemParam)]
pub(crate) struct ModelAccess<'w, 's> {
    /// Instance root transforms and visibilities.
    roots: Query<
        'w,
        's,
        (&'static mut Transform, &'static mut Visibility),
        Without<super::ChocoboCamera>,
    >,
    /// Animation players.
    players: Query<'w, 's, &'static mut AnimationPlayer>,
}

/// Places the runner and object models and selects their frames.
pub(crate) fn sync(
    views: &mut ModelViews,
    sim: &ChocoboSim,
    assets: &ChocoboAssets,
    access: &mut ModelAccess,
) {
    let mut shown = vec![false; views.instances.len()];
    let mut placements: Vec<Option<(Vec3, u8, usize, i32)>> = vec![None; views.instances.len()];
    // Runners draw at every distance; the camera frustum hides the ones off
    // screen.
    for runner in &sim.runners {
        let position = runner.position.as_vec3();
        // The race stores the yaw as a signed byte: `-(heading >> 4)`.
        let byte = (-(runner.heading >> 4)) as i8 as u8;
        let frame = runner.anim_phase >> 8;
        for instance in [runner.bird, runner.jockey] {
            if let Some(slot) = shown.get_mut(instance) {
                *slot = true;
            }
            let drop = if (FIRST_JOCKEY..END_JOCKEY).contains(&instance) {
                JOCKEY_DROP
            } else {
                0.0
            };
            if let Some(placement) = placements.get_mut(instance) {
                *placement = Some((
                    position - Vec3::new(0.0, drop, 0.0),
                    byte,
                    runner.anim.max(0) as usize,
                    frame,
                ));
            }
        }
    }
    let objects = match sim.course_id {
        ChocoboCourseId::Long => &LONG_OBJECTS[..],
        ChocoboCourseId::Short => &SHORT_OBJECTS[..],
    };
    for (object, frame) in &sim.objects.drawn {
        let Some(record) = objects.get(*object) else {
            continue;
        };
        let instance = usize::from(record.instance);
        if let Some(slot) = shown.get_mut(instance) {
            *slot = true;
        }
        if let Some(placement) = placements.get_mut(instance) {
            *placement = Some((
                Vec3::new(
                    f32::from(record.position[0]),
                    f32::from(record.position[1]),
                    f32::from(record.position[2]),
                ),
                record.rotation[1],
                0,
                *frame,
            ));
        }
    }
    let turned = |instance: usize| {
        sim.course_id == ChocoboCourseId::Short && SHORT_TURNED_INSTANCES.contains(&instance)
    };
    for (instance, view) in views.instances.iter_mut().enumerate() {
        let Some(view) = view else {
            continue;
        };
        let placement = placements
            .get(instance)
            .copied()
            .flatten()
            .filter(|_| shown[instance]);
        let pose = placement.map(|(position, byte, clip, frame)| Pose {
            position,
            turn: instance_turn(byte, turned(instance)),
            clip,
            frame,
        });
        place(view, assets.instances.get(instance), pose, access);
    }
}

/// Hides every model instance; the result screen shows no models.
pub(crate) fn hide(views: &mut ModelViews, access: &mut ModelAccess) {
    for view in views.instances.iter_mut().flatten() {
        place(view, None, None, access);
    }
}

/// Holds the turn and the animation counter of the ticket screen runner page.
#[derive(Resource, Default)]
pub(crate) struct PageState {
    /// Turn counter; the page model's yaw byte is its negation.
    turn: i32,
    /// Animation frame counter in 1/256 frames.
    frame: i32,
}

/// Shows the chocobo and the jockey of the ticket screen runner page.
///
/// The page model stands at the course origin and turns by one yaw step on
/// every frame whose counter has bit 1. It runs the dash animation when the
/// runner has special behavior `2` and the run animation otherwise.
pub(crate) fn sync_page(
    views: &mut ModelViews,
    sim: &ChocoboSim,
    assets: &ChocoboAssets,
    state: &mut PageState,
    access: &mut ModelAccess,
) {
    let page = sim
        .tickets
        .as_ref()
        .map(|tickets| tickets.page)
        .unwrap_or(0)
        .min(RUNNER_COUNT - 1);
    let runner = &sim.runners[page];
    if sim.frame & 2 != 0 {
        state.turn += 1;
    }
    let clip = if runner.special == 2 { 1 } else { 0 };
    state.frame += 0x100;
    if assets.clip_frames(runner.bird, clip) <= state.frame >> 8 {
        state.frame &= 0xff;
    }
    // The race stores the yaw as a signed byte.
    let byte = (-state.turn) as i8 as u8;
    for (instance, view) in views.instances.iter_mut().enumerate() {
        let Some(view) = view else {
            continue;
        };
        let pose = if instance == runner.bird {
            Some(Vec3::ZERO)
        } else if instance == runner.jockey {
            Some(Vec3::new(0.0, -JOCKEY_DROP, 0.0))
        } else {
            None
        };
        let pose = pose.map(|position| Pose {
            position,
            turn: instance_turn(byte, false),
            clip,
            frame: state.frame >> 8,
        });
        place(view, assets.instances.get(instance), pose, access);
    }
}

/// Holds the placement and the animation frame of a shown instance.
struct Pose {
    /// Position in course units.
    position: Vec3,
    /// Turn about Y in radians in Bevy axes.
    turn: f32,
    /// Requested animation.
    clip: usize,
    /// Animation frame.
    frame: i32,
}

/// Places an instance and selects its frame, or hides it without a pose.
fn place(
    view: &mut InstanceView,
    model: Option<&Option<Arc<SkeletonModel>>>,
    pose: Option<Pose>,
    access: &mut ModelAccess,
) {
    let Ok((mut transform, mut visibility)) = access.roots.get_mut(view.root) else {
        return;
    };
    let Some(pose) = pose else {
        *visibility = Visibility::Hidden;
        return;
    };
    *visibility = Visibility::Inherited;
    *transform = Transform::from_translation(pose.position)
        .with_rotation(Quat::from_rotation_y(pose.turn))
        .with_scale(Vec3::splat(MODEL_SCALE));
    let Some(model) = model.and_then(Option::as_ref) else {
        return;
    };
    // A clip id beyond the instance's clips keeps the previous clip.
    let previous = view.clip;
    if pose.clip < model.nodes.len() {
        view.clip = pose.clip;
    }
    let Some(count) = model
        .frames
        .get(view.clip)
        .copied()
        .filter(|count| *count > 0)
    else {
        return;
    };
    let frame = pose.frame.clamp(0, count as i32 - 1);
    let Some(node) = model.nodes.get(view.clip).copied() else {
        return;
    };
    if let Ok(mut player) = access.players.get_mut(view.player) {
        if view.clip != previous {
            player.stop_all();
        }
        player.play(node).seek_to(frame as f32 / MODEL_FPS).pause();
    }
}
