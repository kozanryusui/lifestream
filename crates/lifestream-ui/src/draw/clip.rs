//! Mesh clipping confines static UI subtrees to screen viewports.
//!
//! Callers rebuild clipped content when its geometry moves. Clipping preserves
//! triangle interpolation for window colors and texture coordinates for borders,
//! portraits, and glyphs. Materials and source meshes remain unchanged.

use crate::{camera::UI_HEIGHT, LifestreamUi, UiRectHighRes};

use bevy::{
    asset::RenderAssetUsages,
    mesh::{PrimitiveTopology, VertexAttributeValues},
    prelude::*,
};

/// Carries interpolated attributes while clipping a triangle in world UI space.
#[derive(Clone)]
struct Vertex {
    /// Position in logical world UI pixels.
    position: Vec3,
    /// Normalized texture coordinates from the source mesh.
    uv: Vec2,
    /// Display-space RGBA channels from the source mesh.
    color: Vec4,
}

impl LifestreamUi<'_, '_> {
    /// Crops a newly drawn root subtree to a native menu screen rectangle.
    ///
    /// Queue this after drawing descendants. The root must have no transformed
    /// ancestors. Meshes must be triangle lists with position, optional UV and
    /// color attributes. Rebuild the subtree before changing its transforms.
    pub fn clip_subtree(&self, commands: &mut Commands, root: Entity, clip: UiRectHighRes) {
        let left = f32::from(clip.x) / 2.0;
        let top = UI_HEIGHT - f32::from(clip.y) / 2.0;
        let bounds = [
            left,
            left + f32::from(clip.width) / 2.0,
            top - f32::from(clip.height) / 2.0,
            top,
        ];
        commands.queue(move |world: &mut World| {
            let mut pending = vec![(root, Mat4::IDENTITY)];
            while let Some((entity, parent)) = pending.pop() {
                let matrix = parent
                    * world
                        .get::<Transform>(entity)
                        .map_or(Mat4::IDENTITY, Transform::to_matrix);
                if let Some(children) = world.get::<Children>(entity) {
                    pending.extend(children.iter().map(|child| (child, matrix)));
                }
                let Some(handle) = world.get::<Mesh2d>(entity).map(|mesh| mesh.0.clone()) else {
                    continue;
                };
                let mut meshes = world.resource_mut::<Assets<Mesh>>();
                let Some(source) = meshes.get(&handle) else {
                    continue;
                };
                if let Some(clipped) = clip_mesh(source, matrix, &bounds) {
                    let handle = meshes.add(clipped);
                    world.entity_mut(entity).insert(Mesh2d(handle));
                }
            }
        });
    }
}

/// Clips triangle-list geometry while retaining its local coordinate system.
fn clip_mesh(source: &Mesh, matrix: Mat4, bounds: &[f32; 4]) -> Option<Mesh> {
    if source.primitive_topology() != PrimitiveTopology::TriangleList
        || matrix.determinant().abs() < f32::EPSILON
    {
        return None;
    }
    let VertexAttributeValues::Float32x3(positions) = source.attribute(Mesh::ATTRIBUTE_POSITION)?
    else {
        return None;
    };
    let uvs = match source.attribute(Mesh::ATTRIBUTE_UV_0) {
        Some(VertexAttributeValues::Float32x2(values)) => Some(values),
        _ => None,
    };
    let colors = match source.attribute(Mesh::ATTRIBUTE_COLOR) {
        Some(VertexAttributeValues::Float32x4(values)) => Some(values),
        _ => None,
    };
    let indices: Vec<usize> = match source.indices() {
        Some(indices) => indices.iter().collect(),
        None => (0..positions.len()).collect(),
    };
    let mut output = Vec::new();
    for triangle in indices.chunks_exact(3) {
        let mut polygon = Vec::new();
        for index in triangle {
            let position = Vec3::from_array(*positions.get(*index)?);
            polygon.push(Vertex {
                position: matrix.transform_point3(position),
                uv: uvs
                    .and_then(|values| values.get(*index))
                    .map_or(Vec2::ZERO, |value| Vec2::from_array(*value)),
                color: colors
                    .and_then(|values| values.get(*index))
                    .map_or(Vec4::ONE, |value| Vec4::from_array(*value)),
            });
        }
        for (axis, boundary, sign) in [
            (0, bounds[0], 1.0),
            (0, bounds[1], -1.0),
            (1, bounds[2], 1.0),
            (1, bounds[3], -1.0),
        ] {
            polygon = clip_polygon(&polygon, axis, boundary, sign);
        }
        if let Some(first) = polygon.first() {
            for pair in polygon[1..].windows(2) {
                output.extend([first.clone(), pair[0].clone(), pair[1].clone()]);
            }
        }
    }
    let inverse = matrix.inverse();
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_POSITION,
        output
            .iter()
            .map(|vertex| inverse.transform_point3(vertex.position).to_array())
            .collect::<Vec<_>>(),
    );
    if uvs.is_some() {
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_UV_0,
            output
                .iter()
                .map(|vertex| vertex.uv.to_array())
                .collect::<Vec<_>>(),
        );
    }
    if colors.is_some() {
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_COLOR,
            output
                .iter()
                .map(|vertex| vertex.color.to_array())
                .collect::<Vec<_>>(),
        );
    }
    Some(mesh)
}

/// Clips a convex polygon against a vertical or horizontal viewport edge.
fn clip_polygon(vertices: &[Vertex], axis: usize, boundary: f32, sign: f32) -> Vec<Vertex> {
    let Some(mut previous) = vertices.last() else {
        return Vec::new();
    };
    let mut result = Vec::new();
    for current in vertices {
        let a = (previous.position[axis] - boundary) * sign;
        let b = (current.position[axis] - boundary) * sign;
        if (a >= 0.0) != (b >= 0.0) {
            let t = a / (a - b);
            result.push(Vertex {
                position: previous.position.lerp(current.position, t),
                uv: previous.uv.lerp(current.uv, t),
                color: previous.color.lerp(current.color, t),
            });
        }
        if b >= 0.0 {
            result.push(current.clone());
        }
        previous = current;
    }
    result
}
