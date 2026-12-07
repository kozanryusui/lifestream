//! Applies surface bridge sway to terrain vertices and grounded drift.
//!
//! Source vertex snapshots anchor every update. Queries and display read the
//! same current geometry, while the scene retains amplitude and phase state.

mod geometry;
mod spec;

use super::{is_bridge, TerrainType, WorldTerrain};
use crate::coordinates;
use spec::BRIDGE_VERTEX_COUNT;

use bevy::prelude::*;
use std::f32::consts::TAU;

/// Shared phase period in 30 Hz world ticks, from the `0x3f` phase mask.
const PHASE_PERIOD: u8 = 64;
/// Height in world Y units about which bridge vertices and actors tilt.
const PIVOT_HEIGHT: f32 = 20000.0;
/// Maximum amplitude before input stops exciting the bridge.
const EXCITATION_LIMIT: u8 = 100;
/// Amplitude added by accepted movement input in native byte units.
const EXCITATION_STEP: u8 = 10;
/// Amplitude lost after each bridge update in native byte units.
const AMPLITUDE_DECAY: u8 = 1;
/// Recovery duration after a rejected bridge step in 30 Hz world ticks.
const RECOVERY_TICKS: u16 = 5;
/// Horizontal recovery drift toward the bridge center in world units per tick.
const RECOVERY_DRIFT: f32 = 40.0;
/// Manhattan distance at which sway stops affecting actor drift, in world units.
const DRIFT_RADIUS: f32 = 3500.0;
/// Scale of the distance-weighted amplitude, from Q12 arithmetic.
const Q12_SCALE: f32 = 4096.0;
/// Scale of player tilt, from the native `0x10000` shift.
const ACTOR_TILT_SCALE: f32 = 65536.0;
/// Scale of actor displacement, from the native right shift by four.
const ACTOR_DRIFT_SCALE: f32 = 16.0;

/// Reports the result of a fixed bridge update.
pub(crate) struct BridgeStep {
    /// Player drift in world X/Z units.
    pub drift: Vec2,
    /// Whether a bridge amplitude decayed to 1 in this update, which ends the bridge sound.
    pub settled: bool,
}

/// Describes the controlled actor when the fixed bridge update begins.
pub(crate) struct BridgeActor {
    /// Previous canonical position in world units and Bevy axes.
    pub position: Vec3,
    /// Terrain classification accepted before the bridge update.
    pub terrain: TerrainType,
    /// Whether controlled movement changed the intended world position this tick.
    pub moving: bool,
}

/// Retains original vertices and mutable amplitude for a surface bridge.
#[derive(Clone)]
struct Bridge {
    /// Canonical X/Z mesh coordinate within the surface grid.
    coordinate: IVec2,
    /// Geometry identity selected at the canonical bridge coordinate.
    mesh_id: usize,
    /// Mesh-local X/Z pivot in world units.
    center: Vec2,
    /// Rotation around the world Y axis in radians.
    yaw: f32,
    /// Current oscillation amplitude in native byte units.
    amplitude: u8,
    /// First source index of the bridge's consecutive vertex span.
    first_vertex: usize,
    /// Original positions of the bridge's consecutive vertices in mesh-local world units.
    original: [Vec3; BRIDGE_VERTEX_COUNT],
}

/// Owns three mutable bridge records and their shared fixed phase.
#[derive(Clone)]
pub(super) struct Bridges {
    /// Bridge records in persistent byte order.
    records: [Bridge; 3],
    /// Oscillation phase in 30 Hz world ticks modulo 256.
    phase: u8,
    /// Terrain-rejection recovery countdown in 30 Hz world ticks.
    recovery: u16,
}

impl Bridges {
    /// Returns the persistent amplitudes, phase, and recovery countdown.
    fn snapshot(&self) -> ([u8; 3], u8, u16) {
        (
            self.records.each_ref().map(|bridge| bridge.amplitude),
            self.phase,
            self.recovery,
        )
    }
}

impl WorldTerrain {
    /// Restores saved bridge amplitudes and refreshes current surface geometry.
    pub(crate) fn restore_bridges(&mut self, amplitudes: [u8; 3], phase: u8, recovery: u16) {
        let Some(bridges) = &mut self.bridges else {
            return;
        };
        for (bridge, amplitude) in bridges.records.iter_mut().zip(amplitudes) {
            bridge.amplitude = amplitude;
        }
        bridges.phase = phase;
        bridges.recovery = recovery;
        self.rebuild_bridges();
    }

    /// Returns whether bridge sway rewrites the positions of the mesh with this identity.
    ///
    /// Bridge sway is the only change of terrain geometry after loading, so a
    /// geometry revision changes no other mesh.
    pub(crate) fn sways(&self, mesh_id: usize) -> bool {
        self.bridges.as_ref().is_some_and(|bridges| {
            bridges
                .records
                .iter()
                .any(|bridge| bridge.mesh_id == mesh_id)
        })
    }

    /// Returns persistent bridge state when this terrain has surface bridges.
    pub(crate) fn bridge_snapshot(&self) -> Option<([u8; 3], u8, u16)> {
        self.bridges.as_ref().map(Bridges::snapshot)
    }

    /// Advances sway before terrain queries and returns the player drift and bridge sound changes.
    pub(crate) fn advance_bridges(&mut self, actor: Option<BridgeActor>) -> BridgeStep {
        let Some(bridges) = &mut self.bridges else {
            return BridgeStep {
                drift: Vec2::ZERO,
                settled: false,
            };
        };
        let location = actor
            .as_ref()
            .map(|actor| coordinates::locate(&actor.position));
        let mut settled = false;
        for bridge in &mut bridges.records {
            if actor
                .as_ref()
                .is_some_and(|actor| is_bridge(&actor.terrain) && actor.moving)
                && location
                    .as_ref()
                    .is_some_and(|location| location.mesh == bridge.coordinate)
                && bridge.amplitude < EXCITATION_LIMIT
            {
                bridge.amplitude = bridge.amplitude.saturating_add(EXCITATION_STEP);
            }
            let amplitude = bridge.amplitude;
            bridge.amplitude = amplitude.saturating_sub(AMPLITUDE_DECAY);
            settled |= amplitude != 1 && bridge.amplitude == 1;
        }
        if bridges.records.iter().any(|bridge| bridge.amplitude > 0) {
            bridges.phase = bridges.phase.wrapping_add(1);
        }
        let recovery = bridges.recovery;
        bridges.recovery = bridges.recovery.saturating_sub(1);
        let drift = actor
            .and_then(|actor| {
                let location = location?;
                let bridge = bridges
                    .records
                    .iter()
                    .find(|bridge| bridge.coordinate == location.mesh)?;
                if !is_bridge(&actor.terrain) || bridge.amplitude == 0 {
                    return None;
                }
                let direction = bridge.center - location.local;
                if recovery > 0 {
                    return Some(direction.normalize_or_zero() * RECOVERY_DRIFT);
                }
                let weight = (DRIFT_RADIUS - direction.x.abs() - direction.y.abs()).max(0.0);
                let weighted = f32::from(bridge.amplitude) * weight / Q12_SCALE;
                let phase = f32::from(bridges.phase % PHASE_PERIOD) * TAU / f32::from(PHASE_PERIOD);
                let tilt = weighted * phase.cos() * TAU / ACTOR_TILT_SCALE;
                let rotation = Quat::from_rotation_y(bridge.yaw) * Quat::from_rotation_z(tilt);
                let moved = rotation * Vec3::new(0.0, actor.position.y - PIVOT_HEIGHT, 0.0);
                Some(Vec2::new(
                    moved.x / ACTOR_DRIFT_SCALE,
                    moved.z / ACTOR_DRIFT_SCALE,
                ))
            })
            .unwrap_or(Vec2::ZERO);
        self.rebuild_bridges();
        BridgeStep { drift, settled }
    }

    /// Starts five recovery ticks after a rejected bridge terrain step.
    pub(crate) fn bridge_recovery(&mut self) {
        if let Some(bridges) = &mut self.bridges {
            bridges.recovery = RECOVERY_TICKS;
        }
    }
}
