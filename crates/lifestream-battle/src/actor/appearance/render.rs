//! Publishes interpolated actor tint to instance-owned materials.
//!
//! Fixed workers, status sampling and effect fade leases supply tint samples.
//! Render presentation mixes source vertex RGB toward the sampled tint before
//! texture modulation, preserving alpha. A live fade lease replaces the worker
//! and status tints until it ends.
//! Body and selected weapon materials follow the actor's current presentation,
//! including the texture offset from render substreams.

use super::{
    fade::{self, TintFadeLease},
    status::StatusTint,
    ActorTint, AdditiveRestore, TintPass,
};
use crate::{
    actor::{assets::ActorMaterials, substream::TextureScroll},
    turn::clock::TimerHolds,
};
use lifestream_render::model::{update_model_uniform, ModelMaterial};

use crate::clock::BattleTime;

use bevy::prelude::*;

/// Updates actor material tint in [`Update`] after fixed presentation mutations.
///
/// Tint uses normalized display RGB and an interpolation weight from zero through
/// one. Actor-owned handles prevent changes from affecting other model instances.
/// Appearance-worker tint blends over the status pulse before texture
/// modulation. The strongest live effect fade replaces both, including at
/// weight zero; its samples hold while the scene pauses.
pub(crate) fn present(
    time: BattleTime,
    roots: Query<&TimerHolds>,
    fades: Query<&TintFadeLease>,
    statuses: Query<&StatusTint>,
    mut actors: Query<(
        Entity,
        &ActorTint,
        &ActorMaterials,
        Option<&StatusTint>,
        Option<&TextureScroll>,
        Option<&mut AdditiveRestore>,
    )>,
    mut materials: ResMut<Assets<ModelMaterial>>,
) {
    let leases = fade::strongest(time.overstep_fraction(), &roots, &fades, &statuses);
    for (entity, tint, handles, status, scroll, restore) in &mut actors {
        let worker = tint.previous.lerp(tint.current, time.overstep_fraction());
        let pulse = status.map_or(Vec4::ZERO, |status| {
            status
                .previous
                .lerp(status.current, time.overstep_fraction())
        });
        if !worker.is_finite() || !pulse.is_finite() {
            continue;
        }
        let worker = worker.clamp(Vec4::ZERO, Vec4::ONE);
        let pulse = pulse.clamp(Vec4::ZERO, Vec4::ONE);
        let pulse_weight = pulse.w * (1.0 - worker.w);
        let weight = worker.w + pulse_weight;
        // Combining the two RGB blends preserves the shader's vertex-alpha handling.
        let sample = if weight > 0.0 {
            ((worker.truncate() * worker.w + pulse.truncate() * pulse_weight) / weight)
                .extend(weight)
        } else {
            Vec4::ZERO
        };
        // A live effect fade clears the worker and status tints until its lease ends.
        let sample = match leases.get(&entity) {
            Some((color, weight)) => color.extend(*weight),
            None => sample,
        };
        // A fade draws the tinted body additively, so it turns see-through and fades with its color.
        let fading = tint.pass == TintPass::Fade;
        if let Some(mut restore) = restore {
            if fading && restore.saved.is_none() {
                restore.saved = Some(
                    handles
                        .parts
                        .iter()
                        .map(|handle| {
                            materials
                                .get(handle)
                                .map_or((AlphaMode::Opaque, 1.0), |material| {
                                    (material.alpha_mode, material.alpha())
                                })
                        })
                        .collect(),
                );
            }
            if fading {
                for handle in &handles.parts {
                    if let Some(mut material) = materials.get_mut(handle) {
                        if !matches!(material.alpha_mode, AlphaMode::Add) {
                            material.set_alpha_mode(AlphaMode::Add);
                        }
                        if material.alpha() != 1.0 {
                            material.set_alpha(1.0);
                        }
                    }
                }
            } else if let Some(saved) = restore.saved.take() {
                // Blended parts return to their own constant alpha, 0x80 for half blending.
                for (handle, (mode, alpha)) in handles.parts.iter().zip(saved) {
                    if let Some(mut material) = materials.get_mut(handle) {
                        material.set_alpha_mode(mode);
                        material.set_alpha(alpha);
                    }
                }
            }
        }
        let display_mix = sample.clamp(Vec4::ZERO, Vec4::ONE);
        let texture_offset = scroll.map_or(Vec2::ZERO, |scroll| scroll.offset);
        for handle in &handles.parts {
            update_model_uniform(&mut materials, handle, |uniform| {
                uniform.display_mix = display_mix;
                uniform.texture_offset = texture_offset;
            });
        }
    }
}
