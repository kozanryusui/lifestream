//! Party choreography runtime state for SPLIT and JOIN-style opcode sequences.
//!
//! The original field VM treats party split and join operations as blocking
//! opcode-local state machines. The VM owns the script-facing phase changes,
//! while the host owns primitive movement, turning, visibility, solidity,
//! and interaction effects.

use crate::entity::EntityIndex;
use crate::script::ScriptPriority;

/// Runtime owner for the active party choreography.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PartyChoreography {
    /// Entity whose script started the choreography.
    pub(crate) owner: EntityIndex,
    /// Priority whose opcode must be retried while the choreography is active.
    pub(crate) priority: ScriptPriority,
    /// Opcode pc to restore while the choreography blocks.
    pub(crate) opcode_pc: usize,
    /// Active choreography variant.
    pub(crate) kind: PartyChoreographyKind,
}

/// Active party choreography variant.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum PartyChoreographyKind {
    /// JOIN opcode state.
    Join(JoinChoreography),
    /// SPLIT opcode state.
    Split(SplitChoreography),
}

/// Runtime state shared by SPLIT and JOIN.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PartyChoreographyShared {
    /// Leader entity made pass-through while party choreography is active.
    pub(crate) leader: Option<EntityIndex>,
}

/// Runtime state for the JOIN opcode.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct JoinChoreography {
    /// State shared by SPLIT and JOIN choreography.
    pub(crate) shared: PartyChoreographyShared,
    /// Per-follower state for party slots 1 and 2.
    pub(crate) followers: [JoinFollower; 2],
}

/// Runtime state for one JOIN follower.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct JoinFollower {
    /// Follower entity, or `None` when the party slot is empty or unbound.
    pub(crate) entity: Option<EntityIndex>,
    /// Turn toward the leader.
    pub(crate) turn: FollowerTurn,
    /// Whether movement toward the leader has been requested.
    pub(crate) movement_started: bool,
    /// Whether movement completion has been observed.
    pub(crate) movement_complete: bool,
}

impl JoinFollower {
    /// Builds a follower state for a resolved party member.
    pub(crate) fn active(entity: EntityIndex) -> Self {
        Self {
            entity: Some(entity),
            turn: FollowerTurn::Pending,
            movement_started: false,
            movement_complete: false,
        }
    }

    /// Builds a completed follower state for an empty or unbound party slot.
    pub(crate) fn complete() -> Self {
        Self {
            entity: None,
            turn: FollowerTurn::Complete,
            movement_started: true,
            movement_complete: true,
        }
    }

    /// Returns whether the follower has completed every JOIN phase.
    pub(crate) fn is_complete(&self) -> bool {
        matches!(self.turn, FollowerTurn::Complete)
            && self.movement_started
            && self.movement_complete
    }
}

/// Runtime state for the SPLIT opcode.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SplitChoreography {
    /// State shared by SPLIT and JOIN choreography.
    pub(crate) shared: PartyChoreographyShared,
    /// Per-follower state for party slots 1 and 2.
    pub(crate) followers: [SplitFollower; 2],
}

/// Runtime state for one SPLIT follower.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SplitFollower {
    /// Follower entity, or `None` when the party slot is empty or unbound.
    pub(crate) entity: Option<EntityIndex>,
    /// Target X coordinate in FF7 field units.
    pub(crate) target_x: i16,
    /// Target Y coordinate in FF7 field units.
    pub(crate) target_y: i16,
    /// Final facing byte in FF7's native 0..=255 angle space.
    pub(crate) final_direction: u8,
    /// Whether movement completion has been observed.
    pub(crate) movement_complete: bool,
    /// Turn to the final facing.
    pub(crate) turn: FollowerTurn,
}

impl SplitFollower {
    /// Builds a follower state for a resolved party member.
    pub(crate) fn active(entity: EntityIndex, target_x: i16, target_y: i16, direction: u8) -> Self {
        Self {
            entity: Some(entity),
            target_x,
            target_y,
            final_direction: direction,
            movement_complete: false,
            turn: FollowerTurn::Pending,
        }
    }

    /// Builds a completed follower state for an empty or unbound party slot.
    pub(crate) fn complete() -> Self {
        Self {
            entity: None,
            target_x: 0,
            target_y: 0,
            final_direction: 0,
            movement_complete: true,
            turn: FollowerTurn::Complete,
        }
    }

    /// Returns whether the follower has completed every SPLIT phase.
    pub(crate) fn is_complete(&self) -> bool {
        self.movement_complete && matches!(self.turn, FollowerTurn::Complete)
    }
}

/// Turn phase of a SPLIT or JOIN follower.
///
/// The turn ends after its fixed length in VM frames, not on the entity's
/// turn completion. The follower's own script can start a turn of its own
/// and wait for it, which replaces the choreography turn or takes its
/// completion: field `kuro_2`, entity `ballet` turns toward Aerith in a loop
/// while the vendor's `SPLIT` moves it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum FollowerTurn {
    /// The turn is not requested yet.
    Pending,
    /// The turn runs for the given number of further VM frames.
    Turning {
        /// VM frames left, counting the frame that requested the turn.
        remaining_frames: u16,
    },
    /// The turn has ended.
    Complete,
}

impl FollowerTurn {
    /// Counts down a running turn by a VM frame and ends it after the last
    /// frame.
    pub(crate) fn advance(&mut self) {
        if let Self::Turning { remaining_frames } = self {
            match remaining_frames.checked_sub(1) {
                Some(remaining) => *remaining_frames = remaining,
                None => *self = Self::Complete,
            }
        }
    }
}
