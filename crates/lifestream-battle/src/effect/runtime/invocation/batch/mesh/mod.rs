//! Binds mesh images and samples finite birth poses and motion.
//!
//! Mesh clips and fragment splits use recipient-local captured images with
//! global fallback. Replacement clones material templates while geometry and
//! shape handles remain with the definition's asset owner.
//! Sampled placement and ballistic motion become fixed clip poses at birth;
//! mesh presentation owns interpolation and retirement.

pub(super) mod clip;
pub(super) mod fragments;

use super::particle;
use crate::catalog::BATTLE_RATE;
use crate::effect::{
    capture::CaptureInputs,
    mesh::MeshPart,
    recipe::{
        MeshAssetId, MeshBirthPosition, MeshMotion, MeshSample, MeshScatter, MeshTexture,
        MotionFacing, ParticleResponse,
    },
    runtime::invocation::EffectBindings,
};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};
use std::sync::Arc;

/// Samples a source-local birth and applies scale, rotation and spin to its clip.
pub(super) fn scatter(
    recipe: &MeshScatter,
    samples: &mut [MeshSample],
    birth_index: u16,
    bindings: &EffectBindings,
    meshes: &Assets<Mesh>,
    random: &mut SmallRng,
) -> Result<Vec3> {
    let position = match &recipe.position {
        MeshBirthPosition::Anchor => Vec3::ZERO,
        MeshBirthPosition::Vertices {
            source,
            rotation,
            offset,
        } => {
            let vertices = particle::source_vertices(source, bindings, meshes)?;
            *rotation
                * *vertices
                    .get(random.random_range(0..vertices.len()))
                    .context("effect mesh scatter vertex is absent")?
                + *offset
        }
    };
    let amount: f32 = random.random();
    let scale = recipe.scale.x * (1.0 - amount) + recipe.scale.y * amount;
    let angles = particle::sample_vector(&recipe.rotation, birth_index, random)?;
    let rotation = Quat::from_euler(EulerRot::XYZ, angles.x, angles.y, angles.z);
    let spin = particle::sample_vector(&recipe.spin, birth_index, random)?;
    for (age, sample) in samples.iter_mut().enumerate() {
        // Angular rates use seconds; clips sample the battle's 15 Hz clock.
        let radians = spin * (age as f32 / BATTLE_RATE);
        let angle = radians.length();
        ensure!(angle.is_finite(), "effect mesh scatter spin is non-finite");
        let turn = match radians.try_normalize() {
            Some(axis) => Quat::from_axis_angle(axis, angle),
            None => Quat::IDENTITY,
        };
        sample.transform.rotation = rotation * turn * sample.transform.rotation;
        sample.transform.scale *= scale;
    }
    Ok(position)
}

/// Samples anchor-axis ballistic motion before coordinate-frame conversion.
///
/// Displacement precedes contact and acceleration. Contact clamps anchor-relative
/// Y and reflects downward velocity; `birth` is the scattered birth height above
/// the anchor, so a piece born above the plane falls to it. The clip's finite
/// clock owns retirement.
pub(super) fn ballistic(
    motion: &MeshMotion,
    samples: &mut [MeshSample],
    birth: f32,
    birth_index: u16,
    random: &mut SmallRng,
) -> Result<()> {
    let MeshMotion::Ballistic {
        velocity,
        acceleration,
        response,
        facing,
    } = motion
    else {
        return Ok(());
    };
    let mut position = Vec3::ZERO;
    let mut velocity = particle::sample_vector(velocity, birth_index, random)?;
    let heading = Vec3::new(velocity.x, 0.0, velocity.z).try_normalize();
    for sample in samples {
        sample.transform.translation += position;
        let direction = match facing {
            MotionFacing::Fixed => None,
            MotionFacing::Heading => heading,
            MotionFacing::Tangent => velocity.try_normalize(),
        };
        if let Some(direction) = direction {
            sample.transform.rotation =
                Quat::from_rotation_arc(Vec3::NEG_Z, direction) * sample.transform.rotation;
        }
        // Per-second rates convert to displacement and velocity change over 1/30 second.
        position += velocity / BATTLE_RATE;
        if let ParticleResponse::Plane {
            height,
            restitution,
        } = response
        {
            if birth + position.y < *height {
                position.y = *height - birth;
                if velocity.y < 0.0 {
                    velocity.y = -velocity.y * restitution;
                }
            }
        }
        velocity += acceleration / BATTLE_RATE;
        ensure!(
            position.is_finite() && velocity.is_finite(),
            "effect mesh ballistic motion is non-finite"
        );
    }
    Ok(())
}

/// Captures the requested image and returns material-bound geometry for a birth.
///
/// Captured slots must exist from an earlier fixed batch. Missing geometry or
/// image bindings return an error before entity submission.
pub(super) fn bind(
    asset: &MeshAssetId,
    texture: &MeshTexture,
    recipient: Option<usize>,
    owner: Entity,
    bindings: &EffectBindings,
    captures: &CaptureInputs,
) -> Result<Arc<[MeshPart]>> {
    let parts = bindings
        .meshes
        .get(asset)
        .context("effect mesh binding is absent")?
        .clone();
    let image = match texture {
        MeshTexture::Source => None,
        MeshTexture::Image(asset) => Some(
            bindings
                .textures
                .get(asset)
                .context("effect mesh image binding is absent")?
                .image
                .clone(),
        ),
        MeshTexture::Capture(slot) => Some(
            captures
                .resolve(owner, recipient, slot)?
                .texture
                .image
                .clone(),
        ),
    };
    let Some(image) = image else {
        return Ok(parts);
    };
    Ok(parts
        .iter()
        .map(|part| {
            let mut material = part.material.clone();
            material.set_texture(Some(image.clone()));
            MeshPart {
                mesh: part.mesh.clone(),
                material,
                shape: part.shape.clone(),
            }
        })
        .collect::<Vec<_>>()
        .into())
}
