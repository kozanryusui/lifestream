//! Quit's warning symbol uses colored triangles in window-local coordinates.
//!
//! The confirmation renderer owns this mesh through its window content root.

use lifestream_ui::{
    color::UiColorMaterial, draw::UiDrawTarget, geometry::UiPointCoordinates,
    handles::UiWindowHandle, LifestreamUi, UiPointHighRes,
};

use bevy::{asset::RenderAssetUsages, mesh::PrimitiveTopology, prelude::*};

/// Warning triangles in unscaled icon units, with positive Y pointing downward.
const TRIANGLES: [[[f32; 2]; 3]; 14] = [
    [[0.0, -12.0], [-12.0, 12.0], [12.0, 12.0]],
    [[0.0, -8.0], [-9.0, 10.0], [9.0, 10.0]],
    [[1.0, 7.0], [-1.0, 7.0], [1.0, 9.0]],
    [[-1.0, 7.0], [-1.0, 9.0], [1.0, 9.0]],
    [[-3.0, -1.0], [-3.0, 1.0], [-1.0, -1.0]],
    [[-3.0, 1.0], [-1.0, 1.0], [-1.0, -1.0]],
    [[-2.0, -3.0], [-3.0, -1.0], [2.0, -3.0]],
    [[-3.0, -1.0], [3.0, -1.0], [2.0, -3.0]],
    [[1.0, -1.0], [1.0, 1.0], [3.0, -1.0]],
    [[1.0, 1.0], [3.0, 1.0], [3.0, -1.0]],
    [[1.0, 1.0], [-1.0, 3.0], [3.0, 1.0]],
    [[-1.0, 3.0], [1.0, 3.0], [3.0, 1.0]],
    [[-1.0, 3.0], [-1.0, 6.0], [1.0, 3.0]],
    [[-1.0, 6.0], [1.0, 6.0], [1.0, 3.0]],
];

/// Draws the red warning triangle and question mark at native window point (50, 50).
pub(super) fn spawn(commands: &mut Commands, ui: &mut LifestreamUi, window: &UiWindowHandle) {
    for (index, triangle) in TRIANGLES.iter().enumerate() {
        // Native scale 3 becomes 1.5 logical pixels per icon unit; Bevy Y points up.
        let positions: Vec<[f32; 3]> = triangle
            .iter()
            .map(|point| [point[0] * 1.5, -point[1] * 1.5, 0.0])
            .collect();
        let colors = match index {
            0 => vec![
                [1.0, 0.0, 0.0, 1.0],
                [0.502, 0.0, 0.0, 1.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
            1 => vec![[1.0; 4], [0.502, 0.502, 0.502, 1.0], [0.0, 0.0, 0.0, 1.0]],
            _ => vec![[0.0, 0.0, 0.0, 1.0]; 3],
        };
        let mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; 3])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0]; 3])
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors);
        let entity = commands
            .spawn((
                Mesh2d(ui.meshes.add(mesh)),
                MeshMaterial2d(ui.materials.add(UiColorMaterial::from(Color::WHITE))),
                Transform::from_translation(window.surface.top_left_position(
                    UiPointHighRes::new(50, 50).logical_point(),
                    5.0 + index as f32 * 0.01,
                )),
                window.surface.render_layers().clone(),
            ))
            .id();
        commands
            .entity(window.surface.content_root)
            .add_child(entity);
    }
}
