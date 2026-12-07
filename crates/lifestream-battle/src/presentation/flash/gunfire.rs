//! Emits gun fire from actor attachments: muzzle flashes, ground glows, shell casings and sparks.
//!
//! Actor execution schedules a [`GunfireEmitter`] under the action scope, or
//! stores socket offsets for later emitters. The fixed emitter samples its
//! attachment after model-point publication. On every second eligible update it
//! births a one-update muzzle flash mesh with a ground glow below it and, unless
//! the emission window forbids debris, a [`ShellCasing`] with a spark.
//!
//! | Opcode | Attachment | Offset along the attachment's forward axis |
//! | --- | --- | --- |
//! | `96` | Weapon root | 200 native units for weapon model 0, otherwise 320 |
//! | `ad` | Attachment selector from the stream | Stream operand |
//! | `db` | Weapon root | Stream operand |
//! | `dd` | Attachment selector 7 | Socket offset 1 from `dc` |
//! | `de` | Attachment selector 6 | Socket offset 0 from `dc` |
//!
//! Effect definitions start emitters at a model point index with a fixed
//! offset ([`start_for_effect`]); the effect invocation owns them. The emitter
//! and its births run in the actor callback pool, so they do not hold the
//! effect's action.
//!
//! A negative attachment selector selects the weapon root; an actor without a
//! weapon uses its motion root. The offset moves the flash only; shells start at
//! the attachment origin. Explicit pause holds every worker.

use crate::{
    actor::{ActorAttachments, ModelPoints},
    catalog::BATTLE_SCALE,
    combatant::party::PartyMember,
    effect::{
        common::{gunfire::GunfireAssets, FlashAssets},
        runtime::result::EffectDetached,
        sprite::{Billboard, SpriteAnimation, SpriteGrowth},
    },
    presentation::{action::ActionPlayback, TransformSamples},
    turn::clock::TimerHolds,
};
use lifestream_fixed::{Angle, Q12Vec2, Q12};
use lifestream_render::layer::SceneLayer;
use lifestream_render::model::ModelMaterial;

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::{camera::visibility::RenderLayers, prelude::*};
use lifestream_formats::battle::{ActorPresentation, GunfireWindow};
use log::error;
use rand::{rngs::SmallRng, RngExt, SeedableRng};
use std::f32::consts::FRAC_PI_2;

/// Selects the attachment frame of a gun-fire emitter.
#[derive(Clone)]
enum GunfirePoint {
    /// The weapon root, or the motion root of an actor without a weapon.
    Weapon,
    /// The model point named by an attachment selector slot, from 0 through 15.
    Selector(usize),
    /// A model point index.
    Index(usize),
}

/// Selects the source of a gun-fire emitter's flash offset.
#[derive(Clone)]
enum GunfireOffset {
    /// The weapon-model offset of a party actor; other actors start no emitter.
    Muzzle,
    /// A stream-supplied offset in native battle units.
    Fixed(i16),
    /// The actor's [`ParticleOffsets`] entry 0 or 1, read on the first update.
    Socket(usize),
}

/// Retains the socket offsets that stream opcode `dc` stores on an actor.
///
/// Entry `i` holds `value * scale >> 12` in native battle units, with the actor's
/// Q12 placement scale at the time of the write. Opcodes `de` and `dd` read
/// entries 0 and 1. The values stay until the next write or actor teardown.
#[derive(Component, Default)]
pub(crate) struct ParticleOffsets {
    /// Scaled offsets in native battle units for socket entries 0 and 1.
    pub values: [i16; 2],
}

/// Emits gun fire from an actor attachment for a stream-selected window.
///
/// The action scope owns the emitter and its particles. The emitter retires on
/// the update where its age reaches `start + duration`.
#[derive(Component)]
pub(crate) struct GunfireEmitter {
    /// Scene actor that owns the attachment and the shell direction.
    actor: Entity,
    /// Attachment frame of the flash and the shell origin.
    point: GunfirePoint,
    /// Source of the flash offset in native battle units.
    offset: GunfireOffset,
    /// First eligible age in battle frames.
    start: u8,
    /// Emission length and debris choice.
    window: GunfireWindow,
    /// Emitter age in unpaused battle frames, starting at 0 on the scheduling update.
    age: u16,
    /// Emitter-owned random source for shell velocities and glow rotations.
    random: SmallRng,
    /// Scene root of an effect-owned emitter; action-owned emitters find it through their action scope.
    root: Option<Entity>,
}

/// Selects the model point, flash offset and window of an effect-started emitter.
pub(crate) struct GunfireStart {
    /// Zero-based model point index of the actor.
    pub point: usize,
    /// Flash offset in native battle units along the point's forward axis.
    pub offset: i16,
    /// First eligible emitter age in battle frames.
    pub start: u8,
    /// Emission length and debris choice.
    pub window: GunfireWindow,
}

/// Marks a muzzle flash or ground glow that shows for a single update.
#[derive(Component)]
pub(crate) struct GunfireFlash;

/// Moves a shell casing under gravity until its second bounce.
///
/// State uses native battle coordinates, where Y grows downward and Y zero is
/// the ground. Each update draws the shell before it moves.
#[derive(Component)]
pub(crate) struct ShellCasing {
    /// Native world position in battle units.
    position: IVec3,
    /// Native velocity in battle units per battle frame.
    velocity: IVec3,
    /// Bounces so far; the second bounce retires the shell after its draw.
    bounces: u8,
    /// Set after the second bounce; the next update removes the shell.
    retire: bool,
    /// Shell-owned random source for bounce velocities.
    random: SmallRng,
    /// Scene root of an effect-owned shell; action-owned shells find it through their action scope.
    root: Option<Entity>,
}

/// Schedules gun-fire emitters and stores socket offsets during actor execution.
///
/// Returns false for operations of other families. `pose` supplies the actor's
/// placement scale for `dc`.
pub(super) fn schedule(
    commands: &mut Commands,
    scope: Entity,
    actor: Entity,
    operation: &ActorPresentation,
    pose: &TransformSamples,
) -> bool {
    let (point, offset, start, window) = match operation {
        ActorPresentation::ActorAttachment { start, window } => {
            (GunfirePoint::Weapon, GunfireOffset::Muzzle, start, window)
        }
        ActorPresentation::IndexedAttachment {
            attachment,
            offset,
            start,
            window,
        } => (
            GunfirePoint::Selector(usize::from(*attachment)),
            GunfireOffset::Fixed(*offset),
            start,
            window,
        ),
        ActorPresentation::AttachmentVisual {
            offset,
            start,
            window,
        } => (
            GunfirePoint::Weapon,
            GunfireOffset::Fixed(*offset),
            start,
            window,
        ),
        ActorPresentation::ParticlesSocketA { start, window } => (
            GunfirePoint::Selector(7),
            GunfireOffset::Socket(1),
            start,
            window,
        ),
        ActorPresentation::ParticlesSocketB { start, window } => (
            GunfirePoint::Selector(6),
            GunfireOffset::Socket(0),
            start,
            window,
        ),
        ActorPresentation::AttachmentSize { selector, value } => {
            // Native Q12 scale `0x1000` is the ordinary actor size.
            let scale = Q12::from_f32_trunc(pose.current.scale.x).0;
            let scaled = Q12(scale).mul(i32::from(*value));
            let index = usize::from(*selector);
            commands
                .entity(actor)
                .entry::<ParticleOffsets>()
                .or_default()
                .and_modify(move |mut offsets| {
                    if let Some(entry) = offsets.values.get_mut(index) {
                        *entry = scaled as i16;
                    }
                });
            return true;
        }
        _ => return false,
    };
    commands.spawn((
        GunfireEmitter {
            actor,
            point,
            offset,
            start: *start,
            window: *window,
            age: 0,
            // Entity identities fix the sequence per emitter, so inspector captures repeat.
            random: SmallRng::seed_from_u64(scope.to_bits() ^ actor.to_bits().rotate_left(32)),
            root: None,
        },
        ChildOf(scope),
    ));
    true
}

/// Starts a gun-fire emitter for `actor` beneath an effect invocation `owner`.
///
/// `root` is the battle scene root that holds the gun-fire and flash assets.
/// The invocation owns the emitter, its flashes and its shells, so effect
/// cancellation removes them. The emitter ages from the next fixed update.
pub(crate) fn start_for_effect(
    commands: &mut Commands,
    root: Entity,
    owner: Entity,
    actor: Entity,
    start: GunfireStart,
) {
    commands.spawn((
        GunfireEmitter {
            actor,
            point: GunfirePoint::Index(start.point),
            offset: GunfireOffset::Fixed(start.offset),
            start: start.start,
            window: start.window,
            age: 0,
            // Entity identities fix the sequence per emitter, so inspector captures repeat.
            random: SmallRng::seed_from_u64(owner.to_bits() ^ actor.to_bits().rotate_left(32)),
            root: Some(root),
        },
        ChildOf(owner),
    ));
}

/// Draws a native 15-bit random value.
fn draw(random: &mut SmallRng) -> i32 {
    i32::from(random.random::<u16>() & 0x7fff)
}

/// Converts a native world position to Bevy battle world units.
fn world(native: IVec3) -> Vec3 {
    Vec3::new(native.x as f32, -native.y as f32, -native.z as f32) * BATTLE_SCALE
}

/// Starts a camera-facing spark at `anchor` with Q12 scales `scale`.
///
/// The spark moves `scale.x >> 4` native units toward the camera.
fn spark(
    commands: &mut Commands,
    scope: Entity,
    root: Entity,
    assets: &FlashAssets,
    anchor: Vec3,
    scale: IVec2,
) {
    let Some(frame) = assets.frames.first() else {
        return;
    };
    let factors = Q12Vec2(scale).to_vec2();
    commands.spawn((
        Mesh3d(frame.clone()),
        MeshMaterial3d(assets.material.clone()),
        SpriteAnimation {
            root,
            frames: assets.frames.clone(),
            frame: 0,
        },
        SpriteGrowth {
            previous: factors,
            current: factors,
            step: Vec2::ZERO,
        },
        Billboard {
            anchor,
            offset: Vec3::ZERO,
            radial: (-scale.x >> 4) as f32 * BATTLE_SCALE,
            roll: 0.0,
            scale: Vec2::ONE,
        },
        Transform::default(),
        Visibility::default(),
        RenderLayers::layer(SceneLayer::Battle.id()),
        EffectDetached,
        ChildOf(scope),
    ));
}

/// Moves a shell for an update; returns the native spark position of a bounce.
///
/// Gravity adds 30 native units per update to the Y velocity. A shell at or below
/// the ground reflects a quarter of its height and loses three quarters of its
/// speed; the random draws follow the order Y, X, Z.
fn step(shell: &mut ShellCasing) -> Option<IVec3> {
    shell.position += shell.velocity;
    shell.velocity.y += 30;
    if shell.position.y < 0 {
        return None;
    }
    shell.velocity.y = ((-shell.velocity.y) >> 2) - (draw(&mut shell.random) & 31);
    shell.position.y = (-shell.position.y) >> 2;
    shell.velocity.x = (shell.velocity.x >> 2) - 16 + (draw(&mut shell.random) & 31);
    shell.velocity.z = (shell.velocity.z >> 2) - 16 + (draw(&mut shell.random) & 31);
    shell.bounces += 1;
    shell.retire = shell.bounces >= 2;
    Some(shell.position)
}

/// Spawns `parts` as children of a new entity at `transform` under `scope`.
fn spawn_mesh(
    commands: &mut Commands,
    scope: Entity,
    parts: &[(Handle<Mesh>, Handle<ModelMaterial>)],
    transform: Transform,
    bundle: impl Bundle,
) {
    let layers = RenderLayers::layer(SceneLayer::Battle.id());
    let parent = commands
        .spawn((
            bundle,
            transform,
            Visibility::default(),
            layers.clone(),
            EffectDetached,
            ChildOf(scope),
        ))
        .id();
    for (mesh, material) in parts {
        commands.spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            Transform::default(),
            Visibility::default(),
            layers.clone(),
            ChildOf(parent),
        ));
    }
}

/// Advances gun-fire flashes, emitters and shells after model-point publication in [`FixedUpdate`].
///
/// Flashes from the preceding update retire first. Emitters then birth flashes
/// and shells; shells draw and move. Missing actors or attachments retire their
/// emitter with an error; explicit pause holds every worker.
pub(crate) fn advance(
    mut commands: Commands,
    scopes: Query<&ChildOf, With<ActionPlayback>>,
    roots: Query<(&GunfireAssets, &FlashAssets, Option<&TimerHolds>)>,
    actors: Query<(
        &ActorAttachments,
        &ModelPoints,
        &TransformSamples,
        Option<&PartyMember>,
        Option<&ParticleOffsets>,
    )>,
    flashes: Query<Entity, With<GunfireFlash>>,
    mut emitters: Query<(Entity, &mut GunfireEmitter, &ChildOf)>,
    mut shells: Query<(Entity, &mut ShellCasing, &mut Transform, &ChildOf)>,
) {
    let Ok((assets, sparks, holds)) = roots.single() else {
        return;
    };
    if holds.is_some_and(|holds| holds.paused) {
        return;
    }
    for entity in &flashes {
        commands.entity(entity).despawn();
    }
    for (entity, mut shell, mut transform, parent) in &mut shells {
        let root = match shell.root {
            Some(root) => root,
            None => match scopes.get(parent.parent()) {
                Ok(scope) => scope.parent(),
                Err(_) => {
                    commands.entity(entity).despawn();
                    continue;
                }
            },
        };
        if shell.retire {
            commands.entity(entity).despawn();
            continue;
        }
        transform.translation = world(shell.position);
        if let Some(bounce) = step(&mut shell) {
            // A bounce spark uses Q12 scales 0x200 by 0x400.
            spark(
                &mut commands,
                parent.parent(),
                root,
                sparks,
                world(bounce),
                IVec2::new(0x200, 0x400),
            );
        }
    }
    for (entity, mut emitter, parent) in &mut emitters {
        let scope = parent.parent();
        let root = match emitter.root {
            Some(root) => root,
            None => match scopes.get(scope) {
                Ok(scope) => scope.parent(),
                Err(_) => {
                    commands.entity(entity).despawn();
                    continue;
                }
            },
        };
        let age = emitter.age;
        emitter.age = emitter.age.saturating_add(1);
        let Some(elapsed) = age.checked_sub(u16::from(emitter.start)) else {
            continue;
        };
        if elapsed >= u16::from(emitter.window.frames) {
            commands.entity(entity).despawn();
            continue;
        }
        // Births follow the battle frame's double buffer, so every second update emits.
        if elapsed % 2 != 0 {
            continue;
        }
        let outcome = (|| -> Result<bool> {
            let (attachments, points, pose, member, offsets) = actors
                .get(emitter.actor)
                .context("gun-fire actor is absent")?;
            let offset = match &emitter.offset {
                GunfireOffset::Fixed(offset) => *offset,
                GunfireOffset::Socket(index) => offsets
                    .and_then(|offsets| offsets.values.get(*index).copied())
                    .unwrap_or(0),
                // Weapon model 0 uses 200 native units; models 1 through 15 use 320.
                GunfireOffset::Muzzle => match member {
                    Some(member) => {
                        let model = member
                            .initial
                            .weapon
                            .weapon_model
                            .as_ref()
                            .map_or(0, |model| model.mesh);
                        if model & 0x0f == 0 {
                            200
                        } else {
                            320
                        }
                    }
                    None => return Ok(false),
                },
            };
            let fixed = points
                .fixed
                .as_ref()
                .context("gun-fire model points are absent")?;
            let selector = match &emitter.point {
                GunfirePoint::Weapon => None,
                GunfirePoint::Selector(slot) => attachments.selectors.get(*slot).cloned().flatten(),
                GunfirePoint::Index(index) => Some(*index),
            };
            let attachment = match selector {
                Some(index) => fixed
                    .get(index)
                    .with_context(|| format!("gun-fire model point {index} is absent"))?,
                None => points
                    .weapon_fixed
                    .as_ref()
                    .or(fixed.first())
                    .context("gun-fire weapon root is absent")?,
            };
            // The flash's local frame turns mesh +Y onto the attachment's native -Z and
            // moves it `offset` native units along that axis; Bevy +Z is native -Z.
            let local = Transform {
                translation: Vec3::new(0.0, 0.0, f32::from(offset) * BATTLE_SCALE),
                rotation: Quat::from_rotation_x(-FRAC_PI_2),
                scale: Vec3::ONE,
            };
            let flash = attachment.mul_transform(local).compute_transform();
            ensure!(flash.is_finite(), "gun-fire flash transform is non-finite");
            spawn_mesh(&mut commands, scope, &assets.flash, flash, GunfireFlash);
            // The glow turns by `rand & 0x3ff` of 4096 units per turn, below 90 degrees.
            let yaw = (draw(&mut emitter.random) & 0x3ff) as f32 * Angle::RADIANS_PER_UNIT;
            commands.spawn((
                GunfireFlash,
                Mesh3d(assets.glow_mesh.clone()),
                MeshMaterial3d(assets.glow_material.clone()),
                Transform::from_xyz(flash.translation.x, 0.0, flash.translation.z)
                    .with_rotation(Quat::from_rotation_y(-yaw)),
                Visibility::default(),
                RenderLayers::layer(SceneLayer::Battle.id()),
                EffectDetached,
                ChildOf(scope),
            ));
            if !emitter.window.debris {
                return Ok(true);
            }
            let origin = attachment.translation() / BATTLE_SCALE;
            ensure!(origin.is_finite(), "gun-fire shell origin is non-finite");
            let position = IVec3::new(origin.x as i32, -origin.y as i32, -origin.z as i32);
            // Native local velocity: X back in [-75, -60], Y up in [-150, -119], Z in [20, 35].
            let local = IVec3::new(
                -60 - (draw(&mut emitter.random) & 15),
                (draw(&mut emitter.random) & 31) - 150,
                (draw(&mut emitter.random) & 15) + 20,
            );
            // The actor rotation turns the velocity; native axes are (x, -y, -z) in Bevy.
            let turned =
                pose.current.rotation * Vec3::new(local.x as f32, -local.y as f32, -local.z as f32);
            let mut shell = ShellCasing {
                position,
                velocity: IVec3::new(turned.x as i32, -turned.y as i32, -turned.z as i32),
                bounces: 0,
                retire: false,
                random: SmallRng::seed_from_u64(draw(&mut emitter.random) as u64),
                root: emitter.root,
            };
            // The birth spark uses Q12 scales 0x400 by 0x800 at the shell origin.
            spark(
                &mut commands,
                scope,
                root,
                sparks,
                world(position),
                IVec2::new(0x400, 0x800),
            );
            // The shell draws at its origin on its birth update, then moves.
            let transform =
                Transform::from_translation(world(position)).with_rotation(pose.current.rotation);
            if let Some(bounce) = step(&mut shell) {
                spark(
                    &mut commands,
                    scope,
                    root,
                    sparks,
                    world(bounce),
                    IVec2::new(0x200, 0x400),
                );
            }
            spawn_mesh(&mut commands, scope, &assets.shell, transform, shell);
            Ok(true)
        })();
        match outcome {
            Ok(true) => {}
            Ok(false) => {
                commands.entity(entity).despawn();
            }
            Err(failure) => {
                error!("Battle gun fire stopped: {failure:#}");
                commands.entity(entity).despawn();
            }
        }
    }
}
