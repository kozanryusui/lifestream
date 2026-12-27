//! Submits bound effect batches to scene-owned presentation controllers.
//!
//! Invocation flow binds operands before submission. This adapter owns typed ECS
//! access for births and result delivery; failures cancel the invocation and children.

mod actors;

use super::*;
use crate::arena::fade::{Backdrop, FadeTarget};
use crate::camera::scene::CameraRig;
use crate::effect::lightning::Lightning;
use crate::effect::lock::BattleLock;
use crate::effect::mesh::{MeshPlacement, ViewCover};
use crate::effect::runtime::result::EffectDetached;
use crate::effect::shard;
use bevy::ecs::system::SystemParam;
use lifestream_media::audio::AudioCommandMessage;
use std::borrow::Cow;
use std::time::Duration;

/// Supplies presentation assets and queries during fixed effect submission.
#[derive(SystemParam)]
pub(crate) struct EffectOutput<'w, 's> {
    /// Deferred births and teardown applied before subsequent fixed consumers.
    pub(super) commands: Commands<'w, 's>,
    /// Scene-owned mesh assets used for geometry births.
    pub(super) meshes: ResMut<'w, Assets<Mesh>>,
    /// Scene-owned material assets used for visual births.
    pub(super) materials: ResMut<'w, Assets<ModelMaterial>>,
    /// Scene render inputs used to bind and submit image captures.
    pub(super) capture_inputs: CaptureInputs<'w, 's>,
    /// Immutable actor motion assets selected for auxiliary model playback.
    motions: Res<'w, Assets<ActorMotion>>,
    /// Action-owned result queues that accept deduplicated presentation cues.
    pub(super) scopes: Query<'w, 's, (&'static ActionPlayback, &'static mut ResultDelivery)>,
    /// Live particle fields whose sources can be rebound by this batch.
    field_controllers: Query<'w, 's, &'static mut ParticleField>,
    /// Scene-owned common impact definitions and flash sprites for actor visuals.
    common: Query<'w, 's, (&'static ImpactCatalog, &'static FlashAssets)>,
    /// Live lightning graphs whose segment endpoints fragment births can sample.
    pub(super) graphs: Query<'w, 's, (&'static Lightning, &'static ChildOf)>,
}

impl EffectOutput<'_, '_> {
    /// Submits an ordered batch and reports whether its owner remains executable.
    pub(super) fn apply(
        &mut self,
        batch: Vec<(bool, batch::PreparedOperation)>,
        root: Entity,
        entity: Entity,
        mut captures: Option<&mut CapturedAnchors>,
        fields: &mut FieldBindings,
    ) -> bool {
        let commands = &mut self.commands;
        let meshes = &mut self.meshes;
        let materials = &mut self.materials;
        let capture_inputs = &mut self.capture_inputs;
        let motions = &self.motions;
        let scopes = &mut self.scopes;
        let field_controllers = &mut self.field_controllers;
        let common = &self.common;
        let mut failed = false;
        for (detached, operation) in batch {
            // The common actor visuals run in the actor callback pool, which the
            // next action does not wait for.
            let detached = detached
                || matches!(
                    operation,
                    batch::PreparedOperation::Impact { .. }
                        | batch::PreparedOperation::GroundFlash(_)
                        | batch::PreparedOperation::Gunfire { .. }
                        | batch::PreparedOperation::Spark { .. }
                );
            // The marking commands run in command order around the operation's
            // births, so the owner's new children are the parts of this operation.
            if detached {
                commands.queue(move |world: &mut World| {
                    let existing = world
                        .get::<Children>(entity)
                        .map(|children| children.to_vec())
                        .unwrap_or_default();
                    if let Ok(mut owner) = world.get_entity_mut(entity) {
                        owner.insert(DetachedBirths(existing));
                    }
                });
            }
            match operation {
                batch::PreparedOperation::CaptureImage { birth, recipient } => {
                    if let Err(error) =
                        capture_inputs.spawn(commands, materials, root, entity, recipient, birth)
                    {
                        abort(commands, entity, error);
                        failed = true;
                        break;
                    }
                }
                batch::PreparedOperation::Lightning(birth) => {
                    if let Err(error) =
                        lightning::spawn(commands, meshes, materials, root, entity, birth)
                    {
                        abort(commands, entity, error);
                        failed = true;
                        break;
                    }
                }
                batch::PreparedOperation::ArenaFade { recipe, target } => {
                    commands.spawn((
                        ArenaFade {
                            root,
                            samples: recipe.samples,
                            color: recipe.color,
                            target,
                            age: 0,
                            held: false,
                        },
                        ChildOf(entity),
                    ));
                }
                batch::PreparedOperation::StageBlackout => {
                    // The lease belongs to the scene root, so it outlives the effect.
                    commands.spawn((
                        ArenaFade {
                            root,
                            samples: Cow::Borrowed(&[0.0]),
                            color: Vec3::ZERO,
                            target: FadeTarget::Backdrop(Backdrop {
                                extent: Vec2::new(320.0, 240.0),
                                depth: None,
                            }),
                            age: 0,
                            held: true,
                        },
                        ChildOf(root),
                    ));
                }
                batch::PreparedOperation::ScreenMarker(birth) => {
                    marker::spawn(commands, meshes, materials, root, entity, birth);
                }
                batch::PreparedOperation::ScreenOverlay(ramp) => {
                    screen::request_overlay(commands, root, entity, &ramp);
                }
                batch::PreparedOperation::ScreenWhiteout(updates) => {
                    commands
                        .entity(root)
                        .insert(screen::ScreenWhiteout::new(updates));
                }
                batch::PreparedOperation::ScreenColors(colors) => {
                    commands.spawn((screen::ScreenColors::new(root, colors), ChildOf(entity)));
                }
                batch::PreparedOperation::MusicVolume { ticks, target } => {
                    // Sound driver ticks run at 60 Hz.
                    let duration = Duration::from_secs_f64(f64::from(ticks) / 60.0);
                    commands.queue(move |world: &mut World| {
                        if let Some(mut messages) =
                            world.get_resource_mut::<Messages<AudioCommandMessage>>()
                        {
                            messages.write(AudioCommandMessage::TransitionMusicVolume {
                                duration,
                                target,
                            });
                        }
                    });
                }
                batch::PreparedOperation::Shards(birth) => {
                    if let Err(error) =
                        shard::spawn(commands, meshes, materials, root, entity, birth)
                    {
                        abort(commands, entity, error);
                        failed = true;
                        break;
                    }
                }
                batch::PreparedOperation::Actors(change) => {
                    actors::apply(commands, root, entity, change);
                }
                batch::PreparedOperation::LockBattle {
                    timers,
                    ticks,
                    drained,
                } => {
                    commands.spawn((
                        BattleLock {
                            root,
                            timers,
                            age: 0,
                            waited: 0,
                            ticks,
                            drained,
                        },
                        ChildOf(entity),
                    ));
                }
                batch::PreparedOperation::FormationPose(index) => {
                    commands.queue(move |world: &mut World| {
                        if let Some(mut rig) = world.get_mut::<CameraRig>(root) {
                            rig.formation = index;
                        }
                    });
                }
                batch::PreparedOperation::Model {
                    slot,
                    model,
                    playback,
                    recipient,
                } => {
                    let Some(saved) = captures.as_deref_mut() else {
                        abort(
                            commands,
                            entity,
                            anyhow!("effect model slot storage is absent"),
                        );
                        failed = true;
                        break;
                    };
                    match auxiliary::spawn(
                        commands, root, entity, model, playback, motions, materials,
                    ) {
                        Ok(model) => {
                            let previous = match saved
                                .models
                                .insert((recipient, slot), ModelBinding::Live(model))
                            {
                                Some(ModelBinding::Live(entity)) => Some(entity),
                                Some(ModelBinding::Pending(previous)) => previous,
                                None => None,
                            };
                            if let Some(previous) = previous {
                                commands.entity(previous).try_despawn();
                            }
                        }
                        Err(error) => {
                            abort(commands, entity, error);
                            failed = true;
                            break;
                        }
                    }
                }
                batch::PreparedOperation::RemoveModel { slot, recipient } => {
                    if let Some(binding) = captures
                        .as_deref_mut()
                        .and_then(|saved| saved.models.remove(&(recipient, slot)))
                    {
                        let model = match binding {
                            ModelBinding::Live(entity) => Some(entity),
                            ModelBinding::Pending(previous) => previous,
                        };
                        if let Some(model) = model {
                            commands.entity(model).try_despawn();
                        }
                    } else {
                        abort(commands, entity, anyhow!("effect model slot is absent"));
                        failed = true;
                        break;
                    }
                }
                batch::PreparedOperation::Field {
                    recipe,
                    source,
                    sample,
                    recipient,
                } => {
                    let key = (recipient, recipe.slot);
                    let controller = commands
                        .spawn((
                            ParticleField {
                                root,
                                recipe,
                                source,
                                sample,
                                recipient,
                                age: 0,
                            },
                            Transform::default(),
                            Visibility::Inherited,
                            ChildOf(entity),
                        ))
                        .id();
                    fields.slots.insert(key, controller);
                }
                batch::PreparedOperation::Trail {
                    recipe,
                    input,
                    initial,
                } => {
                    trail::spawn(
                        commands, meshes, materials, root, entity, recipe, input, initial,
                    );
                }
                batch::PreparedOperation::QuadTrail(birth) => {
                    trail::quads::spawn(commands, meshes, materials, root, entity, birth);
                }
                batch::PreparedOperation::Lines { recipe, origin } => {
                    line::spawn(commands, meshes, materials, root, entity, recipe, origin);
                }
                batch::PreparedOperation::Polygons { recipe, origin } => {
                    polygon::spawn(commands, meshes, materials, root, entity, recipe, origin);
                }
                batch::PreparedOperation::ScreenLayer(birth) => {
                    screen_layer::spawn(commands, meshes, materials, root, entity, birth);
                }
                batch::PreparedOperation::Points {
                    recipe,
                    origin,
                    rotation,
                    recipient,
                    image,
                } => {
                    let field = match &recipe.motion.field {
                        Some(slot) => match fields
                            .slots
                            .get(&(recipient, *slot))
                            .or_else(|| fields.slots.get(&(None, *slot)))
                        {
                            Some(field) => Some(*field),
                            None => {
                                abort(
                                    commands,
                                    entity,
                                    anyhow!("effect point field slot {} is absent", slot.0),
                                );
                                failed = true;
                                break;
                            }
                        },
                        None => None,
                    };
                    // Field ownership removes its points when the field expires or loses its source.
                    point::spawn(
                        commands,
                        meshes,
                        materials,
                        root,
                        field.unwrap_or(entity),
                        recipe,
                        origin,
                        rotation,
                        field,
                        image,
                    );
                }
                batch::PreparedOperation::FieldSource {
                    slot,
                    source,
                    recipient,
                } => {
                    let controller = fields
                        .slots
                        .get(&(recipient, slot))
                        .or_else(|| fields.slots.get(&(None, slot)))
                        .and_then(|controller| field_controllers.get_mut(*controller).ok());
                    match controller {
                        Some(mut controller) => controller.source = Some(source),
                        None => {
                            abort(commands, entity, anyhow!("effect field source slot is absent; field births require an earlier fixed update"));
                            failed = true;
                            break;
                        }
                    }
                }
                batch::PreparedOperation::StageActors(tracks) => {
                    for track in tracks {
                        commands.spawn((track, ChildOf(entity)));
                    }
                }
                batch::PreparedOperation::WordCamera(camera) => {
                    commands.spawn((camera, ChildOf(entity)));
                }
                batch::PreparedOperation::Camera(recipe) => {
                    commands.spawn((
                        CameraModifier {
                            root,
                            recipe,
                            age: 0,
                        },
                        ChildOf(entity),
                    ));
                }
                batch::PreparedOperation::Focal(recipe) => {
                    commands.spawn((
                        CameraFocal {
                            root,
                            recipe,
                            age: 0,
                        },
                        ChildOf(entity),
                    ));
                }
                batch::PreparedOperation::Pan(recipe) => {
                    commands.spawn((
                        CameraPan {
                            root,
                            recipe,
                            age: 0,
                        },
                        ChildOf(entity),
                    ));
                }
                batch::PreparedOperation::Impact { visual, placement } => {
                    let started = common
                        .get(root)
                        .context("common impact definitions are absent")
                        .and_then(|(catalog, _)| {
                            impact::start(commands, root, entity, visual, catalog, placement)
                        });
                    if let Err(error) = started {
                        abort(commands, entity, error);
                        failed = true;
                        break;
                    }
                }
                batch::PreparedOperation::GroundFlash(actors) => {
                    for (actor, scale) in actors {
                        flash::start_ground(commands, root, entity, actor, scale);
                    }
                }
                batch::PreparedOperation::Gunfire {
                    actor,
                    point,
                    offset,
                    start,
                    window,
                } => {
                    flash::start_gunfire(
                        commands,
                        root,
                        entity,
                        actor,
                        flash::GunfireStart {
                            point,
                            offset,
                            start,
                            window,
                        },
                    );
                }
                batch::PreparedOperation::Spark { anchor, scale } => {
                    // Native view offset -(scale_x >> 4) for the Q12 X scale.
                    let radial = -(scale.x * 4096.0 / 16.0).floor() * BATTLE_SCALE;
                    let started = common
                        .get(root)
                        .context("actor flash assets are absent")
                        .and_then(|(_, assets)| {
                            flash::spawn_spark(
                                commands, root, entity, assets, anchor, scale, radial,
                            )
                        });
                    if let Err(error) = started {
                        abort(commands, entity, error);
                        failed = true;
                        break;
                    }
                }
                batch::PreparedOperation::Capture => {}
                batch::PreparedOperation::Fragments(births) => {
                    for birth in births {
                        let part = MeshPart {
                            mesh: meshes.add(birth.mesh),
                            material: birth.material,
                            shape: None,
                        };
                        match mesh::spawn(
                            commands,
                            materials,
                            meshes,
                            root,
                            entity,
                            birth.anchor,
                            birth.samples,
                            &[part],
                            None,
                            None,
                            None,
                        ) {
                            Ok(controller) => {
                                if let Some(placement) = birth.placement {
                                    commands.entity(controller).insert(placement);
                                }
                                if let Some(blends) = birth.blends {
                                    commands.entity(controller).insert(blends);
                                }
                                if birth.cover {
                                    commands.entity(controller).insert(ViewCover::Zoom);
                                }
                            }
                            Err(error) => {
                                abort(commands, entity, error);
                                failed = true;
                                break;
                            }
                        }
                    }
                    if failed {
                        break;
                    }
                }
                batch::PreparedOperation::Mesh {
                    samples,
                    parts,
                    anchor,
                    placement,
                    alternate,
                    lead,
                    cover,
                } => {
                    let backdrop = match &placement {
                        Some(MeshPlacement::Camera(camera)) => {
                            camera.backdrop.as_ref().map(|backdrop| backdrop.depth)
                        }
                        _ => None,
                    };
                    let controller = mesh::spawn(
                        commands,
                        materials,
                        meshes,
                        root,
                        entity,
                        anchor,
                        samples,
                        &parts,
                        backdrop,
                        alternate.as_ref(),
                        lead,
                    );
                    let controller = match controller {
                        Ok(controller) => controller,
                        Err(error) => {
                            abort(commands, entity, error);
                            failed = true;
                            break;
                        }
                    };
                    if let Some(placement) = placement {
                        commands.entity(controller).insert(placement);
                    }
                    if let Some(cover) = cover {
                        commands.entity(controller).insert(cover);
                    }
                }
                batch::PreparedOperation::Sprites { sprites, recipient } => {
                    for sprite in sprites {
                        let follower = match sprite
                            .particle
                            .as_ref()
                            .and_then(|particle| particle.field.as_ref())
                        {
                            Some(slot) => match fields
                                .slots
                                .get(&(recipient, *slot))
                                .or_else(|| fields.slots.get(&(None, *slot)))
                            {
                                Some(entity) => Some(FieldFollower { entity: *entity }),
                                None => {
                                    abort(
                                        commands,
                                        entity,
                                        anyhow!("effect particle field slot {} is absent", slot.0),
                                    );
                                    failed = true;
                                    break;
                                }
                            },
                            None => None,
                        };
                        // Field ownership cancels its particles when the field expires or loses its source.
                        let scope = follower.as_ref().map_or(entity, |follower| follower.entity);
                        match sequence::spawn(
                            commands,
                            materials,
                            root,
                            scope,
                            sprite.frames,
                            sprite.display,
                            sprite.color,
                            sprite
                                .particle
                                .as_ref()
                                .and_then(|particle| particle.apex.as_ref())
                                .map(|_| SpriteModulation::WHITE),
                            sprite.rotation_speed,
                            &sprite.placement,
                        ) {
                            Ok(controller) => {
                                let mut controller = commands.entity(controller);
                                if let AnchorSample::View { cover } = sprite.origin.anchor {
                                    controller.insert(ViewLocked { cover });
                                }
                                controller.insert(sprite.origin);
                                if let Some(follower) = follower {
                                    controller.insert(follower);
                                }
                                if let Some(track) = sprite.track {
                                    controller.insert(track);
                                }
                                if let Some(facing) = sprite.facing {
                                    controller.insert(facing);
                                }
                                if let Some(lead) = sprite.lead.clone() {
                                    controller.insert(SpriteLead(lead));
                                }
                                if let Some(particle) = sprite.particle {
                                    if let Some(apex) = particle.apex {
                                        controller.insert(apex);
                                    }
                                    controller.insert((
                                        particle.motion,
                                        ParticlePosition {
                                            root,
                                            // A continued particle moves from its predecessor's position.
                                            previous: sprite
                                                .lead
                                                .map_or(sprite.placement.anchor, |lead| {
                                                    lead.anchor
                                                }),
                                            current: sprite.placement.anchor,
                                        },
                                    ));
                                }
                            }
                            Err(error) => {
                                abort(commands, entity, error);
                                failed = true;
                                break;
                            }
                        }
                    }
                    if failed {
                        break;
                    }
                }
                batch::PreparedOperation::Reveal { scope, reveal } => match scopes.get_mut(scope) {
                    Ok((_, mut delivery)) => {
                        if !delivery.delivered.contains(&reveal.result)
                            && !delivery.pending.iter().any(|pending| {
                                pending.result == reveal.result && pending.mode == reveal.mode
                            })
                        {
                            delivery.pending.push_back(reveal);
                        }
                    }
                    Err(error) => {
                        abort(commands, entity, Error::new(error));
                        failed = true;
                        break;
                    }
                },
                batch::PreparedOperation::Sound { request } => {
                    commands.spawn((request, ChildOf(entity)));
                }
                // The stop runs in command order, after the requests of earlier operations.
                batch::PreparedOperation::StopSound(channel) => {
                    commands.queue(move |world: &mut World| sound::stop(world, channel));
                }
            }
            if detached {
                commands.queue(move |world: &mut World| detach_births(world, entity));
            }
        }
        !failed
    }
}

/// Lists the owner's children that existed before a detached operation started its parts.
#[derive(Component)]
struct DetachedBirths(Vec<Entity>);

/// Marks the owner's children that a detached operation added as [`EffectDetached`].
fn detach_births(world: &mut World, owner: Entity) {
    let Ok(mut entity) = world.get_entity_mut(owner) else {
        return;
    };
    let Some(DetachedBirths(existing)) = entity.take::<DetachedBirths>() else {
        return;
    };
    let births: Vec<Entity> = entity
        .get::<Children>()
        .map(|children| {
            children
                .iter()
                .filter(|child| !existing.contains(child))
                .collect()
        })
        .unwrap_or_default();
    for birth in births {
        if let Ok(mut part) = world.get_entity_mut(birth) {
            part.insert(EffectDetached);
        }
    }
}
