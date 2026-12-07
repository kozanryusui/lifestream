//! Decodes actor movement instructions and their operands.
//!
//! The instruction parser supplies typed operations to the actor program compiler.
//! Runtime actor systems apply their effects and enforce resource bindings.

use binrw::BinRead;

/// Describes actor movement operations.
#[derive(BinRead, Debug, Clone)]
#[br(little)]
pub enum ActorMovement {
    /// Opcode 0x94: Schedules displayed facing interpolation.
    #[br(magic = 0x94u8)]
    Turn {
        /// Starting angle in raw units with 0x1000 units per turn.
        start: u16,
        /// Ending angle in raw units with 0x1000 units per turn.
        end: u16,
        /// Duration or delay in 30 Hz visual ticks, supplied by the stream.
        duration: u8,
    },
    /// Opcode 0x95: Restores base facing with the party arrangement adjustment.
    #[br(magic = 0x95u8)]
    RestoreFacingWithArrangement,
    /// Opcode 0x99: Schedules a delayed target-relative trajectory.
    #[br(magic = 0x99u8)]
    MoveTargetOffset {
        /// Duration or delay in 30 Hz visual ticks, supplied by the stream.
        delay: u8,
        /// Signed displacement or position in native battle units, supplied by the stream.
        distance: i16,
        /// Signed native height parameter ignored by the linear movement callback.
        height: i16,
        /// Duration or delay in 30 Hz visual ticks, supplied by the stream.
        duration: u8,
    },
    /// Opcode 0x9a: Places the actor in front of the subject along the subject's approach facing.
    #[br(magic = 0x9au8)]
    PlaceFromTargetAlternate {
        /// Signed distance in native battle units, scaled by the actor's model scale.
        distance: i16,
        /// Native Y position of the actor after placement.
        height: i16,
    },
    /// Opcode 0xa0: Links the selected target to an acting-actor model point.
    #[br(magic = 0xa0u8)]
    LinkTarget {
        /// Authored selector byte interpreted by the consuming actor system.
        point: u8,
    },
    /// Opcode 0xa6: Restores the selected actor's formation position.
    #[br(magic = 0xa6u8)]
    RestoreHome,
    /// Opcode 0xa8: Schedules a delayed movement toward formation position.
    #[br(magic = 0xa8u8)]
    ReturnHome {
        /// Duration or delay in 30 Hz visual ticks, supplied by the stream.
        delay: u8,
        /// Duration or delay in 30 Hz visual ticks, supplied by the stream.
        duration: u8,
    },
    /// Opcode 0xab: Places the selected actor at a facing-aware offset from the acting actor.
    #[br(magic = 0xabu8)]
    PlaceFromActor {
        /// Signed displacement or position in native battle units, supplied by the stream.
        distance: i16,
        /// Signed displacement or position in native battle units, supplied by the stream.
        height: i16,
    },
    /// Opcode 0xae: Releases the selected actor's transform link and restores formation placement.
    #[br(magic = 0xaeu8)]
    ReleaseLink,
    /// Opcode 0xaf: Links the selected actor to an acting-actor model point.
    #[br(magic = 0xafu8)]
    LinkSelected {
        /// Authored selector byte interpreted by the consuming actor system.
        point: u8,
    },
    /// Opcode 0xb0: Moves opposite displayed facing by 0x102 native units.
    #[br(magic = 0xb0u8)]
    StepBack,
    /// Opcode 0xb1: Moves along displayed facing by 0x102 native units.
    #[br(magic = 0xb1u8)]
    StepForward,
    /// Opcode 0xb4: Computes facing from the formation arrangement.
    #[br(magic = 0xb4u8)]
    RestoreFormationFacing,
    /// Opcode 0xba: Restores formation facing after consuming a signed angle.
    #[br(magic = 0xbau8)]
    OffsetFacing {
        /// Signed angle in raw units with 0x1000 units per turn.
        angle: i16,
    },
    /// Opcode 0xbd: Sets the cue flag and places the actor relative to selected facing.
    #[br(magic = 0xbdu8)]
    PlaceWithCue {
        /// Signed displacement or position in native battle units, supplied by the stream.
        distance: i16,
        /// Signed displacement or position in native battle units, supplied by the stream.
        height: i16,
    },
    /// Opcode 0xc4: Schedules arrangement-dependent horizontal displacement.
    #[br(magic = 0xc4u8)]
    MoveArrangementX {
        /// Signed displacement or position in native battle units, supplied by the stream.
        distance: i16,
        /// Duration or delay in 30 Hz visual ticks, supplied by the stream.
        duration: u8,
    },
    /// Opcode 0xc8: Schedules signed X and Z displacement over visual ticks.
    #[br(magic = 0xc8u8)]
    MoveXZ {
        /// Signed displacement or position in native battle units, supplied by the stream.
        x: i16,
        /// Signed displacement or position in native battle units, supplied by the stream.
        z: i16,
        /// Duration or delay in 30 Hz visual ticks, supplied by the stream.
        duration: u8,
    },
    /// Opcode 0xcc: Moves toward twice the selected target-mask center.
    #[br(magic = 0xccu8)]
    MoveMaskCenter {
        /// Duration or delay in 30 Hz visual ticks, supplied by the stream.
        duration: u8,
    },
    /// Opcode 0xcf: Schedules a target-relative outward and return trajectory.
    #[br(magic = 0xcfu8)]
    MoveTargetArc {
        /// Signed displacement or position in native battle units, supplied by the stream.
        distance: i16,
        /// Signed displacement or position in native battle units, supplied by the stream.
        outward_height: i16,
        /// Signed displacement or position in native battle units, supplied by the stream.
        return_height: i16,
        /// Duration or delay in 30 Hz visual ticks, supplied by the stream.
        return_duration: u8,
        /// Duration or delay in 30 Hz visual ticks, supplied by the stream.
        outward_duration: u8,
    },
    /// Opcode 0xd0: Schedules target-relative movement with a selected vertical-step table.
    #[br(magic = 0xd0u8)]
    MoveTargetSteps {
        /// Signed displacement or position in native battle units, supplied by the stream.
        distance: i16,
        /// Authored selector byte interpreted by the consuming actor system.
        mode: u8,
    },
    /// Opcode 0xd1: Schedules a trajectory relative to the selected actor or target-mask center.
    #[br(magic = 0xd1u8)]
    MoveTarget {
        /// Signed displacement or position in native battle units, supplied by the stream.
        distance: i16,
        /// Signed native height parameter ignored by the linear movement callback.
        height: i16,
        /// Duration or delay in 30 Hz visual ticks, supplied by the stream.
        duration: u8,
    },
    /// Opcode 0xd4: Schedules signed vertical displacement.
    #[br(magic = 0xd4u8)]
    MoveY {
        /// Signed displacement or position in native battle units, supplied by the stream.
        distance: i16,
        /// Duration or delay in 30 Hz visual ticks, supplied by the stream.
        duration: u8,
    },
    /// Opcode 0xd5: Schedules a vertical phase followed by a target-relative return trajectory.
    #[br(magic = 0xd5u8)]
    MoveTargetRise {
        /// Signed displacement or position in native battle units, supplied by the stream.
        distance: i16,
        /// Signed displacement or position in native battle units, supplied by the stream.
        outward_height: i16,
        /// Signed displacement or position in native battle units, supplied by the stream.
        return_height: i16,
        /// Duration or delay in 30 Hz visual ticks, supplied by the stream.
        outward_duration: u8,
        /// Duration or delay in 30 Hz visual ticks, supplied by the stream.
        return_duration: u8,
    },
    /// Opcode 0xdf: Faces the target-mask center with a half-turn adjustment.
    #[br(magic = 0xdfu8)]
    FaceMaskCenter,
    /// Opcode 0xe3: Copies the acting actor's displayed X and Z into its home position.
    #[br(magic = 0xe3u8)]
    LatchActingHomeXZ,
    /// Opcode 0xe4: Moves opposite displayed facing by 0x204 native units.
    #[br(magic = 0xe4u8)]
    StepBackDouble,
    /// Opcode 0xe5: Computes facing from arrangement, actor side and target.
    #[br(magic = 0xe5u8)]
    FaceArrangement,
    /// Opcode 0xe9: Schedules target-relative movement using the actor's size setting.
    #[br(magic = 0xe9u8)]
    MoveTargetSize {
        /// Signed displacement or position in native battle units, supplied by the stream.
        distance: i16,
        /// Duration or delay in 30 Hz visual ticks, supplied by the stream.
        duration: u8,
    },
    /// Opcode 0xed: Moves along displayed facing by 0x204 native units.
    #[br(magic = 0xedu8)]
    StepForwardDouble,
    /// Opcode 0xf9: Copies base facing into displayed facing.
    #[br(magic = 0xf9u8)]
    RestoreFacing,
    /// Opcode 0xfa: Restores the actor's formation XYZ.
    #[br(magic = 0xfau8)]
    RestorePosition,
    /// Opcode 0xfb: Places the actor in front of the subject along the subject's approach facing.
    #[br(magic = 0xfbu8)]
    PlaceFromTarget {
        /// Signed distance in native battle units, scaled by the actor's model scale.
        distance: i16,
        /// Native Y position of the actor after placement.
        height: i16,
    },
    /// Opcode 0xfc: Faces the target subject to arrangement and action flags.
    #[br(magic = 0xfcu8)]
    FaceTarget,
    /// Opcode 0xfd: Sets actor XYZ in native battle coordinates.
    #[br(magic = 0xfdu8)]
    SetPosition {
        /// Signed displacement or position in native battle units, supplied by the stream.
        x: i16,
        /// Signed displacement or position in native battle units, supplied by the stream.
        y: i16,
        /// Signed displacement or position in native battle units, supplied by the stream.
        z: i16,
    },
}
