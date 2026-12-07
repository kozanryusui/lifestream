//! Builds the terrain, model, echo, trail and line meshes of a tick.
//!
//! The run draws its triangles anew every frame. The view builds the terrain
//! mesh on the first tick, because the map does not change during a run, and
//! rebuilds the other three meshes from the state after each tick:
//!
//! | Mesh | Material | Content |
//! | --- | --- | --- |
//! | Terrain | Opaque | Every cell of the map, built once |
//! | Models | Opaque | The player and the visible enemies |
//! | Effects | Vertex alpha | Mine echoes and their columns, torpedo trails |
//! | Lines | Opaque | Altitude line and enemy depth lines |
//!
//! # Terrain
//!
//! Grid vertex `(column, row)` lies at X `(column - 32) * 64 + 32`,
//! Y `digit * 64 + 511` and Z `(32 - row) * 64 - 32` in world units, with the
//! map digit before the height offset. Its color is blue `0xc0 - 0x15 *
//! digit` and green `0x80 - 0x10 * digit`, both wrapping bytes.
//!
//! # Coordinate space
//!
//! World units with Y pointing down; Bevy axes negate Y and Z: `(x, -y, -z)`.

use super::{scene_entity, scene_layer};
use crate::{
    assets::SubmarineAssets,
    data,
    sim::{
        enemy::LockState,
        map::SIDE,
        math,
        torpedo::{TorpedoState, TRAIL_SAMPLES},
        SubmarineSim,
    },
};
use lifestream_fixed::Q12;
use lifestream_render::model::ModelMaterial;

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

/// Cells per side of the terrain: grid vertices `0..=63`.
const CELLS: i32 = 63;
/// Mine echo column bottom in world units.
const COLUMN_BOTTOM: f32 = 1023.0;
/// Column color at the bottom: transparent white.
const COLUMN_FADE: u32 = 0x00ff_ffff;
/// Line color of the altitude line.
const WHITE: u32 = 0xffff_ffff;
/// Bottom of the enemy depth lines in world units.
const LINE_BOTTOM: f32 = 1024.0;

/// Converts a world position to Bevy world axes.
pub(crate) fn to_bevy(position: Vec3) -> Vec3 {
    Vec3::new(position.x, -position.y, -position.z)
}

/// Returns the linear color of a `0xAARRGGBB` color.
fn argb(color: u32) -> [f32; 4] {
    Color::srgba_u8(
        ((color >> 16) & 0xff) as u8,
        ((color >> 8) & 0xff) as u8,
        (color & 0xff) as u8,
        (color >> 24) as u8,
    )
    .to_linear()
    .to_f32_array()
}

/// Returns the `0xAARRGGBB` color of a `0x00BBGGRR` model color at full alpha.
fn model_color(color: u32) -> u32 {
    0xff00_0000 | ((color & 0xff) << 16) | (color & 0xff00) | ((color >> 16) & 0xff)
}

/// Collects vertices with colors.
#[derive(Default)]
struct Batch {
    /// Positions in Bevy world axes.
    positions: Vec<[f32; 3]>,
    /// Linear vertex colors.
    colors: Vec<[f32; 4]>,
}

impl Batch {
    /// Adds a vertex at a world position with a `0xAARRGGBB` color.
    fn vertex(&mut self, position: Vec3, color: u32) {
        self.positions.push(to_bevy(position).to_array());
        self.colors.push(argb(color));
    }

    /// Builds the mesh of the topology.
    fn build(self, topology: PrimitiveTopology) -> Mesh {
        let count = self.positions.len();
        let mut mesh = Mesh::new(topology, RenderAssetUsages::all());
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; count]);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, self.colors);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0]; count]);
        mesh.insert_indices(Indices::U32((0..count as u32).collect()));
        mesh
    }
}

/// Holds the world mesh handles.
#[derive(Resource)]
pub(crate) struct WorldView {
    terrain: Handle<Mesh>,
    /// Player and enemy models.
    models: Handle<Mesh>,
    /// Mine echoes and torpedo trails.
    effects: Handle<Mesh>,
    /// Altitude and depth lines.
    lines: Handle<Mesh>,
}

/// Spawns the world mesh entities.
pub(crate) fn spawn(
    commands: &mut Commands,
    assets: &SubmarineAssets,
    meshes: &mut Assets<Mesh>,
) -> WorldView {
    let mut add = |material: &Handle<ModelMaterial>, topology: PrimitiveTopology| {
        let mesh = meshes.add(Batch::default().build(topology));
        commands.spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            Transform::default(),
            // The meshes change every tick; their spawn bounds do not cover them.
            NoFrustumCulling,
            scene_layer(),
            scene_entity(),
        ));
        mesh
    };
    WorldView {
        terrain: add(&assets.opaque, PrimitiveTopology::TriangleList),
        models: add(&assets.opaque, PrimitiveTopology::TriangleList),
        effects: add(&assets.translucent, PrimitiveTopology::TriangleList),
        lines: add(&assets.opaque, PrimitiveTopology::LineList),
    }
}

/// Returns the draw position of a terrain grid vertex in world units.
fn grid_vertex(digits: &[u8], column: i32, row: i32) -> (Vec3, u32) {
    let index = (row.clamp(0, 63) * SIDE as i32 + column.clamp(0, 63)) as usize;
    let digit = digits.get(index).copied().unwrap_or(0);
    let y = i32::from(digit) * 64 + 511;
    let blue = (0xc0u32.wrapping_sub(0x15 * u32::from(digit))) & 0xff;
    let green = (0x80u32.wrapping_sub(0x10 * u32::from(digit))) & 0xff;
    (
        Vec3::new(
            ((column - 32) * 64 + 32) as f32,
            y as f32,
            ((32 - row) * 64 - 32) as f32,
        ),
        0xff00_0000 | (green << 8) | blue,
    )
}

/// Adds the terrain of the whole map.
///
/// The run draws only the 24 by 24 cells around the submarine; Lifestream
/// draws every cell and leaves the hiding of cells off screen to the camera.
fn add_terrain(sim: &SubmarineSim, batch: &mut Batch) {
    let digits = &sim.map.digits;
    for row in 0..CELLS {
        for column in 0..CELLS {
            let corner = |dc: i32, dr: i32| grid_vertex(digits, column + dc, row + dr);
            let (a, b, c, d) = (corner(0, 0), corner(1, 0), corner(0, 1), corner(1, 1));
            for (position, color) in [a, b, c, c, b, d] {
                batch.vertex(position, color);
            }
        }
    }
}

/// Adds a model at a Q12 position with pitch, yaw and roll.
fn add_model(model: usize, position: [i32; 3], angles: [i16; 3], batch: &mut Batch) {
    let Some(model) = data::MODELS.get(model) else {
        return;
    };
    let matrix = math::model_matrix(angles);
    let origin = Vec3::new(
        Q12(position[0]).floor() as f32,
        Q12(position[1]).floor() as f32,
        Q12(position[2]).floor() as f32,
    );
    let place = |vertex: [i16; 3]| {
        let v = vertex.map(f32::from);
        let row = |row: usize| {
            (0..3)
                .map(|column| Q12(i32::from(matrix[row * 3 + column])).to_f32() * v[column])
                .sum::<f32>()
        };
        Vec3::new(row(0), row(1), row(2)) + origin
    };
    for (triangle, colors) in model.triangles.iter().zip(model.colors.iter()) {
        for (vertex, color) in triangle.iter().zip(colors.iter()) {
            let Some(point) = model.vertices.get(usize::from(*vertex)) else {
                continue;
            };
            batch.vertex(place(*point), model_color(*color));
        }
    }
}

/// Adds the mine echoes inside the sonar pulse and their columns.
fn add_echoes(sim: &SubmarineSim, batch: &mut Batch) {
    let values = &sim.camera.preset_values;
    let radius = if sim.pulse_active {
        sim.pulse_radius
    } else {
        1
    };
    let player = sim.player.position.map(|value| Q12(value).floor());
    let rear = sim.camera.rear_view;
    let alpha = if rear {
        0x7f
    } else {
        (0xffu32.wrapping_sub((sim.echo_age as u32) << 2)) & 0xff
    };
    for (position, cell) in &sim.map.mines {
        if !sim
            .map
            .cells
            .get(*cell)
            .is_some_and(|cell| cell.live_mine())
        {
            continue;
        }
        let relative = [0, 1, 2].map(|axis| position[axis] - player[axis]);
        let distance = math::sqrt(relative.iter().map(|value| value * value).sum());
        let behind = radius - distance;
        if distance >= values.lock_range || behind < 0 || values.pulse_width < behind {
            continue;
        }
        let origin = Vec3::new(position[0] as f32, position[1] as f32, position[2] as f32);
        for (triangle, color) in data::MINE_TRIANGLES.iter().zip(data::MINE_COLORS) {
            let color = (alpha << 24) | (model_color(color) & 0xff_ffff);
            for vertex in triangle {
                let Some(point) = data::MINE_VERTICES.get(usize::from(*vertex)) else {
                    continue;
                };
                batch.vertex(origin + Vec3::from(point.map(f32::from)), color);
            }
        }
        if rear {
            continue;
        }
        let column = (*cell % SIDE) as i32;
        let row = (*cell / SIDE) as i32;
        let top = (((position[1] >> 6) * 0x40) + 0x40) as f32;
        let corner = |dc: i32, dr: i32| {
            Vec2::new(
                ((column + dc - 32) * 64) as f32,
                ((32 - row - dr) * 64) as f32,
            )
        };
        let corners = [corner(0, 0), corner(0, 1), corner(1, 1), corner(1, 0)];
        let color = (alpha << 24) | 0xff_7f7f;
        for side in 0..4 {
            let (a, b) = (corners[side], corners[(side + 1) % 4]);
            let low_a = (Vec3::new(a.x, COLUMN_BOTTOM, a.y), COLUMN_FADE);
            let low_b = (Vec3::new(b.x, COLUMN_BOTTOM, b.y), COLUMN_FADE);
            let high_a = (Vec3::new(a.x, top, a.y), color);
            let high_b = (Vec3::new(b.x, top, b.y), color);
            for (position, color) in [low_a, low_b, high_a, high_a, low_b, high_b] {
                batch.vertex(position, color);
            }
        }
    }
}

/// Adds the torpedo trails: ribbons from the head through the trail
/// samples, half as wide as the right axis divided by 1024.
fn add_trails(sim: &SubmarineSim, batch: &mut Batch) {
    for torpedo in &sim.torpedoes {
        if torpedo.state == TorpedoState::Free {
            continue;
        }
        let head = match torpedo.state {
            TorpedoState::Running => data::TORPEDO_COLORS[0],
            TorpedoState::Lost => data::TORPEDO_COLORS[4],
            TorpedoState::Hit => data::TORPEDO_COLORS[12],
            TorpedoState::Exploded => data::TORPEDO_COLORS[16],
            TorpedoState::Expired | TorpedoState::Free => data::TORPEDO_COLORS[8],
        };
        let mut colors = data::TRAIL_COLORS;
        colors[0] = head;
        colors[1] = head;
        let width = torpedo.axes[0].map(|value| ((value as i16) >> 10) as f32);
        let width = Vec3::from(width);
        let mut points = vec![Vec3::from(
            torpedo
                .position
                .map(|value| (Q12(value).floor() as i16) as f32),
        )];
        points.extend(
            torpedo
                .trail
                .iter()
                .map(|sample| Vec3::from(sample.map(f32::from))),
        );
        for segment in 0..TRAIL_SAMPLES {
            let (near, far) = (points[segment], points[segment + 1]);
            let (near_color, far_color) = (colors[segment], colors[segment + 1]);
            let quad = [
                (near + width, near_color),
                (near - width, near_color),
                (far + width, far_color),
                (far - width, far_color),
            ];
            for index in [0, 1, 2, 2, 1, 3] {
                batch.vertex(quad[index].0, quad[index].1);
            }
        }
    }
}

/// Returns the line color of an enemy lock state.
pub(crate) fn lock_color(lock: &LockState) -> u32 {
    match lock {
        LockState::Target => 0xffff_0000,
        LockState::Locked => 0xffc0_c000,
        LockState::Seen => 0xff40_4000,
        LockState::Unseen | LockState::Echo => WHITE,
    }
}

/// Adds the altitude line and the enemy depth lines.
fn add_lines(sim: &SubmarineSim, batch: &mut Batch) {
    let [x, y, z] = sim.player.position.map(|value| Q12(value).floor() as f32);
    let seabed = sim
        .map
        .cells
        .get(sim.player.cell)
        .map_or(0.0, |cell| f32::from(cell.height));
    if y < seabed {
        batch.vertex(Vec3::new(x, seabed, z), WHITE);
        batch.vertex(Vec3::new(x, y, z), WHITE);
    }
    for enemy in &sim.enemies {
        if !enemy.afloat() || !enemy.in_range || enemy.lock == LockState::Unseen {
            continue;
        }
        let [x, y, z] = enemy.position.map(|value| Q12(value).floor() as f32);
        if y < LINE_BOTTOM {
            let color = lock_color(&enemy.lock);
            batch.vertex(Vec3::new(x, LINE_BOTTOM, z), color);
            batch.vertex(Vec3::new(x, y, z), color);
        }
    }
}

/// Rebuilds the meshes from the state of the last tick.
///
/// The terrain mesh is built while it is still empty and kept afterwards.
pub(crate) fn sync(view: &WorldView, sim: &SubmarineSim, meshes: &mut Assets<Mesh>) {
    if meshes
        .get(&view.terrain)
        .is_some_and(|mesh| mesh.count_vertices() == 0)
    {
        let mut terrain = Batch::default();
        add_terrain(sim, &mut terrain);
        if let Some(mut mesh) = meshes.get_mut(&view.terrain) {
            *mesh = terrain.build(PrimitiveTopology::TriangleList);
        }
    }
    let mut models = Batch::default();
    let player = &sim.player;
    add_model(player.model, player.position, player.angles, &mut models);
    for (index, enemy) in sim.enemies.iter().enumerate() {
        if sim.enemy_visible(index) {
            add_model(enemy.model, enemy.position, enemy.angles, &mut models);
        }
    }
    let mut effects = Batch::default();
    add_echoes(sim, &mut effects);
    add_trails(sim, &mut effects);
    let mut lines = Batch::default();
    add_lines(sim, &mut lines);
    for (handle, batch, topology) in [
        (&view.models, models, PrimitiveTopology::TriangleList),
        (&view.effects, effects, PrimitiveTopology::TriangleList),
        (&view.lines, lines, PrimitiveTopology::LineList),
    ] {
        if let Some(mut mesh) = meshes.get_mut(handle) {
            *mesh = batch.build(topology);
        }
    }
}
