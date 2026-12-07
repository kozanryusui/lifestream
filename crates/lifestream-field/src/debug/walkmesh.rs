//! Walkmesh debug visualization lives here.
//!
//! The module owns the shared walkmesh-debug toggle and draws overlays from
//! field navigation, movement, and model state. Debug systems read field world
//! coordinates and emit Bevy gizmos during render updates while leaving the
//! fixed field frame unchanged.

use crate::FieldUpdate;
use crate::{
    body::FieldBody, entity::FieldEntity, field_running, map::walkmesh::FieldWalkmesh,
    model::FieldModel, movement::diagnostics::FieldMovementDiagnosticsDisplay,
};

use bevy::{ecs::message::MessageReader, prelude::*};

/// Selects whether walkmesh and trigger debug geometry is drawn.
///
/// The toggle system updates this resource from [`WalkmeshToggleVisibility`].
/// Walkmesh and trigger debug systems read it during `Update`; the value
/// stays authoritative until the next toggle message is applied.
#[derive(Resource, Debug, Clone, Copy, Default, Eq, PartialEq)]
pub(crate) enum WalkmeshDisplay {
    /// Debug geometry is drawn.
    Enabled,
    /// Debug geometry is hidden.
    #[default]
    Disabled,
}

/// Message that toggles walkmesh and trigger debug visibility.
///
/// Field input or developer tooling may produce this message. The debug
/// toggle system consumes it during `Update`; each message flips the latched
/// [`WalkmeshDisplay`].
#[derive(Message)]
pub struct WalkmeshToggleVisibility;

/// Plugin that registers walkmesh debug state, messages, and display systems.
///
/// The plugin registers [`WalkmeshDisplay`], [`WalkmeshToggleVisibility`],
/// and Bevy gizmo systems that draw walkmesh and movement debug overlays
/// during `Update` while [`FieldPhase::Ready`] is active.
pub(crate) struct FieldWalkmeshDebugPlugin;

impl Plugin for FieldWalkmeshDebugPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WalkmeshDisplay>()
            .add_message::<WalkmeshToggleVisibility>()
            .add_systems(
                FieldUpdate,
                (
                    (
                        walkmesh_display_occupied_triangles,
                        walkmesh_display_wireframe,
                        walkmesh_display_walls,
                    )
                        .chain(),
                    walkmesh_display_model_locations,
                )
                    .run_if(field_running)
                    .run_if(resource_equals(WalkmeshDisplay::Enabled)),
            )
            .add_systems(FieldUpdate, walkmesh_toggle_visibility);
    }
}

/// Toggles the walkmesh and trigger debug-display state.
fn walkmesh_toggle_visibility(
    mut events: MessageReader<WalkmeshToggleVisibility>,
    mut display: ResMut<WalkmeshDisplay>,
) {
    for _ in events.read() {
        *display = match *display {
            WalkmeshDisplay::Enabled => WalkmeshDisplay::Disabled,
            WalkmeshDisplay::Disabled => WalkmeshDisplay::Enabled,
        };
    }
}

/// Draws walkmesh triangle borders in field world coordinates.
fn walkmesh_display_wireframe(mut gizmos: Gizmos, field_walkmesh: Res<FieldWalkmesh>) {
    for walkmesh in field_walkmesh.triangles.iter() {
        let border_color = |border_index| {
            let Some(connection) = walkmesh
                .border_connections
                .get(border_index)
                .and_then(Option::as_ref)
            else {
                return Color::linear_rgba(1.0, 0.0, 0.0, 0.7);
            };

            let border_locked = walkmesh.locked
                || field_walkmesh
                    .triangle(connection)
                    .map(|triangle| triangle.locked)
                    .unwrap_or(false);

            if border_locked {
                Color::linear_rgba(0.2, 0.0, 0.35, 0.85)
            } else {
                Color::linear_rgba(0.0, 1.0, 0.0, 0.3)
            }
        };
        gizmos.line(
            walkmesh.triangle.vertices[0],
            walkmesh.triangle.vertices[1],
            border_color(0),
        );
        gizmos.line(
            walkmesh.triangle.vertices[1],
            walkmesh.triangle.vertices[2],
            border_color(1),
        );
        gizmos.line(
            walkmesh.triangle.vertices[2],
            walkmesh.triangle.vertices[0],
            border_color(2),
        );
    }
}

/// Draws the walkmesh triangle currently occupied by each assigned field model.
fn walkmesh_display_occupied_triangles(
    mut gizmos: Gizmos,
    field_walkmesh: Res<FieldWalkmesh>,
    bodies: Query<&FieldBody>,
) {
    for body in bodies.iter() {
        let Some(walkmesh_id) = body.walkmesh.as_ref() else {
            // Field model is not on a walkmesh triangle, so skip it.
            continue;
        };

        let Some(walkmesh) = field_walkmesh.triangle(walkmesh_id) else {
            continue;
        };

        let border_color = |border_index| {
            let Some(connection) = walkmesh
                .border_connections
                .get(border_index)
                .and_then(Option::as_ref)
            else {
                return Color::linear_rgba(0.6, 0.0, 0.0, 1.0);
            };

            let border_locked = walkmesh.locked
                || field_walkmesh
                    .triangle(connection)
                    .map(|triangle| triangle.locked)
                    .unwrap_or(false);

            if border_locked {
                Color::linear_rgba(0.2, 0.0, 0.35, 0.95)
            } else {
                Color::linear_rgba(0.9, 0.0, 1.0, 0.9)
            }
        };

        gizmos.line(
            walkmesh.triangle.vertices[0],
            walkmesh.triangle.vertices[1],
            border_color(0),
        );
        gizmos.line(
            walkmesh.triangle.vertices[1],
            walkmesh.triangle.vertices[2],
            border_color(1),
        );
        gizmos.line(
            walkmesh.triangle.vertices[2],
            walkmesh.triangle.vertices[0],
            border_color(2),
        );
    }
}
/// Draws latched blocked walkmesh borders in field world coordinates.
fn walkmesh_display_walls(mut gizmos: Gizmos, diagnostics: Res<FieldMovementDiagnosticsDisplay>) {
    let stopped_border_color = Color::linear_rgba(1.0, 0.0, 0.0, 0.8);
    let probe_border_color = Color::linear_rgba(1.0, 0.6, 0.0, 0.45);
    let height_padding = 20.0;

    for border in diagnostics.blocked_borders.iter() {
        let wall_color = if border.stopped {
            stopped_border_color
        } else {
            probe_border_color
        };
        let min_z = border.start.z.min(border.end.z) - height_padding;
        let max_z = border.start.z.max(border.end.z) + height_padding;
        let bottom_start = Vec3::new(border.start.x, border.start.y, min_z);
        let top_start = Vec3::new(border.start.x, border.start.y, max_z);
        let bottom_end = Vec3::new(border.end.x, border.end.y, min_z);
        let top_end = Vec3::new(border.end.x, border.end.y, max_z);

        gizmos.line(bottom_start, top_start, wall_color);
        gizmos.line(top_start, top_end, wall_color);
        gizmos.line(top_end, bottom_end, wall_color);
        gizmos.line(bottom_end, bottom_start, wall_color);
        gizmos.line(bottom_start, top_end, wall_color);
        gizmos.line(top_start, bottom_end, wall_color);
    }
}

/// Draws field-model collision circles at field world positions.
fn walkmesh_display_model_locations(
    field_models: Query<(&Transform, &FieldEntity), With<FieldModel>>,
    mut gizmos: Gizmos,
) {
    let model_circle_color = Color::srgba(0.15, 0.95, 0.35, 1.0);

    for (field_model, field_entity) in field_models.iter() {
        gizmos.circle(
            Isometry3d::from_translation(field_model.translation),
            field_entity.collision_radius,
            model_circle_color,
        );
    }
}
