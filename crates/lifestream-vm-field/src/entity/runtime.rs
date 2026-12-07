//! Mutable runtime state for a field entity.

use super::context::ScriptExecutionContext;
use crate::script::{ScriptPriority, ENTITY_PRIORITY_COUNT};

/// Mutable runtime state for an entity.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct EntityRuntime {
    /// Model-section index assigned by `CHAR`, retained until field teardown.
    /// [`None`] means the script entity has no instantiated runtime model.
    pub(crate) model_id: Option<u8>,
    /// Whether this entity is currently interactive.
    pub(super) interactive: bool,
    /// Collision (push) radius in raw script units. Updated by SLIDR/SLDR2.
    /// Used by MOVA/PMOVA to compute the stop distance when targeting this
    /// entity.
    pub(super) collision_radius: u16,
    /// Base animation speed in raw internal units. Set by ASPED and read by
    /// clipped animation opcodes (CANIM/CANM!) which divide it by their
    /// `speed_divisor` operand. Initialized to `0x10` (16), matching the
    /// original game's `field_vm_reset_runtime`.
    pub(super) animation_speed_base: u16,
    /// Per-animation speed factors copied from the model definition when
    /// the `Char` opcode assigns a model. Used by full-clip one-shot
    /// animation opcodes to apply the original game's conditional
    /// speed multiplication.
    pub(super) animation_speed_factors: Vec<u16>,
    /// Completion ratchets used by local waits.
    pub(crate) completion: EntityCompletionState,
    /// Per-priority execution contexts (`0..=7`).
    pub(super) contexts: [ScriptExecutionContext; ENTITY_PRIORITY_COUNT],
}

/// Completion ratchets owned by an entity runtime.
///
/// Each flag tracks whether the host has reported completion of the
/// corresponding command. Transient flags (movement, ladder, turn) are
/// cleared when the wait that consumes them transitions to ready and
/// when a new wait of the same kind is armed. Latched flags
/// (display-offset, animation, kawai) are cleared when the next
/// corresponding request starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EntityCompletionState {
    /// Movement completion. Transient — consumed by wait, cleared on new MOVE.
    pub(crate) movement_complete: bool,
    /// Display-offset completion. Latched — cleared on next display-offset request.
    pub(crate) display_offset_complete: bool,
    /// Ladder completion. Transient — consumed by wait, cleared on new ladder.
    pub(crate) ladder_complete: bool,
    /// Turn completion. Transient — consumed by wait, cleared on new turn.
    pub(crate) turn_complete: bool,
    /// Animation completion. Latched — cleared on next animation request.
    pub(crate) animation_complete: bool,
    /// KAWAI completion. Latched — cleared on next KAWAI request.
    pub(crate) kawai_complete: bool,
}

impl Default for EntityCompletionState {
    /// Builds completion state with idle latched waits marked complete.
    ///
    /// Display-offset, animation, and KAWAI waits observe a request-specific
    /// latch. A fresh entity has no active request for those domains, so waits
    /// such as [`crate::opcode::FieldOpcode::AnimW`] pass unless an opcode has
    /// cleared the latch by starting matching work. Transient movement, ladder,
    /// and turn completions start clear because they must be produced by host
    /// writeback for each wait.
    fn default() -> Self {
        Self {
            movement_complete: false,
            display_offset_complete: true,
            ladder_complete: false,
            turn_complete: false,
            animation_complete: true,
            kawai_complete: true,
        }
    }
}

/// Default collision radius in raw script units.
///
/// This is the reset value applied before field init scripts execute. The
/// field-unit radius is `DEFAULT_COLLISION_RADIUS * (field_scale / 512)`.
pub(super) const DEFAULT_COLLISION_RADIUS: u16 = 30;

/// Field-entry playable collision radius in raw script units.
///
/// Field setup applies this to the current playable entity after slot `0`
/// init scripts execute. This overwrites init-time `SLIDR` changes for the
/// playable entity.
pub(crate) const FIELD_ENTRY_PLAYABLE_COLLISION_RADIUS: u16 = 34;

/// Field-entry playable movement speed in raw fp8 units per frame.
///
/// Field setup applies this to the current playable entity after slot `0`
/// init scripts execute. The speed is converted to field units
/// per second with `raw * (field_scale / 512) * (30 / 256)`.
pub(crate) const FIELD_ENTRY_PLAYABLE_MOVEMENT_SPEED: u16 = 0x400;

/// Default talk radius in raw script units. This is the unscaled
/// operand value; the actual field-unit radius is
/// `DEFAULT_TALK_RADIUS * (field_scale / 512)`.
pub(crate) const DEFAULT_TALK_RADIUS: u16 = 80;

/// Default base animation speed in raw internal units. Matches the
/// original game's `field_vm_reset_runtime` initialization value (`0x10`).
/// Used as the denominator base for `Ratio::from_nths(value, 16)`.
pub(crate) const DEFAULT_ANIMATION_SPEED_BASE: u16 = 16;

impl EntityRuntime {
    /// Builds empty runtime state for an entity.
    pub(super) fn new() -> Self {
        Self {
            model_id: None,
            interactive: true,
            collision_radius: DEFAULT_COLLISION_RADIUS,
            animation_speed_base: DEFAULT_ANIMATION_SPEED_BASE,
            animation_speed_factors: Vec::new(),
            completion: EntityCompletionState::default(),
            contexts: std::array::from_fn(|_| ScriptExecutionContext::default()),
        }
    }

    /// Returns an immutable execution context by priority.
    pub(crate) fn context(&self, priority: ScriptPriority) -> &ScriptExecutionContext {
        &self.contexts[priority.as_index()]
    }

    /// Returns a mutable execution context by priority.
    pub(super) fn context_mut(&mut self, priority: ScriptPriority) -> &mut ScriptExecutionContext {
        &mut self.contexts[priority.as_index()]
    }
}
