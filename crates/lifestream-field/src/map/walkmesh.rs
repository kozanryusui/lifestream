//! Field walkmesh loading and ownership.
//!
//! The module converts FLD walkmesh sectors into the active field
//! walkmesh resource. Movement systems own per-frame traversal; this module
//! owns the loaded map geometry.

use crate::{Field, FieldDataLoadedSystems, FieldPhase};

use bevy::prelude::*;
use lifestream_app::scene::FieldScene;
use log::{error, warn};

/// Walkmesh triangle index inside [`FieldWalkmesh::triangles`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WalkmeshID {
    /// Index into [`FieldWalkmesh::triangles`] in field walkmesh sector order.
    index: usize,
    /// Raw field triangle index used by the field VM and FLD adjacency data.
    raw: u16,
}

impl WalkmeshID {
    /// Builds a walkmesh identifier from a raw field triangle index.
    pub fn from_raw_u16(raw: u16) -> Self {
        Self {
            index: usize::from(raw),
            raw,
        }
    }

    /// Builds a walkmesh identifier from a loaded triangle index.
    pub(crate) fn from_index(index: usize) -> Option<Self> {
        let Ok(raw) = u16::try_from(index) else {
            return None;
        };

        Some(Self { index, raw })
    }

    /// Returns the raw walkmesh identifier as a field triangle index.
    pub fn raw_u16(&self) -> u16 {
        self.raw
    }

    /// Returns the loaded triangle index.
    fn index(&self) -> usize {
        self.index
    }
}

/// Loaded walkmesh triangle and its edge connectivity.
pub struct WalkmeshTriangle {
    /// Triangle index in the loaded field walkmesh section.
    pub id: WalkmeshID,
    /// Triangle vertices in field world units.
    pub triangle: Triangle3d,
    /// Adjacent walkmesh triangle ids for each triangle edge.
    pub border_connections: [Option<WalkmeshID>; 3],
    /// Whether a script blocks entry into this triangle.
    ///
    /// The value is authored by the field VM through movement commands. Movement
    /// probes reject traversable handoffs into locked triangles but still allow
    /// entities that already occupy the triangle to leave it.
    pub(crate) locked: bool,
}

impl WalkmeshTriangle {
    /// Returns whether the given border leads to an adjacent walkmesh triangle.
    pub fn border_crossable(&self, border_index: usize) -> bool {
        self.border_connections
            .get(border_index)
            .and_then(Option::as_ref)
            .is_some()
    }

    /// Projects an XY point onto the triangle plane and returns the Z value.
    ///
    /// Uses the cross-product of two edge vectors to find the plane normal,
    /// then solves the plane equation for Z. Returns [`None`] if the normal's
    /// Z component is zero (vertical triangle).
    pub fn project_z_from_xy(&self, x: f32, y: f32) -> Option<f32> {
        let v0 = self.triangle.vertices[0];
        let edge_a = self.triangle.vertices[1] - v0;
        let edge_b = self.triangle.vertices[2] - self.triangle.vertices[1];

        // Plane normal via cross product using the field runtime edge pair.
        let normal = edge_a.cross(edge_b);

        if normal.z.abs() < f32::EPSILON {
            return None;
        }

        // Plane equation: normal . (P - v0) = 0
        // Solve for P.z: normal.z * (P.z - v0.z) = -normal.x * (P.x - v0.x) - normal.y * (P.y - v0.y)
        let z = v0.z + (-normal.x * (x - v0.x) - normal.y * (y - v0.y)) / normal.z;
        Some(z)
    }
}

/// Active field walkmesh geometry and mutable triangle lock state.
#[derive(Resource, Default)]
pub struct FieldWalkmesh {
    /// Triangles in field world units indexed by [`WalkmeshID`].
    pub triangles: Vec<WalkmeshTriangle>,
}

impl FieldWalkmesh {
    /// Returns the triangle with the given loaded field walkmesh index.
    pub(crate) fn triangle(&self, id: &WalkmeshID) -> Option<&WalkmeshTriangle> {
        self.triangles.get(id.index())
    }

    /// Sets whether the raw field walkmesh triangle blocks entry.
    pub(crate) fn set_triangle_collision_enabled(&mut self, raw_walkmesh_id: u16, enabled: bool) {
        let walkmesh_id = WalkmeshID::from_raw_u16(raw_walkmesh_id);
        let Some(triangle) = self.triangles.get_mut(walkmesh_id.index()) else {
            warn!(
                "Failed to set walkmesh collision for triangle {} because no loaded triangle matches",
                raw_walkmesh_id
            );
            return;
        };

        triangle.locked = enabled;
    }
}

/// Plugin that registers walkmesh resources and loading systems.
pub struct FieldWalkmeshPlugin;

impl Plugin for FieldWalkmeshPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FieldWalkmesh>()
            .add_systems(
                OnEnter(FieldPhase::Load),
                walkmesh_create.in_set(FieldDataLoadedSystems::ContentLoad),
            )
            .add_systems(OnExit(FieldScene), walkmesh_release);
    }
}

/// Drops the triangles of a field that is no longer loaded.
fn walkmesh_release(mut walkmesh: ResMut<FieldWalkmesh>) {
    *walkmesh = FieldWalkmesh::default();
}

/// Loads walkmesh triangles from the active field data into the resource.
fn walkmesh_create(mut walkmesh: ResMut<FieldWalkmesh>, field: Res<Field>) {
    walkmesh.triangles.clear();
    for (i, sector) in field.fld.walkmesh.iter().enumerate() {
        let triangle = Triangle3d::new(
            Vec3::new(
                sector.area.vertices[0].x as f32,
                sector.area.vertices[0].y as f32,
                sector.area.vertices[0].z as f32,
            ),
            Vec3::new(
                sector.area.vertices[1].x as f32,
                sector.area.vertices[1].y as f32,
                sector.area.vertices[1].z as f32,
            ),
            Vec3::new(
                sector.area.vertices[2].x as f32,
                sector.area.vertices[2].y as f32,
                sector.area.vertices[2].z as f32,
            ),
        );
        let Some(walkmesh_id) = WalkmeshID::from_index(i) else {
            error!(
                "Skipped walkmesh triangle {} because the field triangle index cannot be represented as u16",
                i
            );
            continue;
        };

        walkmesh.triangles.push(WalkmeshTriangle {
            id: walkmesh_id,
            triangle,
            border_connections: [
                sector.connections[0].map(WalkmeshID::from_raw_u16),
                sector.connections[1].map(WalkmeshID::from_raw_u16),
                sector.connections[2].map(WalkmeshID::from_raw_u16),
            ],
            locked: false,
        });
    }
}
