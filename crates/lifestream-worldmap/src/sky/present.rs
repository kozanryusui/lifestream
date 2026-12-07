//! Projects sky colors and camera angles into scene-owned logical geometry.
//!
//! Fixed ticks advance the cloud phase. PostUpdate moves the repeated quads
//! and changes gradient vertex colors without mutating gameplay state.
//!
//! # Interpolation
//!
//! The original updates the integer cloud phase once per 30 Hz world tick from
//! the 12-bit camera yaw, so slow turns move the clouds in whole-texel steps on
//! some ticks only. [`tick`] keeps that phase and its rounding remainder.
//! [`present`] samples the camera at the rendered frame's position between
//! ticks, like the terrain camera, and adds the remainder to the phase:
//!
//! `phase = cloud_u - (yaw - last_yaw) * texels_per_radian`
//!
//! The clouds then follow the interpolated yaw without steps. At a tick the
//! presented phase differs from `cloud_u` by the carried remainder, which is
//! less than one texel. The horizon and Meteor use the same interpolated camera.
//!
//! # Flight
//!
//! The horizon projects with the flight focal length and the cloud placement
//! and scroll rate use the flight curvature cutoff, both blended by the flight
//! transition. The camera bank turns the gradient about its center on the
//! horizon line and the clouds and Meteor about logical point `(160, 40)`, Y
//! down.

use super::{SkyCloudTile, SkyGradient, SkyMeteor, SkyState};
use crate::{
    angle,
    environment::Environment,
    render::{
        WorldProjection, WORLD_CURVATURE_CUTOFF, WORLD_FLIGHT_CURVATURE_REDUCTION,
        WORLD_FLIGHT_FOCAL_REDUCTION, WORLD_FOCAL_LENGTH,
    },
    session::WorldSimulation,
};
use lifestream_ui::camera::UI_HEIGHT;

use bevy::{camera::CameraProjection, mesh::VertexAttributeValues, prelude::*};
use std::f32::consts::TAU;

/// Logical Y-up pivot of the banked clouds and Meteor: native screen point `(160, 40)`.
const CLOUD_PIVOT: Vec2 = Vec2::new(160.0, UI_HEIGHT - 40.0);

/// Returns the curvature cutoff in quarter-world-distance units for a flight blend from 0 to 1.
///
/// Native `5000 - (b * 2500 >> 8)` with the blend `b` in 0..=256.
fn cloud_cutoff(flight_blend: f32) -> i32 {
    let blend = (flight_blend * 256.0).round() as i32;
    WORLD_CURVATURE_CUTOFF as i32 - ((blend * WORLD_FLIGHT_CURVATURE_REDUCTION as i32) >> 8)
}

/// Returns the cloud texel movement per radian of camera yaw for a cutoff.
fn cloud_texels_per_radian(cutoff: i32) -> f32 {
    cutoff as f32 * 4096.0 / (10000.0 * TAU)
}

/// Advances the cloud texture phase from the signed wrapped camera yaw change.
pub(crate) fn tick(simulation: Res<WorldSimulation>, mut sky: ResMut<SkyState>) {
    if !simulation.running() {
        return;
    }
    let texels_per_radian =
        cloud_texels_per_radian(cloud_cutoff(simulation.camera.current.flight_blend));
    let delta = angle::delta(sky.last_yaw, simulation.camera.current.yaw);
    let scroll = (delta * texels_per_radian).trunc() as i32;
    sky.cloud_u = (sky.cloud_u - scroll).rem_euclid(256);
    sky.last_yaw = (sky.last_yaw + scroll as f32 / texels_per_radian).rem_euclid(TAU);
}

/// Updates the gradient and camera-relative artwork before rendering.
///
/// Runs in [`PostUpdate`] each rendered frame. It reads the latest fixed sky
/// state and the camera interpolated by the fixed clock's overstep, and writes
/// only sky geometry.
pub(crate) fn present(
    fixed: Res<Time<Fixed>>,
    simulation: Res<WorldSimulation>,
    environment: Res<Environment>,
    sky: Res<SkyState>,
    mut gradients: Query<
        (&SkyGradient, &Mesh2d, &mut Transform),
        (Without<SkyCloudTile>, Without<SkyMeteor>),
    >,
    mut clouds: Query<
        (&SkyCloudTile, &mut Transform, &mut Visibility),
        (Without<SkyGradient>, Without<SkyMeteor>),
    >,
    mut meteors: Query<
        (&SkyMeteor, &mut Transform, &mut Visibility),
        (Without<SkyGradient>, Without<SkyCloudTile>),
    >,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    // Paused and inactive scenes hold the latest tick, matching the terrain camera.
    let fraction = if !simulation.running() {
        1.0
    } else {
        fixed.overstep_fraction()
    };
    let previous = &simulation.camera.previous;
    let current = &simulation.camera.current;
    let yaw = (previous.yaw + angle::delta(previous.yaw, current.yaw) * fraction).rem_euclid(TAU);
    let offset = previous
        .projection_offset
        .lerp(current.projection_offset, fraction);
    let focus_height = simulation
        .controlled
        .as_ref()
        .and_then(|identity| simulation.actors.get(identity))
        .map_or(0.0, |actor| {
            actor.previous_position.y.lerp(actor.position.y, fraction)
        });
    let flight_blend = previous.flight_blend.lerp(current.flight_blend, fraction);
    let bank = previous.bank.lerp(current.bank, fraction);
    let cutoff = cloud_cutoff(flight_blend);
    let texels_per_radian = cloud_texels_per_radian(cutoff);
    let camera = simulation.camera.view(fraction, focus_height);
    let projection = WorldProjection::new(
        WORLD_FOCAL_LENGTH - flight_blend * WORLD_FLIGHT_FOCAL_REDUCTION,
        Vec2::new(0.0, offset) + simulation.camera.shake,
    );
    // The native reference lies at sea level 16384 units ahead of the focus;
    // Bevy projects from a focus-relative Y-up camera before logical Y
    // conversion, so sea level sits at `-focus_height`.
    let reference = Quat::from_rotation_y(-yaw) * Vec3::new(0.0, -focus_height, -16384.0);
    let clip =
        projection.get_clip_from_view() * camera.to_matrix().inverse() * reference.extend(1.0);
    let horizon = if clip.w > 0.0 && clip.is_finite() {
        (1.0 - clip.y / clip.w) * 120.0 + 26.0
    } else {
        120.0
    };
    // The native bank rotates Y-down screen points by `bank`, which is a
    // rotation by `-bank` in the Y-up sky space.
    let rotation = Quat::from_rotation_z(-bank);
    let place = |transform: &mut Transform, center: Vec2, pivot: Vec2| {
        let turned = pivot + (rotation * (center - pivot).extend(0.0)).truncate();
        transform.translation.x = turned.x;
        transform.translation.y = turned.y;
        transform.rotation = rotation;
    };
    let [upper, lower] = environment.sky;
    let color = |rgb: [u8; 3]| {
        [
            f32::from(rgb[0]) / 255.0,
            f32::from(rgb[1]) / 255.0,
            f32::from(rgb[2]) / 255.0,
            1.0,
        ]
    };
    let colors = vec![color(lower), color(lower), color(upper), color(upper)];
    for (_, handle, mut transform) in &mut gradients {
        // Mutable mesh access re-uploads the mesh, so unchanged sky colors skip it.
        let current = meshes
            .get(&handle.0)
            .and_then(|mesh| mesh.attribute(Mesh::ATTRIBUTE_COLOR));
        let unchanged =
            matches!(current, Some(VertexAttributeValues::Float32x4(values)) if *values == colors);
        if !unchanged {
            if let Some(mut mesh) = meshes.get_mut(&handle.0) {
                mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors.clone());
            }
        }
        // Native local Y spans -24-horizon..0 around the horizon anchor.
        transform.scale.y = horizon + 24.0;
        place(
            &mut transform,
            Vec2::new(160.0, UI_HEIGHT - (horizon - 24.0) / 2.0),
            Vec2::new(160.0, UI_HEIGHT - horizon),
        );
    }
    let cloud_bottom = horizon - 44.0 - (cutoff >> 8) as f32;
    // At cloud_u=0 the source starts at U=192 on the viewport's left edge.
    // Increasing camera yaw lowers cloud_u, moving the artwork left. The yaw
    // not yet consumed by the tick adds its fractional texels.
    let cloud_u = sky.cloud_u as f32 - angle::delta(sky.last_yaw, yaw) * texels_per_radian;
    let phase = (192.0 - cloud_u).rem_euclid(256.0);
    for (binding, mut transform, mut visibility) in &mut clouds {
        // The clouds and Meteor draw 40 logical rows below their local Y.
        let left = f32::from(binding.tile) * 256.0 - phase;
        place(
            &mut transform,
            Vec2::new(left + 128.0, UI_HEIGHT - (cloud_bottom + 40.0 - 32.0)),
            CLOUD_PIVOT,
        );
        *visibility = Visibility::Inherited;
    }
    let signed_yaw = angle::delta(0.0, yaw);
    for (_, mut transform, mut visibility) in &mut meteors {
        // Meteor moves by `(cutoff - 500) * yaw / 10000` with the 12-bit yaw.
        let meteor_pixels_per_radian = (cutoff - 500) as f32 * 4096.0 / (10000.0 * TAU);
        place(
            &mut transform,
            Vec2::new(
                160.0 - signed_yaw * meteor_pixels_per_radian,
                UI_HEIGHT - (cloud_bottom + 40.0 - 80.0),
            ),
            CLOUD_PIVOT,
        );
        *visibility = if environment.meteor {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
}
