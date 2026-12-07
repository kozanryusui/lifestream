//! FLD map background trigger handling.
//!
//! Background triggers are static map-section line records. The shared
//! [`FieldTrigger`] component evaluates player proximity, facing, and line
//! side. This module maps each FLD trigger behavior byte to a background-state
//! bit write in the field VM and emits the matching trigger sound when the bit
//! changes.

use crate::FieldUpdate;
use crate::{
    background::FieldBackgroundVisibilityChanged, field_running, input::FieldInputStatus,
    vm::FieldVmResource, Field, FieldPhase, FieldSceneEntity,
};
use lifestream_media::audio::{PlaySound, SoundEffect};

use bevy::{
    ecs::message::{MessageReader, MessageWriter},
    prelude::*,
};
use lifestream_formats::fld::map::TriggerBehavior;
use lifestream_types::{SoundChannel, SoundPan};
use lifestream_vm_field::{BackgroundStateBit, BackgroundStateId};
use log::error;

use super::trigger::FieldTrigger;

/// Background-state trigger backed by a FLD map trigger line.
#[derive(Component, Debug)]
pub struct BackgroundTrigger {
    /// Raw FLD behavior mode translated to state-transition rules.
    behavior: BackgroundTriggerBehavior,
    /// Resolved trigger sound effect id from the FLD trigger record.
    sound_id: Option<u16>,
    /// Background-state register index in the field VM.
    register_index: usize,
    /// Bit index within the background-state register.
    register_bit: u8,
    /// Whether this trigger has requested its active state during this field load.
    activated: bool,
}

impl BackgroundTrigger {
    /// Latches activation and returns whether the target background-state bit should be set.
    fn update_requested_enabled(&mut self, field_trigger: &FieldTrigger) -> Option<bool> {
        if field_trigger.state.aligned {
            self.activated = true;
            return Some(self.behavior.active_enabled);
        }

        if !self.activated {
            return None;
        }

        if self
            .behavior
            .away_rule
            .writes_inactive_state(field_trigger.state.negative_side)
        {
            return Some(!self.behavior.active_enabled);
        }

        None
    }
}

/// Rule that controls when a background trigger writes its inactive state.
#[derive(Debug, Clone, Copy)]
enum BackgroundTriggerAwayRule {
    /// The trigger does not write its inactive state while away.
    Never,
    /// The trigger writes its inactive state whenever the player is away.
    Always,
    /// The trigger writes its inactive state only on the non-positive side.
    NegativeSideOnly,
}

impl BackgroundTriggerAwayRule {
    /// Returns whether the trigger writes its inactive state while the player is away.
    fn writes_inactive_state(&self, negative_side: bool) -> bool {
        match self {
            Self::Never => false,
            Self::Always => true,
            Self::NegativeSideOnly => negative_side,
        }
    }
}

/// State-transition rule encoded by a FLD map trigger behavior byte.
#[derive(Debug, Clone)]
struct BackgroundTriggerBehavior {
    /// Whether the background-state bit is set while the player activates the line.
    active_enabled: bool,
    /// Condition for writing the inactive state while the player is away.
    away_rule: BackgroundTriggerAwayRule,
}

impl BackgroundTriggerBehavior {
    /// Converts FLD trigger behavior to the game-observed transition rule.
    fn from_trigger_behavior(behavior: &TriggerBehavior) -> Self {
        match behavior {
            TriggerBehavior::SetOnActivate => Self {
                active_enabled: true,
                away_rule: BackgroundTriggerAwayRule::Never,
            },
            TriggerBehavior::ClearOnActivate => Self {
                active_enabled: false,
                away_rule: BackgroundTriggerAwayRule::Never,
            },
            TriggerBehavior::SetOnActivateClearAway => Self {
                active_enabled: true,
                away_rule: BackgroundTriggerAwayRule::Always,
            },
            TriggerBehavior::ClearOnActivateSetAway => Self {
                active_enabled: false,
                away_rule: BackgroundTriggerAwayRule::Always,
            },
            TriggerBehavior::SetOnActivateClearAwayOnNegativeSide => Self {
                active_enabled: true,
                away_rule: BackgroundTriggerAwayRule::NegativeSideOnly,
            },
            TriggerBehavior::ClearOnActivateSetAwayOnNegativeSide => Self {
                active_enabled: false,
                away_rule: BackgroundTriggerAwayRule::NegativeSideOnly,
            },
        }
    }
}

/// Runtime display configuration for FLD background trigger lines.
#[derive(Resource)]
struct FieldBackgroundTriggerConfig {
    /// Whether background trigger line gizmos are drawn.
    show_triggers: bool,
}

/// Message that toggles background trigger debug-line visibility.
#[derive(Message)]
pub struct FieldBackgroundTriggerToggleVisibility;

/// Plugin that registers FLD background trigger resources, messages, and systems.
pub struct FieldBackgroundTriggerPlugin;

impl Plugin for FieldBackgroundTriggerPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(FieldBackgroundTriggerConfig {
            show_triggers: false,
        })
        .add_message::<FieldBackgroundTriggerToggleVisibility>()
        .add_systems(OnEnter(FieldPhase::Load), triggers_create)
        .add_systems(FieldUpdate, triggers_display.run_if(field_running))
        .add_systems(FieldUpdate, triggers_toggle_visibility);
    }
}

/// Spawns background trigger entities from the FLD map trigger records.
fn triggers_create(mut commands: Commands, field: Res<Field>) {
    for trigger in field.fld.triggers.iter() {
        let behavior = BackgroundTriggerBehavior::from_trigger_behavior(&trigger.behavior);
        commands.spawn((
            FieldSceneEntity::new(),
            BackgroundTrigger {
                behavior,
                sound_id: trigger.sound_id.to_sound_id(),
                register_index: trigger.register_index as usize,
                register_bit: trigger.register_bit,
                activated: false,
            },
            FieldTrigger::from_veci16(&trigger.trigger_line_start, &trigger.trigger_line_end),
        ));
    }
}

/// Applies movement-driven background trigger state changes to the field VM.
pub(super) fn change_background_trigger(
    input_status: Res<FieldInputStatus>,
    mut trigger_changes: Query<(&mut BackgroundTrigger, &FieldTrigger)>,
    mut field_vm: ResMut<FieldVmResource>,
    mut events: MessageWriter<FieldBackgroundVisibilityChanged>,
    mut play_sound: MessageWriter<PlaySound>,
) {
    if !input_status.player_movement_allowed() {
        return;
    }

    for (mut background_trigger, field_trigger) in trigger_changes.iter_mut() {
        if !field_trigger.state.movement_attempted {
            continue;
        }

        let Some(requested_enabled) = background_trigger.update_requested_enabled(field_trigger)
        else {
            continue;
        };

        let Some(background_state_bit) = BackgroundStateBit::new(background_trigger.register_bit)
        else {
            error!(
                "Background trigger used invalid background-state bit {}",
                background_trigger.register_bit
            );
            continue;
        };

        let Ok(background_state_id) = u8::try_from(background_trigger.register_index) else {
            error!(
                "Background trigger used invalid background-state index {}",
                background_trigger.register_index
            );
            continue;
        };

        let background_state_id = BackgroundStateId::new(background_state_id);
        let current_enabled = field_vm
            .vm
            .read_background_state_bit(background_state_id, background_state_bit);
        if current_enabled == requested_enabled {
            continue;
        }

        let updated_mask = field_vm.vm.set_background_state_bit(
            background_state_id,
            background_state_bit,
            requested_enabled,
        );
        events.write(FieldBackgroundVisibilityChanged {
            register_index: background_trigger.register_index,
            mask: updated_mask,
        });

        if let Some(sound_id) = background_trigger.sound_id {
            play_sound.write(PlaySound {
                sound_id: SoundEffect::Id(sound_id),
                channel: SoundChannel::Channel1,
                pan: SoundPan::center(),
            });
        }
    }
}

/// Toggles debug visibility for FLD background trigger lines.
fn triggers_toggle_visibility(
    mut config: ResMut<FieldBackgroundTriggerConfig>,
    mut events: MessageReader<FieldBackgroundTriggerToggleVisibility>,
) {
    for _ in events.read() {
        config.show_triggers = !config.show_triggers;
    }
}

/// Draws visible FLD background trigger lines during [`FieldPhase::Ready`].
fn triggers_display(
    mut gizmos: Gizmos,
    config: Res<FieldBackgroundTriggerConfig>,
    triggers: Query<&FieldTrigger, With<BackgroundTrigger>>,
) {
    if !config.show_triggers {
        return;
    }

    for trigger in triggers.iter() {
        gizmos.line(
            trigger.line.start,
            trigger.line.end,
            Color::linear_rgba(0.9, 0.7, 0.0, 0.9),
        );
    }
}
