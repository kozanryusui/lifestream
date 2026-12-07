//! Trigger debug visualization lives here.
//!
//! The module draws trigger geometry owned by the field trigger systems. It
//! consumes the shared walkmesh debug-display state so navigation and trigger
//! overlays can be inspected together.

use crate::FieldUpdate;
use crate::{
    debug::walkmesh::WalkmeshDisplay,
    field_running,
    triggers::{line_entity::FieldLineEntity, FieldTrigger},
};

use bevy::prelude::*;

/// Linear RGBA color used for entity-owned line triggers.
const FIELD_LINE_ENTITY_DEBUG_COLOR: Color = Color::linear_rgba(0.7, 0.7, 0.0, 0.9);

/// Plugin that registers trigger debug display systems.
///
/// The plugin draws entity-owned trigger lines during `Update` while
/// [`WalkmeshDisplay`] is enabled and [`FieldPhase::Ready`] is active.
pub(crate) struct FieldTriggerDebugPlugin;

impl Plugin for FieldTriggerDebugPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            FieldUpdate,
            field_line_entity_display
                .run_if(field_running)
                .run_if(resource_equals(WalkmeshDisplay::Enabled)),
        );
    }
}

/// Draws entity-owned line triggers in field world coordinates.
fn field_line_entity_display(
    mut gizmos: Gizmos,
    line_entities: Query<&FieldTrigger, With<FieldLineEntity>>,
) {
    for trigger in line_entities.iter() {
        gizmos.line(
            trigger.line.start,
            trigger.line.end,
            FIELD_LINE_ENTITY_DEBUG_COLOR,
        );
    }
}
