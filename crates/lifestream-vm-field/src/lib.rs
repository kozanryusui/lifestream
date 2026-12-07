//! FF7 field script virtual machine.
//!
//! This crate implements parsing, validation, and execution of the bytecode
//! that drives FF7's field (map) scenes. Each field map contains a script
//! arena and a set of entities (NPCs, triggers, the player character)
//! whose behavior is defined by up to 32 script slots per entity.
//!
//! The public surface is intentionally narrow:
//!
//! - [`FieldVM`] plus [`UninitializedFieldVM`]
//! - [`FieldHost`], through which scripts read host state and send their
//!   commands during a tick, plus the typed command values; host-level values
//!   in the commands come from the `lifestream-types` crate
//! - [`HostCall`], the recorded host calls of init scripts
//! - typed host input and notification values such as [`HeldFieldKeys`],
//!   [`WindowCorner`], [`WindowTextParameterIndex`],
//!   [`WindowTextParameterValue`], and [`VmSignal`]
//! - [`EntityIndex`] for host-side entity selection
//! - [`FieldVM::countdown_timer`] for the clock-window display state
//! - an inspection API for the `tools` crate: [`FieldOpcode`] with
//!   [`OpcodeOperand`] samples, [`ParsedArena`], [`Script`] and [`ScriptIndex`]
//!
//! Wait and runtime internals stay crate-private.
//!
//! # Crate layout
//!
//! | Module | Role |
//! |---|---|
//! | `opcode` | Internal opcode definitions and parameter types |
//! | `entity` | Internal entity storage plus the exported [`EntityIndex`] |
//! | `script` | Internal parsed arena and script identifier types |
//! | `vm` | VM lifecycle implementation for [`FieldVM`] |
//! | `current_context` | Step-local execution context plus explicit step outcomes |
//! | `tick` | Tick loop, wait processing, and entity scheduling |
//! | `dispatch` | One-opcode stepping and generated opcode dispatch |
//! | `handler_macros` | Grouped declarative handler and warning macros |
//! | `dispatchers` | Per-domain opcode handler modules |
//! | `command` | Typed commands that scripts send to the host |
//! | `quirks` | Script-memory triggers for hardcoded field-runtime behavior |
//! | `host` | Typed host input builders and notification ids |
//! | `wait_condition` | Internal blocking conditions for script execution |

mod command;
mod current_context;
mod debug;
mod dispatch;
mod dispatchers;
mod entity;
mod handler_macros;
mod host;
mod opcode;
mod quirks;
mod ratio;
mod runtime;
mod script;
mod tick;
mod trigger;
mod vm;
mod wait_condition;

pub use command::{
    AnimationCommand, AnimationCompletionMode, AnimationFrameSelection, AnimationPlaybackMode,
    BackgroundCommand, BattleCommand, CameraBoundsBehavior, CameraCommand, CameraFollowMode,
    CameraMovement, CameraShake, CameraTarget, EntityCommand, EntityModelDefaults,
    EntityOperationKind, EyeTextureSelector, FadeCommand, FieldRotation, InterpolationCurve,
    KawaiCommand, KawaiEyeTextureCommand, KawaiLightColorMatrix, KawaiLightCommand,
    KawaiLightDirectionMatrix, KawaiLightMatrix, KawaiLightMatrixCommand, KawaiRgbOffset,
    KawaiShineCommand, KawaiSubObjectMaskPair, KawaiWaterSplashCommand, LadderKey,
    LineTriggerUpdate, MapCommand, MoveTarget, MovementCommand, MovementSpeed, MovieCommand,
    OperationCommand, PartyCommand, QuirkCommand, SoundCommand, UiCommand,
};
pub use debug::{
    EntityCompletionDebugSnapshot, EntityDebugIdentity, EntityDebugSnapshot,
    EntityScriptDebugSnapshot, JumpWaitTargetDebugSnapshot, MoveWaitTargetDebugSnapshot,
    WaitConditionDebugSnapshot,
};
pub use entity::{EntityIndex, EntityPose, EntityPoses, EntityPosition};
pub use host::{
    AskSelection, BackgroundStateBit, BackgroundStateId, EntityCompletion, EntityCompletionKind,
    FieldHost, FieldKey, FieldOperation, HeldFieldKeys, HeldFieldKeysBuilder, HostCall,
    OperationStatus, ScriptAnswers, ScriptSignal, VmSignal, WindowCorner, WindowTextParameterIndex,
    WindowTextParameterValue,
};
pub use opcode::{
    BackgroundDepthLayer, BankPair, BattleModeFlags, BattleTable, CharacterActionSlot, CharacterId,
    ComparisonOp, FadeType, MapDisplayMode, MenuKind, MinigameType, MinigameValue,
    OffsetMovementType, PartySlot, TurnInterpolation, TurnSide, WindowSpecialType,
};
pub use trigger::{LineEntityTrigger, ModelEntityTrigger, TriggerRequest, TriggerRequestResult};
pub use vm::{FieldVM, Palette, UninitializedFieldVM};

/// Lists the byte layout, mnemonic and size of every field opcode.
pub use opcode::table as opcode_table;
pub use opcode::{FieldOpcode, OpcodeOperand, OpcodeOperandValue};
pub use script::{ParsedArena, Script, ScriptIndex};

mod host_state;
