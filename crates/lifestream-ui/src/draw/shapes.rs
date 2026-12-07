//! Shapes drawing methods live here.

use super::*;
use crate::color::UiColorMaterial;

impl LifestreamUi<'_, '_> {
    /// Spawns a solid rectangle centered at a target-local point.
    pub fn solid_rect_centered<Target, Size, Point>(
        &mut self,
        commands: &mut Commands,
        target: &Target,
        size: Size,
        color: Color,
        center: Point,
        z: f32,
    ) -> Entity
    where
        Target: UiDrawTarget,
        Size: UiSizeDimensions,
        Point: UiPointCoordinates,
    {
        let size = size.logical_size();
        let center = center.logical_point();
        let entity = spawn_solid_rect(
            commands,
            &mut self.meshes,
            &mut self.materials,
            target.render_layers(),
            size.width,
            size.height,
            color,
            target.top_left_position(center, z),
        )
        .entity;
        if let Some(parent) = target.parent_entity() {
            commands.entity(parent).add_child(entity);
        }
        entity
    }

    /// Spawns a solid rectangle and returns its entity and material handles.
    pub fn solid_rect_handle<Target, Size, Point>(
        &mut self,
        commands: &mut Commands,
        target: &Target,
        size: Size,
        color: Color,
        center: Point,
        z: f32,
    ) -> UiColorRectHandle
    where
        Target: UiDrawTarget,
        Size: UiSizeDimensions,
        Point: UiPointCoordinates,
    {
        let size = size.logical_size();
        let center = center.logical_point();
        let handle = spawn_solid_rect(
            commands,
            &mut self.meshes,
            &mut self.materials,
            target.render_layers(),
            size.width,
            size.height,
            color,
            target.top_left_position(center, z),
        );
        if let Some(parent) = target.parent_entity() {
            commands.entity(parent).add_child(handle.entity);
        }
        handle
    }

    /// Spawns a textured rectangle centered at a target-local point.
    pub(crate) fn textured_rect_centered<Target, Size, Point>(
        &mut self,
        commands: &mut Commands,
        target: &Target,
        texture: &Handle<Image>,
        uv: UiAtlasUv,
        size: Size,
        center: Point,
        z: f32,
    ) -> Entity
    where
        Target: UiDrawTarget,
        Size: UiSizeDimensions,
        Point: UiPointCoordinates,
    {
        let size = size.logical_size();
        let center = center.logical_point();
        let mesh = self.meshes.add(uv.build_quad_mesh(size.width, size.height));
        let material = self.materials.add(UiColorMaterial {
            color: Color::WHITE,
            texture: Some(texture.clone()),
            ..Default::default()
        });
        let entity = commands
            .spawn((
                Mesh2d(mesh),
                MeshMaterial2d(material),
                Transform::from_translation(target.top_left_position(center, z)),
                target.render_layers().clone(),
            ))
            .id();
        if let Some(parent) = target.parent_entity() {
            commands.entity(parent).add_child(entity);
        }
        entity
    }
}
