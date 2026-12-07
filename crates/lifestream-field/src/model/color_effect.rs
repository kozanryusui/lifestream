//! Color-offset runtime for field models.
//!
//! This module updates model-local color offsets that change per-vertex source
//! color before the field-model lighting pass runs. The field script host
//! routes typed color-offset and color-interpolation commands here, this module
//! stores active offsets in [`FieldModelLightState`], and it writes VM
//! completion for finite interpolation sequences.
//!
//! # Runtime Units
//!
//! RGB offsets use signed 8-bit color-channel units. Interpolation deltas are
//! applied during regular fixed field frames and the data-loaded startup pass.

use super::lighting::FieldModelLightState;
use crate::entity::FieldEntity;
use crate::simulation::FieldSimulation;
use crate::vm::FieldScript;
use crate::{FieldApply, FieldApplySystems};

use bevy::{ecs::message::MessageReader, prelude::*};
use lifestream_vm_field::{EntityCompletionKind, KawaiCommand, KawaiLightCommand, KawaiRgbOffset};
use log::warn;

/// Active color-interpolation state attached to a field-model root entity.
#[derive(Component, Debug, Clone)]
pub(super) struct FieldModelKawaiLightState {
    /// Whether interpolation has started.
    active: bool,
    /// Current color offset in signed 8-bit color-channel units.
    current: KawaiRgbOffset,
    /// Target color offset in signed 8-bit color-channel units.
    target: KawaiRgbOffset,
    /// Per-update red channel delta in signed 8-bit color-channel units.
    delta_red: i16,
    /// Per-update green channel delta in signed 8-bit color-channel units.
    delta_green: i16,
    /// Per-update blue channel delta in signed 8-bit color-channel units.
    delta_blue: i16,
    /// Whether the next active step reports completion after applying the current offset.
    target_ready: bool,
}

impl FieldModelKawaiLightState {
    /// Builds runtime state from color-interpolation setup values.
    fn new(
        start: &KawaiRgbOffset,
        target: &KawaiRgbOffset,
        delta_red: i16,
        delta_green: i16,
        delta_blue: i16,
    ) -> Self {
        Self {
            active: false,
            current: *start,
            target: *target,
            delta_red,
            delta_green,
            delta_blue,
            target_ready: false,
        }
    }

    /// Builds neutral runtime state for a step command without setup values.
    fn neutral_active() -> Self {
        Self {
            active: true,
            current: KawaiRgbOffset {
                red: 0,
                green: 0,
                blue: 0,
            },
            target: KawaiRgbOffset {
                red: 0,
                green: 0,
                blue: 0,
            },
            delta_red: 0,
            delta_green: 0,
            delta_blue: 0,
            target_ready: false,
        }
    }

    /// Applies the current offset and advances one fixed update.
    fn step(&mut self) -> FieldModelKawaiLightStep {
        let offset = self.current;
        if self.target_ready {
            return FieldModelKawaiLightStep::Complete { offset };
        }

        let red_done =
            advance_light_channel(&mut self.current.red, self.target.red, self.delta_red);
        let green_done =
            advance_light_channel(&mut self.current.green, self.target.green, self.delta_green);
        let blue_done =
            advance_light_channel(&mut self.current.blue, self.target.blue, self.delta_blue);
        if red_done && green_done && blue_done {
            self.target_ready = true;
        }

        FieldModelKawaiLightStep::Running { offset }
    }
}

/// Result of a color-interpolation update.
enum FieldModelKawaiLightStep {
    /// The current offset was applied and interpolation remains active.
    Running {
        /// Applied offset in signed 8-bit color-channel units.
        offset: KawaiRgbOffset,
    },
    /// The target offset was applied and interpolation completed.
    Complete {
        /// Applied offset in signed 8-bit color-channel units.
        offset: KawaiRgbOffset,
    },
}

/// Applies routed color-offset commands to field-model color state.
fn field_model_apply_ambient_color_messages(
    mut simulation: ResMut<FieldSimulation>,
    mut messages: MessageReader<FieldScript<KawaiCommand>>,
    mut field_entities: Query<(&FieldEntity, &mut FieldModelLightState)>,
) {
    for (entity_index, offset) in messages
        .read()
        .filter_map(|FieldScript(command)| match command {
            KawaiCommand::ApplyEntityAmbientColorOffset { entity, offset } => {
                Some((entity, offset))
            }
            _ => None,
        })
    {
        let Some((_, mut light_state)) = simulation
            .entity(entity_index)
            .and_then(|entity| field_entities.get_mut(entity).ok())
        else {
            warn!(
                "Color-offset target entity {} is not assigned to a field model",
                entity_index
            );
            simulation.complete(entity_index.clone(), EntityCompletionKind::Kawai);
            continue;
        };

        light_state.set_color_offset(offset);
        simulation.complete(entity_index.clone(), EntityCompletionKind::Kawai);
    }
}

/// Applies routed color-interpolation setup and step commands to field-model color state.
fn field_model_apply_light_messages(
    mut simulation: ResMut<FieldSimulation>,
    mut commands: Commands,
    mut messages: MessageReader<FieldScript<KawaiCommand>>,
    mut field_entities: Query<(
        Entity,
        &FieldEntity,
        &FieldModelLightState,
        Option<&mut FieldModelKawaiLightState>,
    )>,
) {
    for (entity_index, command) in
        messages
            .read()
            .filter_map(|FieldScript(command)| match command {
                KawaiCommand::ApplyEntityLight { entity, command } => Some((entity, command)),
                _ => None,
            })
    {
        let Some((entity, _, _, tween)) = simulation
            .entity(entity_index)
            .and_then(|entity| field_entities.get_mut(entity).ok())
        else {
            warn!(
                "Color-interpolation target entity {} is not assigned to a field model",
                entity_index
            );
            simulation.complete(entity_index.clone(), EntityCompletionKind::Kawai);
            continue;
        };

        match command {
            KawaiLightCommand::Setup {
                start,
                target,
                delta_red,
                delta_green,
                delta_blue,
            } => {
                commands
                    .entity(entity)
                    .insert(FieldModelKawaiLightState::new(
                        start,
                        target,
                        *delta_red,
                        *delta_green,
                        *delta_blue,
                    ));
                simulation.complete(entity_index.clone(), EntityCompletionKind::Kawai);
            }
            KawaiLightCommand::Step => {
                if let Some(mut tween) = tween {
                    tween.active = true;
                } else {
                    commands
                        .entity(entity)
                        .insert(FieldModelKawaiLightState::neutral_active());
                }
            }
        }
    }
}

/// Advances active color interpolation on the fixed field update.
fn field_model_update_light_tweens(
    mut simulation: ResMut<FieldSimulation>,
    mut commands: Commands,
    mut field_entities: Query<(
        Entity,
        &FieldEntity,
        &mut FieldModelKawaiLightState,
        &mut FieldModelLightState,
    )>,
) {
    for (entity, field_entity, mut tween, mut light_state) in field_entities.iter_mut() {
        if !tween.active {
            continue;
        }

        match tween.step() {
            FieldModelKawaiLightStep::Running { offset } => {
                light_state.set_color_offset(&offset);
            }
            FieldModelKawaiLightStep::Complete { offset } => {
                light_state.set_color_offset(&offset);
                commands
                    .entity(entity)
                    .remove::<FieldModelKawaiLightState>();
                simulation.complete(
                    field_entity.entity_index.clone(),
                    EntityCompletionKind::Kawai,
                );
            }
        }
    }
}

/// Advances a color channel and returns whether the target has been reached.
fn advance_light_channel(current: &mut i16, target: i16, delta: i16) -> bool {
    if *current == target {
        return true;
    }
    if delta == 0 {
        return false;
    }

    let advanced = current.saturating_add(delta);
    if (delta > 0 && advanced >= target) || (delta < 0 && advanced <= target) {
        *current = target;
        true
    } else {
        *current = advanced;
        false
    }
}

/// Registers color-effect messages and runtime systems.
pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        FieldApply,
        (
            field_model_apply_ambient_color_messages,
            field_model_apply_light_messages,
            field_model_update_light_tweens,
        )
            .chain()
            .in_set(FieldApplySystems::Apply),
    );
}
