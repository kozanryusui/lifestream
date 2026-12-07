//! VM entity debug menu rendering lives here.
//!
//! The module owns field-local debug display state for VM entities. It reads
//! read-only VM snapshots, captures player input while the menu is open, and
//! renders UI-layer windows with the shared menu font, cursor, and window
//! resources.

use crate::FieldSceneEntity;
use crate::FieldUpdate;

use crate::{
    body::FieldBody,
    field_running,
    map::jump::{self, FieldMapJumpStartedFrame},
    movement::{position::body_position, rotation::FieldRotationQuatExt},
    simulation::FieldSimulation,
    vm::FieldVmResource,
    FieldFrameSystems, FieldPhase,
};
use lifestream_app::player_input::{DebugInput, FixedPlayerInput, InputButton, PlayerInput};
use lifestream_ui::{
    resources::FontColor, window::UiWindowId, LifestreamUi, UiPointLowRes, UiRectLowRes, WindowMode,
};

use bevy::prelude::*;
use lifestream_vm_field::{
    EntityDebugSnapshot, EntityIndex, EntityPosition, EntityScriptDebugSnapshot, FieldRotation,
    JumpWaitTargetDebugSnapshot, MoveWaitTargetDebugSnapshot, WaitConditionDebugSnapshot,
};

/// Scale applied to all entity debug text glyphs.
const ENTITY_DEBUG_TEXT_SCALE: f32 = 0.5;
/// List window X coordinate in logical UI pixels.
const LIST_X: i16 = 8;
/// List window Y coordinate in logical UI pixels.
const LIST_Y: i16 = 8;
/// Minimum list window width in logical UI pixels.
const LIST_MIN_WIDTH: usize = 84;
/// Maximum list window width in logical UI pixels.
const LIST_MAX_WIDTH: usize = 136;
/// Horizontal text inset inside the list window in logical UI pixels.
const LIST_TEXT_X: f32 = 25.0;
/// First row Y coordinate inside the list window in logical UI pixels.
const LIST_FIRST_ROW_Y: f32 = 7.0;
/// Distance between list rows in logical UI pixels.
const LIST_ROW_HEIGHT: f32 = 6.5;
/// Horizontal cursor inset inside the list window in logical UI pixels.
const LIST_CURSOR_X: f32 = 3.0;
/// Width of entity info windows in logical UI pixels.
const INFO_WIDTH: u16 = 96;
/// X coordinate of entity info windows in logical UI pixels.
const INFO_X: i16 = 216;
/// Y coordinate of the first entity info window in logical UI pixels.
const INFO_START_Y: i16 = 8;
/// Vertical gap between stacked entity info windows in logical UI pixels.
const INFO_GAP: i16 = 4;
/// Horizontal text inset inside an info window in logical UI pixels.
const INFO_TEXT_X: f32 = 2.0;
/// First line Y coordinate inside an info window in logical UI pixels.
const INFO_FIRST_LINE_Y: f32 = 2.0;
/// Distance between info text rows in logical UI pixels.
const INFO_LINE_HEIGHT: f32 = 6.5;
/// Minimum entity info window height in logical UI pixels.
const INFO_MIN_HEIGHT: u16 = 36;

/// Plugin that registers the VM entity debug menu.
pub(crate) struct FieldEntityDebugMenuPlugin;

impl Plugin for FieldEntityDebugMenuPlugin {
    /// Registers entity debug menu state, input, reset, and rendering systems.
    fn build(&self, app: &mut App) {
        app.init_resource::<EntityDebugDisplayState>()
            .add_systems(OnEnter(FieldPhase::Load), entity_debug_reset_state)
            .add_systems(
                FixedUpdate,
                entity_debug_clear_for_map_jump
                    .after(jump::field_map_jump_apply_messages)
                    .run_if(field_running),
            )
            .add_systems(
                FixedUpdate,
                entity_debug_handle_controls
                    .before(FieldFrameSystems::StateUpdate)
                    .run_if(field_running),
            )
            .add_systems(
                FieldUpdate,
                (entity_debug_handle_toggle, entity_debug_render)
                    .chain()
                    .run_if(field_running),
            );
    }
}

/// Field-local display state for the VM entity debug menu.
#[derive(Resource, Debug, Default, Clone)]
pub(super) struct EntityDebugDisplayState {
    /// Whether the entity list window is open.
    pub(super) open: bool,
    /// Selected regular entity row in VM entity-table order.
    selected: usize,
    /// Pinned VM entities shown while the list window is closed.
    pinned: Vec<EntityIndex>,
}

impl EntityDebugDisplayState {
    /// Closes the list while retaining pinned entities.
    pub(super) fn close(&mut self) {
        self.open = false;
    }
    /// Toggles the list window open state.
    fn toggle_open(&mut self) {
        self.open = !self.open;
    }

    /// Moves the selected row up when entities are present.
    fn select_previous(&mut self, entity_count: usize) {
        if entity_count == 0 {
            self.selected = 0;
            return;
        }
        if self.selected == 0 {
            self.selected = entity_count.saturating_sub(1);
        } else {
            self.selected = self.selected.saturating_sub(1);
        }
    }

    /// Moves the selected row down when entities are present.
    fn select_next(&mut self, entity_count: usize) {
        if entity_count == 0 {
            self.selected = 0;
            return;
        }
        self.selected = self.selected.saturating_add(1);
        if self.selected >= entity_count {
            self.selected = 0;
        }
    }

    /// Pins or unpins an entity selector.
    fn toggle_pin(&mut self, entity: &EntityIndex) {
        let Some(index) = self.pinned.iter().position(|pinned| pinned == entity) else {
            self.pinned.push(entity.clone());
            return;
        };
        self.pinned.remove(index);
    }

    /// Returns whether the given entity selector is pinned.
    fn is_pinned(&self, entity: &EntityIndex) -> bool {
        self.pinned.iter().any(|pinned| pinned == entity)
    }

    /// Clamps the selected row to the available regular entity count.
    fn clamp_selection(&mut self, entity_count: usize) {
        if entity_count == 0 {
            self.selected = 0;
            return;
        }
        if self.selected >= entity_count {
            self.selected = entity_count.saturating_sub(1);
        }
    }
}

/// Marker component for roots owned by the entity debug menu.
#[derive(Component, Debug)]
struct EntityDebugUiRoot;

/// Resets entity debug state for a loaded field.
fn entity_debug_reset_state(mut state: ResMut<EntityDebugDisplayState>) {
    *state = EntityDebugDisplayState::default();
}

/// Clears entity debug UI and state when a map jump starts.
fn entity_debug_clear_for_map_jump(
    mut commands: Commands,
    mut state: ResMut<EntityDebugDisplayState>,
    started_frame: Res<FieldMapJumpStartedFrame>,
    roots: Query<Entity, With<EntityDebugUiRoot>>,
) {
    if !started_frame.started {
        return;
    }

    *state = EntityDebugDisplayState::default();
    for entity in roots.iter() {
        commands.entity(entity).despawn();
    }
}

/// Handles the debug command that toggles the entity debug menu.
fn entity_debug_handle_toggle(
    input: Res<PlayerInput>,
    mut state: ResMut<EntityDebugDisplayState>,
    mut model_state: ResMut<super::model::state::ModelEntityDebugDisplayState>,
) {
    if input.was_debug_pressed(DebugInput::EntityMenu) {
        state.toggle_open();
        if state.open {
            model_state.close();
        }
    }
}

/// Handles fixed-frame entity debug menu controls before gameplay systems read input permissions.
fn entity_debug_handle_controls(
    input: Res<FixedPlayerInput>,
    field_vm: Res<FieldVmResource>,
    mut state: ResMut<EntityDebugDisplayState>,
) {
    let snapshots = field_vm.vm.entity_debug_snapshots();
    state.clamp_selection(snapshots.len());

    if state.open {
        if input.was_pressed_or_repeated(InputButton::Up) {
            state.select_previous(snapshots.len());
        }
        if input.was_pressed_or_repeated(InputButton::Down) {
            state.select_next(snapshots.len());
        }
        if input.was_pressed(InputButton::Ok) {
            if let Some(snapshot) = snapshots.get(state.selected) {
                state.toggle_pin(&snapshot.entity);
            }
        }
    }
}

/// Rebuilds visible entity debug windows from the latest VM snapshot.
fn entity_debug_render(
    mut commands: Commands,
    mut state: ResMut<EntityDebugDisplayState>,
    field_vm: Res<FieldVmResource>,
    simulation: Res<FieldSimulation>,
    bodies: Query<&FieldBody>,
    mut ui: LifestreamUi,
    roots: Query<Entity, With<EntityDebugUiRoot>>,
) {
    for entity in roots.iter() {
        commands.entity(entity).despawn();
    }

    let snapshots = field_vm.vm.entity_debug_snapshots();
    state.clamp_selection(snapshots.len());

    if state.open {
        spawn_entity_list_window(&mut commands, &mut ui, &snapshots, &state);
    }

    let info_snapshots = visible_info_snapshots(&snapshots, &state);
    let poses: Vec<(Option<EntityPosition>, FieldRotation)> = info_snapshots
        .iter()
        .map(|snapshot| match simulation.entity(&snapshot.entity) {
            Some(entity) => match bodies.get(entity) {
                Ok(body) => (
                    Some(body_position(body)),
                    FieldRotation::from_quat(&body.facing),
                ),
                Err(_) => (None, FieldRotation::from_raw(0)),
            },
            None => (
                simulation.unbound_poses.position(&snapshot.entity),
                simulation.unbound_poses.direction(&snapshot.entity),
            ),
        })
        .collect();
    spawn_entity_info_windows(&mut commands, &mut ui, &info_snapshots, &poses);
}

/// Spawns the left-side entity list window.
fn spawn_entity_list_window(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    snapshots: &[EntityDebugSnapshot],
    state: &EntityDebugDisplayState,
) {
    let width = list_window_width(snapshots);
    let height = list_window_height(snapshots.len());
    let surface = ui.spawn_window(
        commands,
        UiWindowId::EntityDebugList,
        UiRectLowRes::new(LIST_X, LIST_Y, width, height),
        WindowMode::Transparent,
        (EntityDebugUiRoot, FieldSceneEntity::new()),
    );

    for (row, snapshot) in snapshots.iter().enumerate() {
        let color = if state.is_pinned(&snapshot.entity) {
            FontColor::White
        } else {
            FontColor::Normal
        };
        ui.label(
            commands,
            &surface,
            &snapshot.identity.name,
            color,
            UiPointLowRes::new(LIST_TEXT_X, LIST_FIRST_ROW_Y + row as f32 * LIST_ROW_HEIGHT),
            1.0,
            ENTITY_DEBUG_TEXT_SCALE,
        );
    }

    let row_y = LIST_FIRST_ROW_Y + state.selected as f32 * LIST_ROW_HEIGHT;
    ui.hand_cursor(
        commands,
        &surface,
        (),
        UiPointLowRes::new(LIST_CURSOR_X, row_y),
        5.0,
    );
}

/// Spawns stacked right-side entity information windows.
fn spawn_entity_info_windows(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    snapshots: &[EntityDebugSnapshot],
    poses: &[(Option<EntityPosition>, FieldRotation)],
) {
    let mut y = INFO_START_Y;
    for (snapshot, (position, direction)) in snapshots.iter().zip(poses) {
        let lines = entity_info_lines(snapshot, position.as_ref(), direction);
        let height = info_window_height(lines.len());
        let surface = ui.spawn_window(
            commands,
            UiWindowId::EntityDebugInfo {
                slot: snapshot.identity.slot,
            },
            UiRectLowRes::new(INFO_X, y, INFO_WIDTH, height),
            WindowMode::NoBorder,
            (EntityDebugUiRoot, FieldSceneEntity::new()),
        );

        for (row, line) in lines.iter().enumerate() {
            ui.label(
                commands,
                &surface,
                line,
                FontColor::White,
                UiPointLowRes::new(
                    INFO_TEXT_X,
                    INFO_FIRST_LINE_Y + row as f32 * INFO_LINE_HEIGHT,
                ),
                1.0,
                ENTITY_DEBUG_TEXT_SCALE,
            );
        }

        let next_y = i32::from(y) + i32::from(height) + i32::from(INFO_GAP);
        y = i16::try_from(next_y).unwrap_or(i16::MAX);
    }
}

/// Returns the entity snapshots that should have visible info windows.
fn visible_info_snapshots(
    snapshots: &[EntityDebugSnapshot],
    state: &EntityDebugDisplayState,
) -> Vec<EntityDebugSnapshot> {
    let mut visible = Vec::new();
    let selected = if state.open {
        snapshots.get(state.selected)
    } else {
        None
    };
    if let Some(snapshot) = selected {
        visible.push(snapshot.clone());
    }
    for pinned in state.pinned.iter() {
        if selected.is_some_and(|snapshot| &snapshot.entity == pinned) {
            continue;
        }
        if let Some(snapshot) = snapshots.iter().find(|snapshot| &snapshot.entity == pinned) {
            visible.push(snapshot.clone());
        }
    }
    visible
}

/// Returns list window width in logical UI pixels.
fn list_window_width(snapshots: &[EntityDebugSnapshot]) -> u16 {
    let max_name_chars = snapshots
        .iter()
        .map(|snapshot| snapshot.identity.name.chars().count())
        .max()
        .unwrap_or(0);
    let desired = max_name_chars
        .saturating_mul(5)
        .saturating_add(LIST_TEXT_X as usize)
        .saturating_add(8)
        .clamp(LIST_MIN_WIDTH, LIST_MAX_WIDTH);
    match u16::try_from(desired) {
        Ok(width) => width,
        Err(_) => LIST_MAX_WIDTH as u16,
    }
}

/// Returns list window height in logical UI pixels.
fn list_window_height(entity_count: usize) -> u16 {
    let desired = entity_count.saturating_mul(7).saturating_add(14).max(20);
    u16::try_from(desired).unwrap_or(u16::MAX)
}

/// Returns info window height in logical UI pixels.
fn info_window_height(line_count: usize) -> u16 {
    let line_pixels = line_count.saturating_mul(7).saturating_add(6);
    match u16::try_from(line_pixels) {
        Ok(height) => height.max(INFO_MIN_HEIGHT),
        Err(_) => INFO_MIN_HEIGHT,
    }
}

/// Builds text lines for an entity information window.
fn entity_info_lines(
    snapshot: &EntityDebugSnapshot,
    position: Option<&EntityPosition>,
    direction: &FieldRotation,
) -> Vec<String> {
    let mut lines = Vec::new();
    lines.push(format!(
        "{} [{}]",
        snapshot.identity.name, snapshot.identity.slot
    ));
    match position {
        Some(position) => {
            lines.push(format!(
                "pos {},{},{} wm {}",
                position.x, position.y, position.z, position.walkmesh
            ));
        }
        None => {
            lines.push("pos <none>".to_string());
        }
    }
    lines.push(format!(
        "dir {} radius {}",
        direction.raw(),
        snapshot.collision_radius
    ));
    lines.push(format!("flags int:{}", bool_label(snapshot.interactive)));
    lines.push(format!(
        "done m:{} d:{} l:{} t:{} a:{} k:{}",
        bool_label(snapshot.completion.movement_complete),
        bool_label(snapshot.completion.display_offset_complete),
        bool_label(snapshot.completion.ladder_complete),
        bool_label(snapshot.completion.turn_complete),
        bool_label(snapshot.completion.animation_complete),
        bool_label(snapshot.completion.kawai_complete)
    ));
    if snapshot.scripts.is_empty() {
        lines.push("scripts idle".to_string());
    } else {
        for script in snapshot.scripts.iter() {
            lines.extend(script_info_lines(script));
        }
    }
    lines
}

/// Builds text lines for a busy script priority.
fn script_info_lines(script: &EntityScriptDebugSnapshot) -> Vec<String> {
    let script_slot = script
        .script_slot
        .map(|slot| slot.to_string())
        .unwrap_or_else(|| "--".to_string());
    let pc = script
        .program_counter
        .map(format_script_offset)
        .unwrap_or_else(|| "--".to_string());
    let mut lines = vec![format!(
        "p{} script {} pc {}",
        script.priority, script_slot, pc
    )];
    lines.push(
        script
            .wait
            .as_ref()
            .map(|wait| format!(" wait {}", wait_label(wait)))
            .unwrap_or_default(),
    );
    if let Some(requester) = &script.remote_requester {
        lines.push(format!(" req {} [{}]", requester.name, requester.slot));
    }
    lines
}

/// Returns a compact label for a wait condition.
fn wait_label(wait: &WaitConditionDebugSnapshot) -> String {
    match wait {
        WaitConditionDebugSnapshot::Frames { remaining_frames } => {
            format!("frames {}", remaining_frames)
        }
        WaitConditionDebugSnapshot::Movement { target, retry_pc } => {
            format_retry_wait(&movement_target_label(target), retry_pc)
        }
        WaitConditionDebugSnapshot::Jump { target, retry_pc } => {
            format_retry_wait(&jump_target_label(target), retry_pc)
        }
        WaitConditionDebugSnapshot::DisplayOffset => "display-offset".to_string(),
        WaitConditionDebugSnapshot::Ladder { retry_pc } => format_retry_wait("ladder", retry_pc),
        WaitConditionDebugSnapshot::Turn => "turn".to_string(),
        WaitConditionDebugSnapshot::Animation => "animation".to_string(),
        WaitConditionDebugSnapshot::KawaiAnimation => "kawai".to_string(),
        WaitConditionDebugSnapshot::DialogClosed { window } => format!("dialog {}", window),
        WaitConditionDebugSnapshot::AskSelection {
            window,
            bank,
            address,
        } => format!("ask {} {}:{:#04x}", window, bank, address),
        WaitConditionDebugSnapshot::Scroll => "scroll".to_string(),
        WaitConditionDebugSnapshot::Fade => "fade".to_string(),
        WaitConditionDebugSnapshot::MapJump => "mapjump".to_string(),
        WaitConditionDebugSnapshot::MovieComplete => "movie".to_string(),
        WaitConditionDebugSnapshot::MenuComplete => "menu".to_string(),
        WaitConditionDebugSnapshot::BattleComplete => "battle".to_string(),
        WaitConditionDebugSnapshot::RequestStart {
            entity,
            priority,
            script_slot,
            wait_for_completion,
        } => format!(
            "req-start {} p{} s{} wait:{}",
            entity.slot,
            priority,
            script_slot,
            bool_label(*wait_for_completion)
        ),
        WaitConditionDebugSnapshot::ScriptComplete { entity, priority } => {
            format!("req-done {} p{}", entity.slot, priority)
        }
    }
}

/// Returns a compact label for a movement wait target.
fn movement_target_label(target: &MoveWaitTargetDebugSnapshot) -> String {
    match target {
        MoveWaitTargetDebugSnapshot::Position { x, y } => {
            format!("move to {},{}", x, y)
        }
        MoveWaitTargetDebugSnapshot::Entity { entity } => {
            format!("move to {}[{}]", entity.name, entity.slot)
        }
    }
}

/// Returns a compact label for a jump wait target.
fn jump_target_label(target: &JumpWaitTargetDebugSnapshot) -> String {
    format!("jump to {},{} wm {}", target.x, target.y, target.walkmesh)
}

/// Returns a compact label for waits that store a retry opcode index.
fn format_retry_wait(label: &str, retry_pc: &usize) -> String {
    format!("{} retry {}", label, format_script_offset(*retry_pc))
}

/// Returns a script offset in the field-script dump format.
fn format_script_offset(offset: usize) -> String {
    format!("{:04X}", offset)
}

/// Returns a compact boolean label.
fn bool_label(value: bool) -> &'static str {
    if value {
        "y"
    } else {
        "n"
    }
}
