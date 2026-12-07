//! Declares the record types of the chocobo race tables in [`crate::data`].
//!
//! The executable holds these tables; `tools gen chocobo-tables` writes them
//! as typed statics.

/// Describes a model instance of a course.
pub(crate) struct ModelInstance {
    /// Skeleton member of `chocobo.lgp`.
    pub skeleton: &'static str,
    /// Animation members in animation id order.
    pub animations: &'static [&'static str],
    /// Whether the model draws with additive blending.
    pub additive: bool,
}

/// Holds a camera preset of a watched race.
///
/// The meaning of [`Self::values`] depends on [`Self::mode`]; the camera
/// module names them.
pub(crate) struct CameraPreset {
    /// Camera mode: `0` follow, `1` fixed eye, `2` course rig, `3` circle.
    pub mode: u8,
    /// Mode parameter: the target choice of mode `1`, the rig speed of mode `2`.
    pub parameter: u8,
    /// Mode values in course units, waypoints or divisors.
    pub values: [i16; 9],
}

/// Holds the start state of an animated course object.
pub(crate) struct CourseObject {
    /// Position in course units.
    pub position: [i16; 3],
    /// Whether the animation restarts at the end instead of holding the last frame.
    pub looped: bool,
    /// Frame step per race frame; triggers set it to `1` or `-1`.
    pub step: i16,
    /// Start frame.
    pub frame: i16,
    /// Rotation X, Y, Z in `256` units per turn.
    pub rotation: [u8; 3],
    /// Model instance index of the course.
    pub instance: u8,
}

/// Holds a sound command that a waypoint triggers.
pub(crate) struct SoundTrigger {
    /// Sound command id.
    pub command: u16,
    /// Command arguments.
    pub arguments: [u16; 6],
}

/// Holds the speed ranges of the other runners in a race class.
pub(crate) struct ClassStats {
    /// Lowest dash speed.
    pub dash_base: i16,
    /// Random dash speed range above the base.
    pub dash_range: i16,
    /// Lowest run speed; also the lowest stamina.
    pub run_base: i16,
    /// Random run speed range above the base.
    pub run_range: i16,
}

/// Holds a prize candidate of a race class.
pub(crate) struct PrizeCandidate {
    /// Prize slot, an index into [`crate::data::PRIZE_ITEMS`].
    pub slot: u8,
    /// Whether the candidate exists only from game progress `1000` on.
    pub later_discs_only: bool,
    /// Whether the candidate is a top prize; at most one per race.
    pub top: bool,
}

/// Holds the ticket cell of a runner pair.
pub(crate) struct TicketCell {
    /// Lower runner index of the pair.
    pub first: i16,
    /// Higher runner index of the pair.
    pub second: i16,
    /// Grid column `0..=4`.
    pub column: i16,
    /// Grid row `0..=2`.
    pub row: i16,
}

/// Holds a screen sprite of the HUD, the ticket screen or the result screen.
///
/// Positions and sizes use HUD pixels: the 320 by 232 race frame with the
/// origin at the top-left corner.
pub(crate) struct HudSprite {
    /// Screen stream that selects the texture and the blending.
    pub stream: u8,
    /// Top-left corner in HUD pixels.
    pub position: [u16; 2],
    /// Width and height in HUD pixels.
    pub size: [u16; 2],
    /// Top-left texture coordinate as fractions of the texture size.
    pub uv: [f32; 2],
    /// Texture extent as fractions of the texture size.
    pub uv_size: [f32; 2],
    /// Depth `0..=1`; smaller values draw in front.
    pub depth: f32,
}
