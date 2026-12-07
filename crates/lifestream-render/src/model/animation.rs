//! Converts [`A`] poses into render-rate animation curves.
//!
//! Scene controllers own playback clocks, completion, and clip selection. This
//! module owns coordinate conversion, target identities, and endpoint sampling.
//! Translation maps native animation axes to `(x, y, -z)` in model-local units;
//! rotations reverse native Y and Z before scene-owned orientation correction.

use anyhow::{anyhow, ensure, Context as ContextExt, Result};
use bevy::{
    animation::{animated_field, AnimatedBy, AnimationTargetId},
    prelude::*,
};
use lifestream_formats::{A, MODEL_FPS};
use log::warn;
use std::iter;

/// Selects how the authored pose sequence ends.
pub enum ClipEnd {
    /// Ends at the last authored pose; static clips last one source frame.
    Authored,
    /// Adds the first pose after the last for interpolation across a loop seam.
    LoopClosure,
}

/// Identifies a root or source joint within a model's animation namespace.
pub fn target(namespace: &str, joint: Option<usize>) -> AnimationTargetId {
    let name = match joint {
        Some(index) => format!("{namespace}_{index}"),
        None => format!("{namespace}_joint_animation_root"),
    };
    AnimationTargetId::from_name(&Name::new(name))
}

/// Binds a model's root and indexed bones to its animation player.
pub fn bind(
    commands: &mut Commands,
    namespace: &str,
    player: Entity,
    root: Entity,
    joints: impl IntoIterator<Item = (usize, Entity)>,
) {
    commands
        .entity(root)
        .insert((target(namespace, None), AnimatedBy(player)));
    for (index, entity) in joints {
        commands
            .entity(entity)
            .insert((target(namespace, Some(index)), AnimatedBy(player)));
    }
}

/// Converts Euler degrees to model-local rotation, using YXZ for invalid source orders.
fn rotation(order: [u8; 3], a: f32, b: f32, c: f32) -> Quat {
    let x = a.to_radians();
    // Subtraction from 360 preserves the established field pose rounding.
    let y = (360.0 - b).to_radians();
    let z = (360.0 - c).to_radians();
    match order {
        [0, 1, 2] => Quat::from_euler(EulerRot::XYZ, x, y, z),
        [0, 2, 1] => Quat::from_euler(EulerRot::XZY, x, z, y),
        [1, 0, 2] => Quat::from_euler(EulerRot::YXZ, y, x, z),
        [1, 2, 0] => Quat::from_euler(EulerRot::YZX, y, z, x),
        [2, 0, 1] => Quat::from_euler(EulerRot::ZXY, z, x, y),
        [2, 1, 0] => Quat::from_euler(EulerRot::ZYX, z, y, x),
        _ => {
            warn!("Invalid rotation order: {:?}. Using YXZ instead.", order);
            Quat::from_euler(EulerRot::YXZ, y, x, z)
        }
    }
}

/// Builds curves in seconds with scaled root translation and authored joint rotations.
///
/// Clips may address more or fewer joints than an instance; unmatched targets do
/// not animate a bone. Invalid axis orders retain the field loader's YXZ fallback.
pub fn convert(source: &A, scale: f32, namespace: &str, end: ClipEnd) -> Result<AnimationClip> {
    let first = source.frames.first().context("empty model animation")?;
    let mut frames: Vec<_> = source.frames.iter().collect();
    if frames.len() == 1 || matches!(end, ClipEnd::LoopClosure) {
        frames.push(first);
    }
    let mut translations = Vec::with_capacity(frames.len());
    for (index, frame) in frames.iter().enumerate() {
        let p = &frame.root_joint_translation;
        let position = Vec3::new(p.x, p.y, -p.z) * scale;
        ensure!(position.is_finite(), "non-finite scaled root translation");
        translations.push((index as f32 / MODEL_FPS, position));
    }
    let translation = UnevenSampleAutoCurve::new(translations)
        .map_err(|error| anyhow!("root translation curve: {error:?}"))?;
    let mut clip = AnimationClip::default();
    clip.add_curve_to_target(
        target(namespace, None),
        AnimatableCurve::new(animated_field!(Transform::translation), translation),
    );
    for joint in iter::once(None).chain((0..source.joint_count as usize).map(Some)) {
        let mut samples = Vec::with_capacity(frames.len());
        for (index, frame) in frames.iter().enumerate() {
            let r = match joint {
                None => &frame.root_joint_rotation,
                Some(index) => frame
                    .joint_rotations
                    .get(index)
                    .context("missing animated joint")?,
            };
            ensure!(
                [r.a, r.b, r.c].iter().all(|v| v.is_finite()),
                "non-finite joint rotation"
            );
            samples.push((
                index as f32 / MODEL_FPS,
                rotation(source.rotation_order, r.a, r.b, r.c),
            ));
        }
        let curve = UnevenSampleAutoCurve::new(samples)
            .map_err(|error| anyhow!("joint rotation curve: {error:?}"))?;
        clip.add_curve_to_target(
            target(namespace, joint),
            AnimatableCurve::new(animated_field!(Transform::rotation), curve),
        );
    }
    Ok(clip)
}
