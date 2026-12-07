//! Places live particle quads in the terrain camera's display space.
//!
//! Scene effect state owns positions and descriptor time. This pass changes only
//! mesh samples, materials, and transforms after the camera view is published.
//! A billboard mesh is rewritten only when its size, atlas rectangle, color or
//! plane changes; a ground mesh is rewritten on every frame.
//!
//! The original draws every vertex of a particle quad at the view depth of its
//! nearest corner (`world_submit_particle_quad`, `0075c283`). Ground quads
//! therefore draw over terrain that lies a little above them: the Warship wake
//! is emitted 15 units below the sea surface and still shows over the water.
//! This pass moves each ground-quad corner along its own view ray to that
//! depth, so the quad keeps its screen position and lies at one flat depth; no
//! part of it comes nearer than its nearest corner, so it cannot cut into a
//! model in front of that corner.

use super::{EffectAssets, EffectBinding, ParticleGeometry};
use crate::effects::{EffectPlane, WorldEffects};
use crate::{
    coordinates::{self, NearbyImage},
    model::presentation::CameraBinding,
    render::TerrainScene,
};
use lifestream_render::model::UnlitMaterial;

use bevy::prelude::*;
use log::error;

/// Samples the active frame and presents particle meshes.
pub(crate) fn present(
    effects: Res<WorldEffects>,
    terrain: Res<TerrainScene>,
    assets: Res<EffectAssets>,
    cameras: Query<(&CameraBinding, &Transform), Without<EffectBinding>>,
    mut particles: Query<(
        &mut EffectBinding,
        &Mesh3d,
        &mut MeshMaterial3d<UnlitMaterial>,
        &mut Transform,
        &mut Visibility,
    )>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    for (mut binding, mesh, mut material, mut transform, mut visibility) in &mut particles {
        let Some(particle) = effects
            .particles
            .iter()
            .find(|particle| particle.id == binding.id)
        else {
            continue;
        };
        visibility.set_if_neq(if particle.visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        let frame = particle.display_frame;
        let Some(selected) = assets
            .materials
            .get(usize::from(&frame.palette))
            .and_then(|row| row.for_blend(&frame.blend))
        else {
            error!("effect palette material is missing");
            return;
        };
        if material.0 != selected {
            material.0 = selected;
        }
        let delta = coordinates::displacement(
            &terrain.view.focus,
            &particle.display_position,
            NearbyImage::Display,
        );
        transform.translation = terrain.view.vertex(Vec3::new(
            delta.x,
            particle.display_position.y - terrain.view.focus.y,
            delta.y,
        ));
        transform.rotation = if particle.definition.plane == EffectPlane::Ground {
            Quat::from_rotation_y(particle.heading)
                * Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)
        } else {
            cameras
                .iter()
                .next()
                .map_or(Quat::IDENTITY, |(_, camera)| camera.rotation)
        };
        transform.scale = Vec3::ONE;
        let [width, height] = particle.display_size;
        let mut corners = [
            Vec3::new(-width, -height, 0.0),
            Vec3::new(width, -height, 0.0),
            Vec3::new(width, height, 0.0),
            Vec3::new(-width, height, 0.0),
        ];
        let flattened = particle.definition.plane == EffectPlane::Ground
            && cameras.iter().next().is_some_and(|(_, camera)| {
                let eye = camera.translation;
                let forward = camera.forward();
                let depth = |point: Vec3| (point - eye).dot(*forward);
                let world =
                    corners.map(|corner| transform.translation + transform.rotation * corner);
                let nearest = world
                    .iter()
                    .map(|corner| depth(*corner))
                    .fold(f32::INFINITY, f32::min);
                let center = depth(transform.translation);
                if nearest <= 0.0
                    || center <= 0.0
                    || world.iter().any(|corner| depth(*corner) <= 0.0)
                {
                    return false;
                }
                let origin = eye + (transform.translation - eye) * (nearest / center);
                let inverse = transform.rotation.inverse();
                for (local, corner) in corners.iter_mut().zip(world) {
                    let placed = eye + (corner - eye) * (nearest / depth(corner));
                    *local = inverse * (placed - origin);
                }
                transform.translation = origin;
                true
            });
        let geometry = ParticleGeometry {
            size: particle.display_size,
            uv: frame.uv,
            color: particle.display_color,
            ground: particle.definition.plane == EffectPlane::Ground,
        };
        // Mutable mesh access re-uploads the mesh, so unchanged geometry skips it.
        // Flattened ground corners follow the camera, so they are written every frame.
        if !flattened && binding.written.as_ref() == Some(&geometry) {
            continue;
        }
        let Some(mut mesh) = meshes.get_mut(&mesh.0) else {
            error!("effect particle mesh asset is missing");
            return;
        };
        let [a, b, c, d] = corners.map(|corner| corner.to_array());
        let positions = [a, b, c, a, c, d];
        let [u0, v0, u1, v1] = geometry.uv.map(f32::from);
        let [u0, v0, u1, v1] = [
            u0 * assets.uv_scale.x,
            v0 * assets.uv_scale.y,
            u1 * assets.uv_scale.x,
            v1 * assets.uv_scale.y,
        ];
        // Ground atlas art faces opposite the model's forward axis.
        let uv = if geometry.ground {
            [[u1, v0], [u0, v0], [u0, v1], [u1, v0], [u0, v1], [u1, v1]]
        } else {
            [[u0, v1], [u1, v1], [u1, v0], [u0, v1], [u1, v0], [u0, v0]]
        };
        let [red, green, blue, alpha] = geometry
            .color
            .map(|value| (f32::from(value) / 128.0).min(1.0));
        // The color bytes are display values with `0x80` as full intensity.
        // The unlit shader reads vertex colors as linear values, so the RGB
        // converts from display to linear here.
        let color = Color::srgba(red, green, blue, alpha).to_linear();
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions.to_vec());
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv.to_vec());
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![color.to_f32_array(); 6]);
        // Flattened positions depend on the camera, so they never satisfy the cache.
        binding.written = (!flattened).then_some(geometry);
    }
}
