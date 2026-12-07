//! Gradient drawing methods live here.

use super::*;

impl LifestreamUi<'_, '_> {
    /// Draws gradient rectangles in submission order from a target-local top-left point.
    pub fn gradient_rects<Target, Point>(
        &mut self,
        commands: &mut Commands,
        target: &Target,
        rects: &[UiGradientRect],
        blend_mode: UiGradientBlendMode,
        point: Point,
        z: f32,
    ) -> Entity
    where
        Target: UiDrawTarget,
        Point: UiPointCoordinates,
    {
        let point = point.logical_point();
        let mesh = self.meshes.add(build_gradient_rects(rects));
        let material = self
            .gradient_materials
            .add(UiGradientMaterial::with_blend_mode(1.0, blend_mode));
        let entity = commands
            .spawn((
                Mesh2d(mesh),
                MeshMaterial2d(material),
                Transform::from_translation(target.top_left_position(point, z)),
                target.render_layers().clone(),
            ))
            .id();
        if let Some(parent) = target.parent_entity() {
            commands.entity(parent).add_child(entity);
        }
        entity
    }
}
