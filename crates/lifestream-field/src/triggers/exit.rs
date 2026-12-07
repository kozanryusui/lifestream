//! FLD map exit trigger handling.
//!
//! Exit triggers are static map-section line records. The shared
//! [`FieldTrigger`] component evaluates the current player-controlled entity
//! against each exit line. This module emits a map-jump message when the player
//! crosses an exit line while remaining inside the player's collision radius.
//! Exit activation is suppressed while player input is blocked or scripts
//! disable automatic exits.
//!
//! [`FieldExitLocks`] lists exits that plugins lock, such as the area keys of
//! the randomizer; the vanilla game leaves it empty. Crossing a locked exit
//! starts no map jump: dialog slot 3 shows the refusal text and the player
//! cannot move until OK closes it. The text shows once per approach; it
//! shows again after the player leaves the exit line's radius.

use super::trigger::FieldTrigger;
use crate::input::FieldInputStatus;
use crate::vm::FieldScript;
use crate::FieldUpdate;
use crate::{
    field_running,
    map::jump::{FieldMapJumpMessage, FieldMapJumpPlacement, FieldMapJumpSpawn},
    Field, FieldDataLoadedSystems, FieldPhase, FieldSceneEntity,
};
use crate::{FieldApply, FieldApplySystems};

use bevy::{ecs::message::MessageReader, prelude::*};
use lifestream_formats::common::text::{Field as FieldText, Text};
use lifestream_types::{WindowId, WindowMode};
use lifestream_ui::dialog::{DialogHost, DialogPhase};
use lifestream_vm_field::{FieldRotation, MapCommand};
use log::info;
use std::collections::BTreeMap;

/// Dialog slot of the refusal window of a locked exit.
const REFUSAL_WINDOW: u8 = 3;

/// Geometry of the refusal window in logical UI pixels: x, y, width and height.
///
/// A one-line window is 25 pixels high: 16 pixels of text plus the borders.
const REFUSAL_BOUNDS: (i16, i16, u16, u16) = (16, 16, 288, 25);

/// Lists the locked field exits.
///
/// Plugins write it at any time; the exit check reads it on each crossing.
/// The vanilla game leaves it empty.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct FieldExitLocks {
    /// Refusal text per locked exit, keyed by field name and the zero-based
    /// index in the exit table of that field. The text has one line.
    pub locked: BTreeMap<(String, usize), String>,
}

/// Tracks the exit whose refusal showed during the current approach.
#[derive(Resource, Debug, Default)]
pub(crate) struct FieldExitRefusal {
    /// Index of the refused exit; cleared when the player leaves its radius.
    refused: Option<usize>,
    /// Whether the refusal window shows.
    window: bool,
}

/// Component attached to a FLD map exit trigger line.
#[derive(Component, Debug)]
pub struct FieldExitTrigger {
    /// Zero-based index in the FLD exit trigger table.
    id: usize,
    /// Destination field identifier from the FLD map section.
    field_id: u16,
    /// Destination X position in field world units.
    x: i16,
    /// Destination Y position in field world units.
    y: i16,
    /// Destination walkmesh triangle id used to project the spawn height.
    walkmesh: u16,
    /// Destination orientation in raw `0..=255` full-turn units.
    direction: FieldRotation,
}

/// Runtime display configuration for FLD exit trigger lines.
#[derive(Resource)]
pub struct FieldExitConfig {
    /// Whether exit trigger line gizmos are drawn.
    pub show_exits: bool,
}

/// Resource tracking whether FLD exit trigger lines may start transitions.
#[derive(Resource, Debug)]
pub(crate) struct FieldExitControlState {
    /// Whether exit trigger crossings produce map-jump messages.
    pub enabled: bool,
}

impl Default for FieldExitControlState {
    /// Builds exit control with automatic exits enabled.
    fn default() -> Self {
        Self { enabled: true }
    }
}

/// Message that toggles exit trigger debug-line visibility.
#[derive(Message)]
pub struct FieldExitToggleVisibility;

/// Plugin that registers FLD exit trigger resources, messages, and systems.
pub struct FieldExitPlugin;

impl Plugin for FieldExitPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(FieldExitConfig { show_exits: false })
            .init_resource::<FieldExitControlState>()
            .init_resource::<FieldExitLocks>()
            .init_resource::<FieldExitRefusal>()
            .add_message::<FieldExitToggleVisibility>()
            .add_systems(
                OnEnter(FieldPhase::Load),
                field_exit_initialize_control.in_set(FieldDataLoadedSystems::ClearTransient),
            )
            .add_systems(OnEnter(FieldPhase::Load), exits_create)
            .add_systems(
                FieldApply,
                field_exit_apply_control.in_set(FieldApplySystems::Apply),
            )
            .add_systems(FieldUpdate, exits_display.run_if(field_running))
            .add_systems(FieldUpdate, exits_toggle_visibility);
    }
}

/// Initializes exit trigger control before init script calls apply.
fn field_exit_initialize_control(mut commands: Commands) {
    commands.insert_resource(FieldExitControlState::default());
    commands.insert_resource(FieldExitRefusal::default());
}

/// Applies VM-driven exit trigger control messages.
fn field_exit_apply_control(
    mut messages: MessageReader<FieldScript<MapCommand>>,
    mut state: ResMut<FieldExitControlState>,
) {
    for enabled in messages
        .read()
        .filter_map(|FieldScript(command)| match command {
            MapCommand::SetExitTriggersEnabled { enabled } => Some(*enabled),
            _ => None,
        })
    {
        state.enabled = enabled;
    }
}

/// Spawns exit trigger entities from the FLD map exit records.
fn exits_create(mut commands: Commands, field: Res<Field>) {
    for (id, exit) in field.fld.exits.iter().enumerate() {
        commands.spawn((
            FieldSceneEntity::new(),
            FieldExitTrigger {
                id,
                field_id: exit.destination_field_id,
                x: exit.destination_x,
                y: exit.destination_y,
                walkmesh: exit.destination_walkmesh,
                direction: FieldRotation::from_raw(exit.destination_orientation),
            },
            FieldTrigger::from_veci16(&exit.trigger_line_start, &exit.trigger_line_end),
        ));
    }
}

/// Emits [`FieldMapJumpMessage`] for exit lines crossed by the player.
///
/// Runs after [`super::trigger::field_trigger_evaluate`] in the fixed field
/// frame. Suppresses exit activation while player input is blocked or
/// [`FieldExitControlState`] disables automatic exits. A crossed exit that
/// [`FieldExitLocks`] lists shows its refusal text instead.
pub(super) fn field_exit_detect_crossings(
    mut input_status: ResMut<FieldInputStatus>,
    control_state: Res<FieldExitControlState>,
    locks: Res<FieldExitLocks>,
    mut refusal: ResMut<FieldExitRefusal>,
    mut dialogs: ResMut<DialogHost>,
    field: Res<Field>,
    exits: Query<(&FieldExitTrigger, &FieldTrigger)>,
    mut map_jump_messages: MessageWriter<FieldMapJumpMessage>,
) {
    let Some(window) = WindowId::new(REFUSAL_WINDOW) else {
        return;
    };
    if refusal.window {
        if dialogs.slot(&window).phase() != DialogPhase::Idle {
            return;
        }
        refusal.window = false;
        input_status.release_exit_refusal();
    }
    // A new approach starts once the player leaves the refused line.
    if let Some(refused) = refusal.refused {
        let near = exits
            .iter()
            .any(|(exit, trigger)| exit.id == refused && trigger.state.inside_radius);
        if !near {
            refusal.refused = None;
        }
    }
    if !input_status.player_movement_allowed() || !control_state.enabled {
        return;
    }

    for (exit, trigger) in exits.iter() {
        if !trigger.state.crossed_line_side {
            continue;
        }
        if let Some(text) = locks.locked.get(&(field.fld.name.clone(), exit.id)) {
            if refusal.refused == Some(exit.id) {
                continue;
            }
            info!("Field exit {} is locked", exit.id);
            let (x, y, width, height) = REFUSAL_BOUNDS;
            dialogs.place(&window, x, y, width, height);
            dialogs.set_mode(&window, WindowMode::Normal, true);
            dialogs.show(&window, Text::<FieldText>::from_str_lossy(text).text, None);
            refusal.refused = Some(exit.id);
            refusal.window = true;
            input_status.capture_for_exit_refusal();
            return;
        }

        info!(
            "Field exit {} activated: destination field {}, position ({}, {}), walkmesh {}, direction {}",
            exit.id,
            exit.field_id,
            exit.x,
            exit.y,
            exit.walkmesh,
            exit.direction.raw()
        );

        map_jump_messages.write(FieldMapJumpMessage {
            field: exit.field_id,
            spawn: Some(FieldMapJumpSpawn {
                x: exit.x,
                y: exit.y,
                walkmesh: exit.walkmesh,
                direction: exit.direction,
                placement: FieldMapJumpPlacement::GatedByMovementControl,
            }),
        });
    }
}

/// Toggles debug visibility for FLD exit trigger lines.
fn exits_toggle_visibility(
    mut config: ResMut<FieldExitConfig>,
    mut events: MessageReader<FieldExitToggleVisibility>,
) {
    for _ in events.read() {
        config.show_exits = !config.show_exits;
    }
}

/// Draws visible FLD exit trigger lines during [`FieldPhase::Ready`].
fn exits_display(
    mut gizmos: Gizmos,
    config: Res<FieldExitConfig>,
    exits: Query<&FieldTrigger, With<FieldExitTrigger>>,
) {
    if !config.show_exits {
        return;
    }

    for exit in exits.iter() {
        gizmos.line(
            exit.line.start,
            exit.line.end,
            Color::linear_rgba(0.0, 0.2, 1.0, 0.8),
        );
    }
}
