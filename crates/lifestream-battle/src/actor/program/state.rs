//! Owns actor instruction cursors, wait counters and invocation identities.
//!
//! Stream selection replaces execution state on the actor placement. Fixed
//! execution advances cursors after motion completion. Invocation identities
//! remain tied to the actor and its generation.

use super::internal::InternalInstruction;

use bevy::prelude::*;

/// Binds an actor placement to its model catalog and motion player.
#[derive(Component)]
pub(crate) struct AnimationBinding {
    /// Scene catalog model index, authoritative until model replacement.
    pub model: usize,
    /// Scene-owned entity publishing body motion frames.
    pub player: Entity,
    /// Actor-local invocation ordinal, advanced on every stream replacement.
    pub generation: u64,
}

/// Identifies execution across actor stream replacements.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ProgramId {
    /// Placement entity owning this invocation throughout its lifetime.
    pub actor: Entity,
    /// Actor-local ordinal assigned by stream selection.
    pub generation: u64,
}

/// Lets other actors start streams in this enemy model.
///
/// Enemy installation inserts it from the formation's child stream flag. AI setup
/// latches it again from the flag after the setup scripts; later flag writes do
/// not change it. The display restore of a revived enemy also inserts it. Child
/// stream starts read it.
#[derive(Component)]
pub(crate) struct ChildStreams;

/// Announces an invocation's first actor release to action playback.
///
/// Fixed actor execution produces it when returning to idle, holding a pose or
/// passing an effect-readiness wait.
/// Playback consumes the transient event by invocation identity; later releases
/// within the same invocation produce no event.
#[derive(Message)]
pub(crate) struct ActorReleased {
    /// Actor-owned invocation identity authoritative at the release boundary.
    pub program: ProgramId,
}

/// Retains an actor's active stream cursor.
#[derive(Component)]
pub(crate) struct ActorProgram {
    /// Invocation identity retained until replacement or teardown.
    pub id: ProgramId,
    /// Active cursor consumed by fixed instruction execution.
    pub cursor: ProgramCursor,
    /// How far the invocation released its actor; stream replacement starts
    /// at [`ReleaseLevel::Bound`] and the level only rises.
    pub release: ReleaseLevel,
    /// Actor-execution child latch that blocks nested stream starts until idle return or pose hold.
    pub child: bool,
}

/// Selects how far the current invocation has released its actor.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ReleaseLevel {
    /// The invocation owns the actor.
    Bound,
    /// The invocation released the actor at a readiness or effect wait, or
    /// an idle reaction restarted it.
    Released,
    /// The invocation returned to idle or holds a pose.
    Completed,
}

/// Selects model bytes or engine instructions within the actor's program.
pub(crate) struct ProgramCursor {
    /// Model-table stream selector retained until a control instruction replaces it.
    pub(crate) stream: u8,
    /// Checked member-relative byte entry for model streams; zero during engine responses.
    pub(crate) entry: usize,
    /// Engine-owned operations, present until the response returns to model-defined idle.
    pub(crate) internal: Option<&'static [InternalInstruction]>,
    /// Wrapping byte counter for model streams or instruction index for engine responses.
    pub(crate) pc: u8,
    /// Model stream that replaces the cursor at its next effect start.
    ///
    /// Playback sets it after the start of a stream whose opening another
    /// stream needs. The effect start clears it; the new stream runs from its
    /// first byte.
    pub(crate) continuation: Option<u8>,
}

/// Owns actor wait durations in visual ticks.
#[derive(Component, Default)]
pub(crate) struct ActorWait {
    /// Remaining battle frames, decremented by wait execution.
    pub remaining: u8,
}

/// Retains the outcome of fixed actor instruction execution.
#[derive(Component, Debug)]
pub(crate) enum ProgramState {
    /// Allows fetching when the selected motion finishes.
    Running,
    /// Retains the current pose and cursor after actor release.
    Held,
    /// Retains the pose after an effect wait that ends its stream.
    ///
    /// The following bytes begin another stream, so fetching stops. The next
    /// stream selection replaces this state; once the playback scope releases the
    /// actor, [`switch`](crate::actor::pose::switch) returns it to idle.
    Ended,
    /// Marks failed execution for logged cancellation in the fixed recovery pass.
    Fault {
        /// First execution failure owned by this invocation.
        description: String,
    },
}

/// Owns the scene's configured wait duration.
#[derive(Component)]
pub(crate) struct WaitPreset {
    /// Scene-owned 15 Hz duration copied into actor counters by preset waits.
    pub duration: u8,
}

impl Default for WaitPreset {
    /// Initializes the scene wait duration to `0x0e`, fourteen battle frames.
    fn default() -> Self {
        Self { duration: 0x0e }
    }
}

/// Owns deterministic phase offsets for actor motion selection.
#[derive(Component, Default)]
pub struct MotionPhase {
    /// Actor-local preset pre-advancement count in 15 Hz frames.
    pub(in crate::actor) preset: u8,
}

/// Owns the deterministic motion stagger counter of actor streams.
///
/// The app owns the battle-stream counter as a resource that is never reset,
/// so it carries over from battle to battle like the original. Auxiliary
/// streams keep their own instance counter.
#[derive(Resource, Default)]
pub(crate) struct ProgramPhase {
    /// Wrapping counter advanced by three on each staggered motion selection.
    pub value: u8,
}
