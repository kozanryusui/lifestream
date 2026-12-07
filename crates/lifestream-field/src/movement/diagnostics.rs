//! Movement collision diagnostics for debug overlays.
//!
//! The module owns latched display records emitted by movement solvers and
//! consumed by field debug overlays. Movement systems replace these records
//! when an input or scripted movement attempt runs.

use super::solver::BlockedWalkmeshBorder;

use bevy::prelude::*;

/// Movement probe role inside a solver retry.
#[derive(Debug, Clone, Copy)]
pub enum FieldMovementProbeKind {
    /// Center probe at the candidate field-model origin.
    Center,
    /// Forward radius probe along the candidate movement direction.
    Forward,
    /// Left radius probe at `+0x20` raw field-angle units.
    Left,
    /// Right radius probe at `-0x20` raw field-angle units.
    Right,
}

/// A movement probe tested during a movement attempt.
#[cfg_attr(not(feature = "dev-tools"), allow(dead_code))]
#[derive(Debug, Clone)]
pub struct FieldMovementProbe {
    /// Probe role inside the solver retry.
    pub kind: FieldMovementProbeKind,
    /// Probe position in field world units.
    ///
    /// Accepted probes use the walkmesh-projected Z coordinate. Blocked
    /// probes keep the candidate probe Z because there is no accepted floor.
    pub position: Vec3,
    /// Whether the probe stayed on connected, unlocked walkmesh triangles.
    pub accepted: bool,
}

/// A walkmesh border hit recorded during a movement attempt.
#[cfg_attr(not(feature = "dev-tools"), allow(dead_code))]
#[derive(Debug, Clone)]
pub struct FieldMovementBlockedBorder {
    /// First endpoint of the blocked edge in field world units.
    pub start: Vec3,
    /// Second endpoint of the blocked edge in field world units.
    pub end: Vec3,
    /// Whether this border stopped the movement attempt.
    pub stopped: bool,
}

/// Latched movement diagnostics consumed by debug overlays.
///
/// Player movement replaces both blocked borders and probes. Scripted movement
/// replaces probe records only so its solver probes remain visible while
/// player-blocked borders stay tied to player movement.
#[derive(Resource, Debug, Default)]
pub(crate) struct FieldMovementDiagnosticsDisplay {
    /// Borders hit by movement probes during the latest player movement attempt.
    pub(crate) blocked_borders: Vec<FieldMovementBlockedBorder>,
    /// Probes tested by the latest movement attempts.
    pub(crate) probes: Vec<FieldMovementProbe>,
}

impl FieldMovementDiagnosticsDisplay {
    /// Clears blocked borders and probes before recording player movement diagnostics.
    pub(in crate::movement) fn clear_player_attempt(&mut self) {
        self.blocked_borders.clear();
        self.probes.clear();
    }

    /// Clears probes before recording scripted movement diagnostics.
    pub(in crate::movement) fn clear_probe_attempt(&mut self) {
        self.probes.clear();
    }

    /// Records a blocked border for the latest player movement attempt.
    pub(in crate::movement) fn push_blocked_border(
        &mut self,
        border: &BlockedWalkmeshBorder,
        stopped: bool,
    ) {
        self.blocked_borders.push(FieldMovementBlockedBorder {
            start: border.start,
            end: border.end,
            stopped,
        });
    }

    /// Appends movement probe records for the latest movement attempts.
    pub(in crate::movement) fn extend_probes(&mut self, probes: Vec<FieldMovementProbe>) {
        self.probes.extend(probes);
    }
}
