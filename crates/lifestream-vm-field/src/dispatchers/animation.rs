//! Entity animation and presentation opcode handlers.
//!
//! This module covers opcodes that control model selection, visibility,
//! animation playback, and animation-adjacent presentation state.
//!
//! # One-shot animation matrix
//!
//! FF7 exposes eight one-shot animation opcodes. Their wait behavior is not
//! encoded by a shared suffix rule, so each opcode is mapped
//! explicitly:
//!
//! | Opcode | Frames | Completion | Wait for completion |
//! |---|---|---|---|
//! | `ANIME1` | Full | Return to previous state | Yes |
//! | `ANIME2` | Full | Return to previous state | No |
//! | `ANIM!1` | Full | Hold last frame | No |
//! | `ANIM!2` | Full | Hold last frame | Yes |
//! | `CANIM1` | Range (`first..=last`) | Return to previous state | No |
//! | `CANIM2` | Range (`first..=last`) | Return to previous state | Yes |
//! | `CANM!1` | Range (`first..=last`) | Hold last frame | No |
//! | `CANM!2` | Range (`first..=last`) | Hold last frame | Yes |

use crate::command::{
    AnimationCommand, AnimationCompletionMode, AnimationFrameSelection, AnimationPlaybackMode,
    EntityCommand, EntityModelDefaults, MovementCommand,
};
use crate::entity::DEFAULT_TALK_RADIUS;
use crate::handler_macros::handlers;
use crate::opcode::*;
use crate::ratio::Ratio;
use crate::wait_condition::WaitCondition;

/// Builds the correct [`AnimationSpeed`] for full-clip one-shot opcodes.
///
/// FF7 computes the animation counter increment as
/// `base_anim_speed / speed_operand`. The counter is a fixed-point
/// value (frame = counter >> 4), so the effective playback rate is
/// `(base / speed) / 16`.
///
/// When the per-animation speed factor (from the FLD model section) is
/// greater than 1 **and** the speed operand is also greater than 1, the
/// FF7 multiplies the counter increment by the factor. This
/// makes the speed operand behave as a duration rather than a rate
/// divisor for those specific animations.
fn full_animation_speed(base: u16, speed: u8, animation_speed_factor: u16) -> f32 {
    let divisor = u16::from(speed).max(1);
    let mut increment = base / divisor;
    if animation_speed_factor > 1 && speed > 1 {
        increment = increment.saturating_mul(animation_speed_factor);
    }
    Ratio::from_nths(increment, 16).as_f32()
}

handlers!(
    self;
    /// Enable blinking for the model of this entity
    Blink {setting: InvertedBinarySwitch}  {
        self.send_movement(MovementCommand::SetBlinkState {
            entity: self.entity_idx(),
            enabled: setting.enabled(),
        });
    },

    /// Assign a 3D model to this entity.
    ///
    /// The operand selects the field model. Runtime allocation order only
    /// determines the default playable entity before explicit selection.
    ///
    /// The first `Char` caller also becomes the field-entry playable entity
    /// unless `PC`, `CC`, or party changes select another entity. Field
    /// `tunnel_2`, entity `8`, script `0` relies on this default to receive
    /// the incoming map-jump position before script `3` starts moving Cloud.
    Char {model: u8}  {
        let model_index = usize::from(*model);
        self.current_entity_mut().runtime.model_id = Some(*model);
        if self.current_playable_entity().is_none() {
            self.set_current_playable_entity(Some(self.entity_idx()));
        }

        let scale = self.field_scale();
        let raw_collision = f32::from(self.current_entity().collision_radius());
        let speed_factors = self.model_animation_speed_factors(model_index).to_vec();
        self.current_entity_mut().set_animation_speed_factors(&speed_factors);
        self.send_entity(EntityCommand::SetEntityModel {
            entity: self.entity_idx(),
            model_id: *model,
            defaults: EntityModelDefaults {
                collision_radius: raw_collision * scale,
                talk_radius: f32::from(DEFAULT_TALK_RADIUS) * scale,
                // Default raw speed = raw_scale * 2. To field units/sec: raw * (30 / 256).
                // raw_scale = scale * 512, so: scale * 512 * 2 * (30 / 256) = scale * 120.
                movement_speed: scale * 120.0,
                // Default raw run speed = raw_scale * 8. To field units/sec: raw * (30 / 256).
                // raw_scale = scale * 512, so: scale * 512 * 8 * (30 / 256) = scale * 480.
                default_run_speed: scale * 480.0,
                // Walk/run threshold raw = raw_scale * 3. To field units/sec: raw * (30 / 256).
                // raw_scale = scale * 512, so: scale * 512 * 3 * (30 / 256) = scale * 180.
                run_speed_threshold: scale * 180.0,
            },
        });
    },

    /// Toggle entity visibility on the field.
    Visi {setting: BinarySwitch}  {
        self.send_entity(EntityCommand::SetEntityVisibility {
            entity: self.entity_idx(),
            visible: setting.enabled(),
        });
    },

    /// Selects an instantiated entity for player control, retaining control otherwise.
    CC {entity: u8}  {
        let entity = self.to_entity_index(usize::from(*entity));
        if self.entity(&entity).runtime.model_id.is_none() {
            return;
        }
        self.set_current_playable_entity(Some(entity.clone()));
        self.send_movement(MovementCommand::SetControllableEntity {
            entity,
        });
    },

    /// Enable or disable the talk interaction for this entity.
    TlkOn {setting: InvertedBinarySwitch}  {
        self.current_entity_mut().set_interactive(setting.enabled());
        self.send_entity(EntityCommand::SetModelInteractive {
            entity: self.entity_idx(),
            interactive: setting.enabled(),
        });
    },

    /// Remap a character action slot to a different animation clip.
    CCanm {animation: u8, speed: u8, action_id: CharacterActionSlot}  {
        self.send_animation(AnimationCommand::SetCharacterAnimationMap {
            entity: self.entity_idx(),
            animation: *animation,
            factor: Ratio::from_reciprocal(u16::from(*speed), 1).as_f32(), // CCanm uses rate
            action_id: *action_id,
        });
    },

    /// Set the animation playback speed for this entity.
    ///
    /// The raw value is stored as the entity's base animation speed for
    /// clipped animation opcodes (CANIM/CANM!) to divide by their
    /// `speed_divisor` operand.
    ASped {bank: Bank, speed: u16}  {
        let factor_raw = self.memory().read_u16(bank.id(), *speed);
        self.current_entity_mut().set_animation_speed_base(factor_raw);
        self.send_animation(AnimationCommand::SetAnimationSpeed {
            entity: self.entity_idx(),
            factor: Ratio::from_nths(factor_raw, 16).as_f32(),
        });
    },

    /// Holds the entity's current animation frame and ends its animation waits.
    ///
    /// The held frame counts as a finished animation, so `ANIMW` passes. A
    /// blocking one-shot that waits in a lower-priority script runs again when
    /// that script resumes and restarts its clip. Field `gaia_1`, entity 17
    /// (`"cloud"`) depends on this: each warm-up press runs `ANIMB` in script 14
    /// while script 13 waits in `ANIME1`, and the warm-up clip restarts until
    /// the presses stop.
    AnimB {}  {
        self.send_animation(AnimationCommand::StopEntityAnimation {
            entity: self.entity_idx(),
        });
        let entity = self.current_entity_mut();
        entity.runtime.completion.animation_complete = true;
        entity.restart_animation_waits();
    },

    /// Block until the current animation finishes playing.
    AnimW {}  {
        if !self.current_entity().runtime.completion.animation_complete {
            self.wait(WaitCondition::animation(None));
            return;
        }
        self.continue_now();
    },

    /// Play an animation in a continuous loop (e.g. idle, walk cycle).
    ///
    /// Looping animations have no completion concept. The host applies
    /// this request immediately unless a one-shot is still active, in which
    /// case the request updates the loop restored by a later state transition.
    DfAnm {animation: u8, speed: u8}  {
        self.send_animation(AnimationCommand::PlayAnimation {
            entity: self.entity_idx(),
            animation: *animation,
            speed: Ratio::from_reciprocal(u16::from(*speed), 1).as_f32(),
            mode: AnimationPlaybackMode::Loop,
        });
    },

    /// ANIME1: Play a one-shot animation and return to the loop animation.
    /// Blocks until the animation completes.
    Anime1 {animation: u8, speed: u8}  {
        let base = self.current_entity().animation_speed_base();
        let factor = self.current_entity().animation_speed_factor(*animation);
        self.current_entity_mut().runtime.completion.animation_complete = false;
        self.send_animation(AnimationCommand::PlayAnimation {
            entity: self.entity_idx(),
            animation: *animation,
            speed: full_animation_speed(base, *speed, factor),
            mode: AnimationPlaybackMode::Once {
                completion: AnimationCompletionMode::ReturnToLoop,
                frames: AnimationFrameSelection::Full,
            },
        });
        self.wait(WaitCondition::animation(Some(self.executing_pc())));
    },

    /// ANIME2: Play a one-shot animation and return to the loop animation.
    /// Does not block script execution.
    Anime2 {animation: u8, speed: u8}  {
        let base = self.current_entity().animation_speed_base();
        let factor = self.current_entity().animation_speed_factor(*animation);
        self.current_entity_mut().runtime.completion.animation_complete = false;
        self.send_animation(AnimationCommand::PlayAnimation {
            entity: self.entity_idx(),
            animation: *animation,
            speed: full_animation_speed(base, *speed, factor),
            mode: AnimationPlaybackMode::Once {
                completion: AnimationCompletionMode::ReturnToLoop,
                frames: AnimationFrameSelection::Full,
            },
        });
    },

    /// ANIM!1: Play a one-shot animation and hold the final frame.
    /// Does not block script execution.
    AnimBang1 {animation: u8, speed: u8}  {
        let base = self.current_entity().animation_speed_base();
        let factor = self.current_entity().animation_speed_factor(*animation);
        self.current_entity_mut().runtime.completion.animation_complete = false;
        self.send_animation(AnimationCommand::PlayAnimation {
            entity: self.entity_idx(),
            animation: *animation,
            speed: full_animation_speed(base, *speed, factor),
            mode: AnimationPlaybackMode::Once {
                completion: AnimationCompletionMode::HoldLastFrame,
                frames: AnimationFrameSelection::Full,
            },
        });
    },

    /// ANIM!2: Play a one-shot animation and hold the final frame.
    /// Blocks until the animation completes.
    AnimBang2 {animation: u8, speed: u8}  {
        let base = self.current_entity().animation_speed_base();
        let factor = self.current_entity().animation_speed_factor(*animation);
        self.current_entity_mut().runtime.completion.animation_complete = false;
        self.send_animation(AnimationCommand::PlayAnimation {
            entity: self.entity_idx(),
            animation: *animation,
            speed: full_animation_speed(base, *speed, factor),
            mode: AnimationPlaybackMode::Once {
                completion: AnimationCompletionMode::HoldLastFrame,
                frames: AnimationFrameSelection::Full,
            },
        });
        self.wait(WaitCondition::animation(Some(self.executing_pc())));
    },

    /// CANIM1: Play a clipped one-shot animation and return to the loop animation.
    /// Does not block script execution.
    ///
    /// FF7 divides start frame, end frame, and the entity's base
    /// animation speed (set by ASPED, default 16) by the `speed_divisor`
    /// operand. A divisor of 0 is treated as 1 to avoid division by zero.
    CAnim1 {animation: u8, first: u8, last: u8, speed_divisor: u8}  {
        let divisor = u16::from(*speed_divisor).max(1);
        let base = self.current_entity().animation_speed_base();
        self.current_entity_mut().runtime.completion.animation_complete = false;
        self.send_animation(AnimationCommand::PlayAnimation {
            entity: self.entity_idx(),
            animation: *animation,
            speed: Ratio::from_nths(base / divisor, 16).as_f32(),
            mode: AnimationPlaybackMode::Once {
                completion: AnimationCompletionMode::ReturnToLoop,
                frames: AnimationFrameSelection::Range {
                    first: *first / (*speed_divisor).max(1),
                    last: *last / (*speed_divisor).max(1),
                },
            },
        });
    },

    /// CANIM2: Play a clipped one-shot animation and return to the loop animation.
    /// Blocks until the animation completes.
    ///
    /// Same divisor semantics as [`CAnim1`].
    CAnim2 {animation: u8, first: u8, last: u8, speed_divisor: u8}  {
        let divisor = u16::from(*speed_divisor).max(1);
        let base = self.current_entity().animation_speed_base();
        self.current_entity_mut().runtime.completion.animation_complete = false;
        self.send_animation(AnimationCommand::PlayAnimation {
            entity: self.entity_idx(),
            animation: *animation,
            speed: Ratio::from_nths(base / divisor, 16).as_f32(),
            mode: AnimationPlaybackMode::Once {
                completion: AnimationCompletionMode::ReturnToLoop,
                frames: AnimationFrameSelection::Range {
                    first: *first / (*speed_divisor).max(1),
                    last: *last / (*speed_divisor).max(1),
                },
            },
        });
        self.wait(WaitCondition::animation(Some(self.executing_pc())));
    },

    /// CANM!1: Play a clipped one-shot animation and hold the final frame.
    /// Does not block script execution.
    ///
    /// FF7 divides end frame and the entity's base animation speed
    /// by `speed_divisor`, but does NOT divide the start frame (unlike
    /// CANIM). A divisor of 0 is treated as 1 to avoid division by zero.
    CAnmBang1 {animation: u8, first: u8, last: u8, speed_divisor: u8}  {
        let divisor = u16::from(*speed_divisor).max(1);
        let base = self.current_entity().animation_speed_base();
        self.current_entity_mut().runtime.completion.animation_complete = false;
        self.send_animation(AnimationCommand::PlayAnimation {
            entity: self.entity_idx(),
            animation: *animation,
            speed: Ratio::from_nths(base / divisor, 16).as_f32(),
            mode: AnimationPlaybackMode::Once {
                completion: AnimationCompletionMode::HoldLastFrame,
                frames: AnimationFrameSelection::Range {
                    first: *first,
                    last: *last / (*speed_divisor).max(1),
                },
            },
        });
    },

    /// CANM!2: Play a clipped one-shot animation and hold the final frame.
    /// Blocks until the animation completes.
    ///
    /// Same divisor semantics as [`CAnmBang1`].
    CAnmBang2 {animation: u8, first: u8, last: u8, speed_divisor: u8}  {
        let divisor = u16::from(*speed_divisor).max(1);
        let base = self.current_entity().animation_speed_base();
        self.current_entity_mut().runtime.completion.animation_complete = false;
        self.send_animation(AnimationCommand::PlayAnimation {
            entity: self.entity_idx(),
            animation: *animation,
            speed: Ratio::from_nths(base / divisor, 16).as_f32(),
            mode: AnimationPlaybackMode::Once {
                completion: AnimationCompletionMode::HoldLastFrame,
                frames: AnimationFrameSelection::Range {
                    first: *first,
                    last: *last / (*speed_divisor).max(1),
                },
            },
        });
        self.wait(WaitCondition::animation(Some(self.executing_pc())));
    },
);
