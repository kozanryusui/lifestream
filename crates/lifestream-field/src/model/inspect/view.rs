//! Frames a selected field model while retaining its field camera orientation.
//!
//! Bounds are measured from animated rigid parts after transform propagation.
//! Other model meshes are hidden without changing their material or skeleton.

use super::super::{
    animation::FieldModelAnimationList, lighting::FieldModelLightMesh, FieldModel,
    FieldModelMeshEntities, FieldModelUnpresented,
};
use crate::camera::FieldCamera;
use anyhow::{bail, ensure, Context as ContextExt, Result};
use bevy::{
    asset::RenderAssetUsages,
    camera::RenderTarget,
    core_pipeline::tonemapping::Tonemapping,
    mesh::VertexAttributeValues,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages},
};
use lifestream_render::layer::display_compositing;
use std::collections::HashSet;

/// Freezes the requested clip and frames its animated bounds in a 640-square target.
///
/// `yaw` turns the field camera's view direction about its own up axis in degrees.
pub(super) fn prepare(
    app: &mut App,
    model: usize,
    animation: usize,
    frame: f32,
    yaw: f32,
) -> Result<Handle<Image>> {
    let selected = {
        let world = app.world_mut();
        let mut query = world.query::<(
            &FieldModel,
            &FieldModelAnimationList,
            &FieldModelMeshEntities,
            &mut AnimationPlayer,
        )>();
        let (_, clips, meshes, mut player) = query
            .iter_mut(world)
            .find(|(source, _, _, _)| source.id == model)
            .context("missing selected model")?;
        let node = clips
            .animation_indices
            .get(animation)
            .context("missing selected clip")?;
        player.play(*node).pause().seek_to(frame / 30.0);
        meshes.meshes.iter().cloned().collect::<HashSet<_>>()
    };
    // Asset events must reach the animation graph before measuring the frozen pose.
    for _ in 0..5 {
        app.update();
    }
    let world = app.world_mut();
    let mut minimum = Vec3::splat(f32::INFINITY);
    let mut maximum = Vec3::splat(f32::NEG_INFINITY);
    let mut query = world.query::<(Entity, &FieldModelLightMesh)>();
    for (entity, part) in query.iter(world) {
        if !selected.contains(&entity) {
            continue;
        }
        let transform = world
            .get::<GlobalTransform>(part.joint)
            .context("missing joint transform")?;
        let mesh = world
            .resource::<Assets<Mesh>>()
            .get(&part.mesh)
            .context("missing part mesh")?;
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            bail!("missing model positions");
        };
        for position in positions {
            let point = transform.transform_point(Vec3::from_array(*position));
            minimum = minimum.min(point);
            maximum = maximum.max(point);
        }
    }
    // The inspector freezes a pose without the fixed frame that shows new models.
    let mut roots = world.query_filtered::<&mut Visibility, With<FieldModelUnpresented>>();
    for mut visibility in roots.iter_mut(world) {
        *visibility = Visibility::Inherited;
    }
    let mut query = world.query_filtered::<(Entity, &mut Visibility), With<FieldModelLightMesh>>();
    for (entity, mut visibility) in query.iter_mut(world) {
        *visibility = if selected.contains(&entity) {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
    ensure!(
        minimum.is_finite() && maximum.is_finite(),
        "model has no rendered bounds"
    );
    let radius = (maximum - minimum).length() * 0.5;
    ensure!(radius > 0.0, "model has empty bounds");
    let center = (minimum + maximum) * 0.5;
    let mut camera = world.resource::<FieldCamera>().current_position.transform;
    // The field camera's up axis stands for the model's vertical axis.
    let up = camera.up();
    camera.rotate_axis(up, yaw.to_radians());
    camera.translation = center - camera.forward() * radius * 3.0;
    let mut image = Image::new_uninit(
        Extent3d {
            width: 640,
            height: 640,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_descriptor.usage |= TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC;
    let target = world.resource_mut::<Assets<Image>>().add(image);
    world.spawn((
        Camera3d::default(),
        camera,
        Tonemapping::Linear,
        display_compositing(),
        Projection::Perspective(PerspectiveProjection {
            fov: 50.0_f32.to_radians(),
            near: 0.1,
            far: radius * 10.0,
            ..default()
        }),
        RenderTarget::Image(target.clone().into()),
    ));
    Ok(target)
}
