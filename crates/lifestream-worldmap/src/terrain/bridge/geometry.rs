//! Captures bridge source vertices and rebuilds their oscillating positions.
//!
//! Every fixed update starts from immutable source positions so repeated
//! oscillation does not accumulate rounding drift in collision geometry.

use super::{
    spec::{BRIDGE_VERTEX_COUNT, SPECS},
    Bridge, Bridges, PHASE_PERIOD, PIVOT_HEIGHT,
};
use crate::terrain::WorldTerrain;

use anyhow::{ensure, Result};
use bevy::prelude::*;
use std::{f32::consts::TAU, sync::Arc};

/// Scale of bridge vertex tilt, from the native `0x20000` shift.
const VERTEX_TILT_SCALE: f32 = 131072.0;

impl Bridges {
    /// Captures the three bridge vertex spans from canonical surface terrain.
    pub(in crate::terrain) fn prepare(terrain: &WorldTerrain) -> Result<Self> {
        let records = SPECS.map(|spec| {
            let (mesh_id, mesh) = terrain.mesh(spec.coordinate);
            let end = spec.first_vertex + BRIDGE_VERTEX_COUNT;
            ensure!(
                mesh.positions.len() >= end,
                "surface bridge vertex span exceeds mesh"
            );
            let original = std::array::from_fn(|offset| mesh.positions[spec.first_vertex + offset]);
            Ok(Bridge {
                coordinate: spec.coordinate,
                mesh_id,
                center: spec.center,
                yaw: spec.yaw,
                amplitude: 0,
                first_vertex: spec.first_vertex,
                original,
            })
        });
        let [first, second, third] = records;
        Ok(Self {
            records: [first?, second?, third?],
            phase: 0,
            recovery: 0,
        })
    }
}

impl WorldTerrain {
    /// Rebuilds current bridge positions from original vertices and retained phase.
    pub(super) fn rebuild_bridges(&mut self) {
        let Some(bridges) = &self.bridges else { return };
        let phase = f32::from(bridges.phase % PHASE_PERIOD) * TAU / f32::from(PHASE_PERIOD);
        let mut changed = false;
        for bridge in &bridges.records {
            let mesh = Arc::make_mut(&mut self.meshes[bridge.mesh_id]);
            let span = bridge.first_vertex..bridge.first_vertex + BRIDGE_VERTEX_COUNT;
            // Preparation checks this span, and terrain never changes mesh lengths.
            let positions = &mut mesh.positions[span];
            let tilt = f32::from(bridge.amplitude) * phase.sin() * TAU / VERTEX_TILT_SCALE;
            let rotation = Quat::from_rotation_y(bridge.yaw) * Quat::from_rotation_z(tilt);
            for (position, original) in positions.iter_mut().zip(&bridge.original) {
                let displacement = rotation * Vec3::new(0.0, original.y - PIVOT_HEIGHT, 0.0);
                let adjusted = Vec3::new(
                    original.x + displacement.x,
                    PIVOT_HEIGHT + displacement.y,
                    original.z + displacement.z,
                );
                changed |= *position != adjusted;
                *position = adjusted;
            }
        }
        if changed {
            self.revision = self.revision.wrapping_add(1);
        }
    }
}
