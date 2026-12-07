//! Movement probe debug visualization lives here.
//!
//! The module draws movement solver probe records while the walkmesh debug
//! overlay is enabled. It reads the latched movement debug resource and emits
//! Bevy gizmos during render updates without mutating movement state.

use crate::FieldUpdate;
use crate::{
    debug::walkmesh::WalkmeshDisplay,
    field_running,
    movement::diagnostics::{FieldMovementDiagnosticsDisplay, FieldMovementProbeKind},
};

use bevy::prelude::*;

/// Plugin that registers movement probe debug-display systems.
///
/// The plugin draws movement probe markers during `Update` while
/// [`WalkmeshDisplay`] is enabled and [`FieldPhase::Ready`] is active.
pub(crate) struct FieldMovementProbeDebugPlugin;

impl Plugin for FieldMovementProbeDebugPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            FieldUpdate,
            movement_probe_display
                .run_if(field_running)
                .run_if(resource_equals(WalkmeshDisplay::Enabled)),
        );
    }
}

/// Draws latched movement probes in field world coordinates.
fn movement_probe_display(mut gizmos: Gizmos, diagnostics: Res<FieldMovementDiagnosticsDisplay>) {
    let accepted_extent = 3.0;
    let blocked_extent = 5.0;

    for probe in diagnostics.probes.iter() {
        let extent = if probe.accepted {
            accepted_extent
        } else {
            blocked_extent
        };
        let color = movement_probe_color(&probe.kind, probe.accepted);
        let position = probe.position;

        gizmos.line(
            position + Vec3::X * extent,
            position - Vec3::X * extent,
            color,
        );
        gizmos.line(
            position + Vec3::Y * extent,
            position - Vec3::Y * extent,
            color,
        );
        gizmos.line(
            position + Vec3::Z * extent,
            position - Vec3::Z * extent,
            color,
        );
    }
}

/// Returns the debug color for a movement probe marker.
fn movement_probe_color(kind: &FieldMovementProbeKind, accepted: bool) -> Color {
    if !accepted {
        return Color::linear_rgba(1.0, 0.05, 0.05, 0.95);
    }

    match kind {
        FieldMovementProbeKind::Center => Color::linear_rgba(0.0, 0.85, 1.0, 0.95),
        FieldMovementProbeKind::Forward => Color::linear_rgba(1.0, 0.95, 0.1, 0.95),
        FieldMovementProbeKind::Left => Color::linear_rgba(1.0, 0.2, 0.85, 0.95),
        FieldMovementProbeKind::Right => Color::linear_rgba(0.25, 0.45, 1.0, 0.95),
    }
}
