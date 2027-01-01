//! Presents sampled sprite anchors in the current battle camera basis.
//!
//! Effect owners supply world attachments and camera-local offsets. Presentation
//! writes global transforms after hierarchy propagation, before culling.
//! Camera movement changes placement every rendered frame without changing age.

use super::{
    track::SpriteSamples, SpriteFacing, SpriteFrameVisibility, SpriteGrowth, SpriteSequence,
};
use crate::{
    camera::frame,
    catalog::BATTLE_RATE,
    effect::{
        mesh::ViewCover,
        particle::ParticlePosition,
        recipe::{RadialSample, TrackPlane},
    },
    turn::clock::TimerHolds,
};
use lifestream_render::layer::SceneLayer;

use crate::clock::BattleTime;

use bevy::{camera::visibility::RenderLayers, prelude::*};
use log::error;

/// Retains camera-relative placement throughout a sprite's lifetime.
///
/// Effect owners supply the placement; [`present`] consumes it every rendered
/// frame. Optional [`SpriteGrowth`] scales its dimensions between fixed samples.
/// [`ParticlePosition`] overrides the captured anchor with interpolated motion.
#[derive(Component, Clone)]
pub(crate) struct Billboard {
    /// Invocation-sampled position in Bevy battle world units.
    pub anchor: Vec3,
    /// Invocation-owned camera-local offset in Bevy world units; positive Z moves toward the viewer.
    pub offset: Vec3,
    /// Invocation-owned distance along the camera-to-anchor ray in Bevy world units.
    pub radial: f32,
    /// Invocation-owned rotation around quad-local Z in radians; camera-facing quads roll in the camera plane.
    pub roll: f32,
    /// Invocation-owned dimensionless quad-local X/Y scale, including mirroring.
    pub scale: Vec2,
}

/// Places a sprite controller's billboards at their camera-local offset from the rendered camera.
///
/// Effect application inserts it for view-anchored births; the billboard anchor and radial offset are unused.
#[derive(Component)]
pub(crate) struct ViewLocked {
    /// Scaling of the sprite about the view center, selected at birth.
    pub cover: Option<ViewCover>,
}

/// Holds the placement that a continued sprite moves from during its birth frame.
///
/// Effect application inserts it on the sequence controller of a keyed draw
/// that continues an earlier draw. [`present`] blends the camera-local offset,
/// radial offset, roll and scale from it to the birth placement while the
/// sequence shows display age zero. [`ParticlePosition`] carries the anchor.
#[derive(Component)]
pub(crate) struct SpriteLead(
    /// Placement of the predecessor's last shown battle frame.
    pub Billboard,
);

/// Presents billboards in [`PostUpdate`] after propagation and before visibility checks.
///
/// Captured world placement stays authoritative after hierarchy propagation.
/// An absent camera hides the current frame while fixed age continues.
/// [`SpriteFrameVisibility`] hides inactive material parts without stopping their sequence.
/// Particle positions, [`SpriteSamples`] and [`SpriteLead`] interpolate fixed endpoints; scene pause holds the current sample.
/// [`SpriteSequence`] supplies display age for quad-local angular motion in radians per second.
/// [`SpriteFacing`] resolves a birth-selected quad basis and Euler motion against the rendered camera.
/// [`TrackPlane::Upright`] track offsets use the horizontal camera-facing direction around the anchor.
/// [`RadialSample::Stretch`] scales a particle's view-depth offset from its birth position and hides it outside its depth range.
/// [`RadialSample::Depth`] moves the sprite along the camera's forward axis without the ray share.
/// [`RadialSample::ViewDepth`] moves the sprite along that axis to a fixed view depth.
/// Invalid animated properties log and retire their sequence controller.
pub(crate) fn present(
    mut commands: Commands,
    time: BattleTime,
    holds: Query<&TimerHolds>,
    sequences: Query<(
        &SpriteSequence,
        Option<&SpriteFacing>,
        Option<&ViewLocked>,
        Option<&SpriteLead>,
    )>,
    cameras: Query<
        (&Camera, &GlobalTransform, &RenderLayers),
        (With<Camera3d>, Without<Billboard>),
    >,
    mut sprites: Query<
        (
            &Billboard,
            Option<&SpriteGrowth>,
            Option<&SpriteFrameVisibility>,
            Option<&ParticlePosition>,
            Option<&SpriteSamples>,
            &ChildOf,
            &mut GlobalTransform,
            &mut Visibility,
        ),
        Without<Camera3d>,
    >,
) {
    let battle_layer = RenderLayers::layer(SceneLayer::Battle.id());
    let camera = cameras
        .iter()
        .find(|(camera, _, layers)| camera.is_active && layers.intersects(&battle_layer));
    for (billboard, growth, frame, particle, samples, parent, mut global, mut visibility) in
        &mut sprites
    {
        *visibility = Visibility::Hidden;
        if frame.is_some_and(|frame| !frame.visible) {
            continue;
        }
        let Some((view_camera, camera, _)) = camera else {
            continue;
        };
        let anchor = particle.map_or(billboard.anchor, |position| {
            if holds.get(position.root).is_ok_and(|holds| holds.paused) {
                position.current
            } else {
                position
                    .previous
                    .lerp(position.current, time.overstep_fraction())
            }
        });
        let camera_affine = camera.affine();
        let sequence_data = sequences.get(parent.parent()).ok();
        let sequence = sequence_data.map(|(sequence, ..)| sequence);
        let view_locked = sequence_data.and_then(|(_, _, locked, _)| locked);
        let root = sequence
            .map(|sequence| sequence.root)
            .or_else(|| samples.map(|samples| samples.root));
        let fraction = if root.is_some_and(|root| holds.get(root).is_ok_and(|holds| holds.paused)) {
            1.0
        } else {
            time.overstep_fraction()
        };
        let mut placement = billboard.clone();
        if let Some((_, _, _, Some(SpriteLead(lead)))) =
            sequence_data.filter(|(sequence, ..)| sequence.frame == 0)
        {
            placement.offset = lead.offset.lerp(billboard.offset, fraction);
            placement.radial = lead.radial * (1.0 - fraction) + billboard.radial * fraction;
            placement.roll = lead.roll * (1.0 - fraction) + billboard.roll * fraction;
            placement.scale = lead.scale.lerp(billboard.scale, fraction);
        }
        let mut scale = growth.map_or(placement.scale, |growth| {
            placement.scale
                * growth
                    .previous
                    .lerp(growth.current, time.overstep_fraction())
        });
        let mut offset = placement.offset;
        let mut roll = placement.roll;
        let speed = sequence.map_or(0.0, |sequence| sequence.rotation_speed);
        // Interpolates the 15 Hz display age between fixed updates.
        let age = sequence.map_or(0.0, |sequence| {
            sequence.frame.saturating_sub(1) as f32 * (1.0 - fraction)
                + sequence.frame as f32 * fraction
        });
        if sequence.is_some() {
            // Convert the display age to seconds before angular motion.
            roll += speed * (age / BATTLE_RATE);
        }
        let mut upright = Vec3::ZERO;
        if let Some(samples) = samples {
            let path = samples
                .previous
                .offset
                .lerp(samples.current.offset, fraction)
                .extend(0.0);
            match samples.plane {
                TrackPlane::Camera => offset += path,
                TrackPlane::Upright => upright = path,
            }
            scale *= samples.previous.scale.lerp(samples.current.scale, fraction);
            roll += samples.previous.roll * (1.0 - fraction) + samples.current.roll * fraction;
        }
        let camera_determinant = camera_affine.matrix3.determinant();
        if !camera_affine.is_finite()
            || !camera_determinant.is_finite()
            || camera_determinant.abs() <= f32::EPSILON
            || !anchor.is_finite()
            || !offset.is_finite()
            || !placement.radial.is_finite()
            || !roll.is_finite()
            || !scale.is_finite()
        {
            if samples.is_some() || speed != 0.0 {
                error!("Battle sprite track aborted: presentation inputs are invalid");
                commands.entity(parent.parent()).despawn();
            }
            continue;
        }
        if scale.abs().cmple(Vec2::splat(f32::EPSILON)).any() {
            continue;
        }
        let lengths = Vec3::new(
            camera_affine.matrix3.x_axis.length_squared(),
            camera_affine.matrix3.y_axis.length_squared(),
            camera_affine.matrix3.z_axis.length_squared(),
        );
        if !lengths.is_finite() || lengths.cmple(Vec3::ZERO).any() {
            continue;
        }
        let Some(ray) = (anchor - camera.translation()).try_normalize() else {
            continue;
        };
        let camera_rotation = camera.compute_transform().rotation;
        let rotation_length = camera_rotation.length_squared();
        if !rotation_length.is_finite() || rotation_length <= f32::EPSILON {
            continue;
        }
        let camera_rotation = camera_rotation.normalize();
        let camera_depth = (anchor - camera.translation()).dot(camera_rotation * Vec3::NEG_Z);
        let mut radial = placement.radial;
        let mut forward = 0.0;
        let mut depth = 0.0;
        let mut stretch = 0.0;
        if let Some(samples) = samples {
            // Each sample resolves to a distance along the ray, a distance along the
            // camera's forward axis scaled by the ray's forward share, an unscaled
            // forward distance and an added share of the birth depth offset.
            let resolve = |sample: &RadialSample| match sample {
                RadialSample::Offset { distance } => (*distance, 0.0, 0.0, 0.0),
                RadialSample::CameraDepth { depth, factor } => {
                    ((depth - camera_depth) * factor, 0.0, 0.0, 0.0)
                }
                RadialSample::Forward { distance } => (0.0, *distance, 0.0, 0.0),
                RadialSample::Depth { distance } => (0.0, 0.0, *distance, 0.0),
                RadialSample::ViewDepth { depth } => (0.0, 0.0, depth - camera_depth, 0.0),
                RadialSample::Stretch { factor, .. } => (0.0, 0.0, 0.0, factor - 1.0),
            };
            let (previous_ray, previous_forward, previous_depth, previous_stretch) =
                resolve(&samples.previous.radial);
            let (current_ray, current_forward, current_depth, current_stretch) =
                resolve(&samples.current.radial);
            radial += previous_ray * (1.0 - fraction) + current_ray * fraction;
            forward = previous_forward * (1.0 - fraction) + current_forward * fraction;
            depth = previous_depth * (1.0 - fraction) + current_depth * fraction;
            stretch = previous_stretch * (1.0 - fraction) + current_stretch * fraction;
        }
        if !radial.is_finite() || !forward.is_finite() || !depth.is_finite() {
            if samples.is_some() || speed != 0.0 {
                error!("Battle sprite track aborted: radial displacement is non-finite");
                commands.entity(parent.parent()).despawn();
            }
            continue;
        }
        let basis = match sequence_data.and_then(|(_, facing, ..)| facing) {
            Some(facing) => match facing.rotation(camera_rotation, age) {
                Ok(rotation) => rotation,
                Err(failure) => {
                    error!("Battle sprite facing aborted: {failure:#}");
                    commands.entity(parent.parent()).despawn();
                    continue;
                }
            },
            None => camera_rotation,
        };
        let mut translation = if let Some(locked) = view_locked {
            if let Some(ViewCover::Widen) = locked.cover {
                let width = frame::visible_ratio(view_camera).x.max(1.0);
                offset.x *= width;
                scale.x *= width;
            } else if let Some(ViewCover::Zoom) = locked.cover {
                // The visible area is `ratio * (320, 240)` and adds rows only below
                // the view, which centers on row 120, as for covering meshes.
                // Zooming the camera-local X and Y and the size zooms the image
                // about the view center.
                let ratio = frame::visible_ratio(view_camera);
                let zoom = ratio.x.max(2.0 * ratio.y - 1.0).max(1.0);
                offset = Vec3::new(offset.x * zoom, offset.y * zoom, offset.z);
                scale *= zoom;
            }
            camera.translation() + camera_rotation * offset
        } else {
            // The forward share of the unit ray scales the forward displacement.
            let share = ray.dot(camera_rotation * Vec3::NEG_Z);
            // The stretch scales the view-depth offset from the birth position.
            let depth_offset = (anchor - billboard.anchor).dot(camera_rotation * Vec3::NEG_Z);
            anchor
                + ray * radial
                + camera_rotation
                    * (offset + Vec3::NEG_Z * (forward * share + depth + stretch * depth_offset))
        };
        if let Some(RadialSample::Stretch { far, .. }) =
            samples.map(|samples| &samples.current.radial)
        {
            let depth = (translation - camera.translation()).dot(camera_rotation * Vec3::NEG_Z);
            if !(depth > 0.0 && depth < *far) {
                continue;
            }
        }
        if samples.is_some_and(|samples| samples.plane == TrackPlane::Upright) {
            // The upright plane faces the camera position around the anchor; world Y stays up.
            let Some(toward) = Vec3::new(
                camera.translation().x - anchor.x,
                0.0,
                camera.translation().z - anchor.z,
            )
            .try_normalize() else {
                continue;
            };
            let right = Vec3::new(toward.z, 0.0, -toward.x);
            translation += right * upright.x + Vec3::Y * upright.y;
        }
        let world = GlobalTransform::from(Transform {
            translation,
            rotation: basis * Quat::from_rotation_z(roll),
            scale: scale.extend(1.0),
        });
        if !world.affine().is_finite() || !world.affine().matrix3.determinant().is_finite() {
            if samples.is_some() || speed != 0.0 {
                error!("Battle sprite track aborted: presentation pose is non-finite");
                commands.entity(parent.parent()).despawn();
            }
            continue;
        }
        // Culling reads world transforms after this system; publish the current camera basis immediately.
        *global = world;
        *visibility = Visibility::Inherited;
    }
}
