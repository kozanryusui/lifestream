//! Prepares particle births from placement and visual distributions.
//!
//! Each birth samples its anchor, scale, distribution and camera-plane reflections
//! before presentation creates entities. Radial distributions couple launch
//! velocity to position; line launches sample a second anchor for their
//! direction. A failed sample discards the entire batch.

use super::sprite::{prepare_sprite, sample_facing, sample_scale, PreparedSprite};
use crate::catalog::BATTLE_RATE;
use crate::effect::{
    particle::{ParticleApex, ParticleMotion},
    recipe::{
        FieldSlot, LineSpeed, MeshAssetId, ParticleDistribution, ParticleIntegrator,
        ParticleRecipe, SpriteScale, VectorSpread,
    },
    runtime::invocation::{
        anchors::{self, AnchorSample, AnchorSampler, CapturedAnchors},
        EffectBindings,
    },
    sprite::{track, FacingBasis, SpriteFacing},
};

use anyhow::{bail, ensure, Context as ContextExt, Result};
use bevy::{mesh::VertexAttributeValues, prelude::*};
use rand::{rngs::SmallRng, RngExt};
use std::{f32::consts::TAU, panic::Location};

/// Contains motion and optional controllers belonging to a particle birth.
pub(in crate::effect::runtime::invocation) struct ParticleBirth {
    /// Birth-owned velocity and acceleration in Bevy world units and axes.
    pub motion: ParticleMotion,
    /// Definition-owned field slot resolved during entity submission.
    pub field: Option<FieldSlot>,
    /// Definition-owned apex fade phase, beginning before its velocity turn.
    pub apex: Option<ParticleApex>,
}

/// Samples each particle before entity submission.
///
/// Zero-count bursts consume no anchor or distribution draws. Displacement,
/// velocity, acceleration and anchor-axis paths use captured frame axes when the anchor selects a
/// frame; other anchors preserve world axes. Camera-plane scale stays independent.
pub(super) fn prepare(
    mut recipe: ParticleRecipe,
    birth_index: u16,
    site: &'static Location<'static>,
    sampler: &AnchorSampler,
    saved: &CapturedAnchors,
    bindings: &EffectBindings,
    random: &mut SmallRng,
    meshes: &Assets<Mesh>,
) -> Result<Vec<PreparedSprite>> {
    let (actors, recipient) = (sampler.actors, sampler.recipient);
    let mut sprites = Vec::new();
    if recipe.count == 0 {
        return Ok(sprites);
    }
    let vertices = match &recipe.distribution {
        ParticleDistribution::MeshVertices { asset, .. } => {
            Some(source_vertices(asset, bindings, meshes)?)
        }
        _ => None,
    };
    let scale = recipe.sprite.scale.clone();
    let frame = anchors::orientation(&recipe.sprite.anchor, saved, recipient)?;
    let authored_track = recipe.sprite.track.clone();
    recipe.sprite.scale = SpriteScale::Fixed { scale: Vec2::ONE };
    for _ in 0..recipe.count {
        let base = prepare_sprite(
            recipe.sprite.clone(),
            birth_index,
            site,
            sampler,
            saved,
            bindings,
            random,
        )?;
        let source = match &recipe.distribution {
            ParticleDistribution::Line(launch) => {
                Some(sampler.sample(&launch.from, saved, random)?.0.anchor)
            }
            _ => None,
        };
        let mut placement = base.placement.clone();
        let (offset, velocity) = match &recipe.distribution {
            ParticleDistribution::Independent { position, velocity } => (
                sample_vector(position, birth_index, random)?,
                sample_vector(velocity, birth_index, random)?,
            ),
            ParticleDistribution::MeshVertices {
                offset,
                jitter,
                velocity,
                ..
            } => {
                let vertices = vertices
                    .as_ref()
                    .context("particle source vertices are absent")?;
                let vertex = vertices
                    .get(random.random_range(0..vertices.len()))
                    .context("particle source vertex is absent")?;
                let amount = Vec3::new(random.random(), random.random(), random.random());
                (
                    *vertex + *offset + (amount * 2.0 - Vec3::ONE) * jitter,
                    sample_vector(velocity, birth_index, random)?,
                )
            }
            ParticleDistribution::Radial(burst) => {
                let extent = if burst.extent > 0.0 {
                    let AnchorSample::ActorPoint { actor, .. } = &base.origin.anchor else {
                        bail!("effect radial burst requires an actor point anchor");
                    };
                    let (points, extent, _, _) = actors
                        .get(*actor)
                        .context("effect radial burst actor is absent")?;
                    let extent = extent
                        .context("effect radial burst actor extent is absent")?
                        .world_distance(points)?;
                    ensure!(
                        extent.is_finite() && extent >= 0.0,
                        "effect radial burst actor extent is invalid"
                    );
                    extent * burst.extent
                } else {
                    0.0
                };
                let amount = Vec4::new(
                    random.random(),
                    random.random(),
                    random.random(),
                    random.random(),
                );
                let radius = burst.radius.x * (1.0 - amount.x) + burst.radius.y * amount.x + extent;
                let height = burst.height.x * (1.0 - amount.y) + burst.height.y * amount.y;
                let speed = burst.speed.x * (1.0 - amount.z) + burst.speed.y * amount.z;
                let vertical = burst.vertical.x * (1.0 - amount.w) + burst.vertical.y * amount.w;
                let angle = random.random_range(0.0..TAU);
                let radial = Vec3::new(angle.cos(), 0.0, angle.sin());
                (
                    radial * radius + Vec3::Y * height,
                    radial * speed + Vec3::Y * vertical,
                )
            }
            ParticleDistribution::Line(launch) => {
                let source = source.context("particle line source is absent")?;
                let line = placement.anchor - source;
                let direction = match &launch.speed {
                    LineSpeed::Fixed(speed) => {
                        line.try_normalize()
                            .context("particle line source shares the birth position")?
                            * *speed
                    }
                    LineSpeed::Distance(fraction) => line * *fraction,
                };
                let angles = Vec3::new(random.random(), random.random(), random.random());
                let angles = (angles * 2.0 - Vec3::ONE) * launch.spread;
                // Apply fixed-axis X, Y, Z rotations; quaternion composition acts right to left.
                let world =
                    Quat::from_euler(EulerRot::ZYX, angles.z, angles.y, angles.x) * direction;
                // The launch uses world axes; later steps turn velocities by the anchor axes.
                (Vec3::ZERO, frame.inverse() * world)
            }
        };
        placement.anchor += frame * offset;
        let mut velocity = frame * velocity;
        if let Some(step) = recipe.velocity_step {
            // A battle frame lasts 1/30 second of motion.
            velocity = (velocity / BATTLE_RATE / step).trunc() * step * BATTLE_RATE;
        }
        placement.scale *= sample_scale(&scale, random);
        ensure!(
            placement.anchor.is_finite() && placement.scale.is_finite() && velocity.is_finite(),
            "effect particle birth sample is non-finite"
        );
        let track = track::sample(&authored_track, &placement, random)?;
        let facing = match &recipe.facing {
            Some(facing) => {
                let axis = ((offset - facing.origin) * facing.axes)
                    .try_normalize()
                    .context("particle facing axis is zero or non-finite")?;
                let amount: f32 = random.random();
                let angle = facing.tilt.x * (1.0 - amount) + facing.tilt.y * amount;
                // The facing basis keeps the tilted up direction and turns about it toward the camera.
                let up = frame * (Quat::from_axis_angle(axis, angle) * Vec3::Y);
                Some(SpriteFacing {
                    basis: FacingBasis::Axis,
                    frame: Quat::from_rotation_arc(Vec3::Y, up),
                    angles: Vec3::ZERO,
                    rates: Vec3::ZERO,
                    track: None,
                })
            }
            None => sample_facing(
                &recipe.sprite.orientation,
                frame,
                Some(velocity),
                saved,
                recipient,
                birth_index,
                random,
            )?,
        };
        sprites.push(PreparedSprite {
            frames: base.frames.clone(),
            display: base.display,
            color: base.color,
            rotation_speed: base.rotation_speed,
            placement,
            origin: base.origin.clone(),
            track,
            facing,
            lead: None,
            particle: Some(ParticleBirth {
                motion: ParticleMotion {
                    velocity,
                    acceleration: frame * recipe.acceleration,
                    velocity_scale: recipe.velocity_scale,
                    response: recipe.response,
                    integrator: match &recipe.integrator {
                        // Anchor-axis paths turn into world paths with the captured frame.
                        ParticleIntegrator::AnchorPath(path) => ParticleIntegrator::Path(
                            path.iter().map(|point| frame * *point).collect(),
                        ),
                        integrator => integrator.clone(),
                    },
                    frame: 0,
                },
                field: recipe.field,
                apex: recipe
                    .apex_fade
                    .map(|ticks| ParticleApex { ticks, age: None }),
            }),
        });
    }
    Ok(sprites)
}

/// Collects asset-local source vertices once for the burst's distribution draws.
///
/// Shape assets supply their undeformed positions. Other assets supply render
/// vertices, so repeated triangle corners contribute repeated sampling weight.
/// Parts contribute in proportion to their vertex counts.
pub(super) fn source_vertices(
    asset: &MeshAssetId,
    bindings: &EffectBindings,
    meshes: &Assets<Mesh>,
) -> Result<Vec<Vec3>> {
    let parts = bindings
        .meshes
        .get(asset)
        .context("particle source mesh is absent")?;
    let mut vertices = Vec::new();
    for part in parts.iter() {
        if let Some(shape) = &part.shape {
            vertices.extend(shape.positions.iter().cloned());
        } else {
            let mesh = meshes
                .get(&part.mesh)
                .context("particle source geometry is absent")?;
            let Some(VertexAttributeValues::Float32x3(positions)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                bail!("particle source mesh requires three-component positions");
            };
            vertices.extend(positions.iter().map(|position| Vec3::from_array(*position)));
        }
    }
    ensure!(!vertices.is_empty(), "particle source mesh has no vertices");
    Ok(vertices)
}

/// Samples a vector using the coordinate space and units declared by its recipe field.
pub(super) fn sample_vector(
    spread: &VectorSpread,
    birth_index: u16,
    random: &mut SmallRng,
) -> Result<Vec3> {
    Ok(match spread {
        VectorSpread::TiltedAxis {
            axis,
            magnitude,
            spread,
        } => {
            let amount: f32 = random.random();
            let magnitude = magnitude.x * (1.0 - amount) + magnitude.y * amount;
            let angles = Vec3::new(random.random(), random.random(), random.random());
            let angles = (angles * 2.0 - Vec3::ONE) * spread;
            // Apply fixed-axis X, Y, Z rotations; quaternion composition acts right to left.
            Quat::from_euler(EulerRot::ZYX, angles.z, angles.y, angles.x)
                * axis.as_vec3()
                * magnitude
        }
        VectorSpread::HorizontalRing {
            radius,
            step,
            height,
        } => {
            let radius = radius + f32::from(birth_index) * step;
            ensure!(
                radius.is_finite() && radius >= 0.0,
                "effect particle ring radius is invalid"
            );
            let angle = random.random_range(0.0..TAU);
            Vec3::new(radius * angle.cos(), *height, radius * angle.sin())
        }
        VectorSpread::Fixed { value } => *value,
        VectorSpread::BoxRange { min, max } => {
            let amount = Vec3::new(random.random(), random.random(), random.random());
            // Weighted endpoints avoid subtracting extreme finite bounds before sampling.
            min * (Vec3::ONE - amount) + max * amount
        }
    })
}
