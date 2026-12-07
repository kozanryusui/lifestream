//! Defines the types of the snowboard tables that only the executable holds.
//!
//! `cargo run -p tools -- gen snowboard-tables` writes the statics of these
//! types to the `data` module. Coordinates are world units with Y pointing
//! down; angles use `0x1000` units per turn.

use lifestream_formats::TextureDepth;

/// Selects the rider state, which picks the handler, the animation script
/// and the per-state tables.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum RiderState {
    /// State `0`: frozen pose; also the middle result pose.
    #[default]
    Still = 0,
    /// State `1`: rides; turns, brakes, crouches or jumps on input.
    Ride = 1,
    /// State `2`: crouches; jump impulses and turns.
    Crouch = 2,
    /// State `3`: jumps without a held direction.
    Jump = 3,
    /// State `4`: jumps with right held.
    JumpRight = 4,
    /// State `5`: jumps with left held.
    JumpLeft = 5,
    /// State `6`: jumps off a lip above speed `0x400`.
    LipJump = 6,
    /// State `7`: lands from a jump and rides on.
    Land = 7,
    /// State `8`: stumbles with a spin to one side.
    Stumble = 8,
    /// State `9`: stumbles with a spin to the other side.
    StumbleMirrored = 9,
    /// State `10`: crashes; the velocity halves, then the rider falls.
    Crash = 10,
    /// State `11`: falls over.
    Fall = 11,
    /// State `12`: crashes back; the velocity halves and reverses.
    CrashBack = 12,
    /// State `13`: gets up facing the slope after a back crash.
    RecoverBack = 13,
    /// State `14`: crashes into a wall and recovers without the fall.
    WallCrash = 14,
    /// State `15`: gets up facing the slope after a fall.
    Recover = 15,
    /// State `16`: waits at the start; up with an impulse crouches.
    Start = 16,
    /// State `17`: carves left.
    CarveLeft = 17,
    /// State `18`: carves right.
    CarveRight = 18,
    /// State `19`: first of the random get-up poses after a fast crash.
    GetUpFirst = 19,
    /// State `20`: second of the random get-up poses after a fast crash.
    GetUpSecond = 20,
    /// State `21`: third of the random get-up poses after a fast crash.
    GetUpThird = 21,
    /// State `22`: brakes.
    Brake = 22,
    /// State `23`: spins after a fall from a left carve.
    SpinLeft = 23,
    /// State `24`: spins after a fall from a right carve.
    SpinRight = 24,
    /// State `25`: gets up after a slow crash.
    GetUpSlow = 25,
    /// State `26`: finish pose.
    FinishPose = 26,
    /// State `27`: result pose of the best score.
    ResultBest = 27,
    /// State `28`: Gold Saucer finish turn.
    FinishTurn = 28,
    /// State `29`: result pose of a poor score.
    ResultPoor = 29,
    /// State `30`: result pose of a good score or a new record.
    ResultGood = 30,
    /// State `31`: result pose of the worst score.
    ResultWorst = 31,
}

impl RiderState {
    /// Lists the states in state order.
    const ALL: [Self; 32] = [
        Self::Still,
        Self::Ride,
        Self::Crouch,
        Self::Jump,
        Self::JumpRight,
        Self::JumpLeft,
        Self::LipJump,
        Self::Land,
        Self::Stumble,
        Self::StumbleMirrored,
        Self::Crash,
        Self::Fall,
        Self::CrashBack,
        Self::RecoverBack,
        Self::WallCrash,
        Self::Recover,
        Self::Start,
        Self::CarveLeft,
        Self::CarveRight,
        Self::GetUpFirst,
        Self::GetUpSecond,
        Self::GetUpThird,
        Self::Brake,
        Self::SpinLeft,
        Self::SpinRight,
        Self::GetUpSlow,
        Self::FinishPose,
        Self::ResultBest,
        Self::FinishTurn,
        Self::ResultPoor,
        Self::ResultGood,
        Self::ResultWorst,
    ];

    /// Returns the state index `0..32` into the per-state tables and scripts.
    pub(crate) fn index(&self) -> usize {
        *self as usize
    }

    /// Decodes a state byte of an animation script; other values are none.
    pub(crate) fn from_raw(raw: u8) -> Option<Self> {
        Self::ALL.get(usize::from(raw)).cloned()
    }

    /// Reports whether the state is a jump.
    pub(crate) fn is_jump(&self) -> bool {
        matches!(
            self,
            Self::Jump | Self::JumpRight | Self::JumpLeft | Self::LipJump
        )
    }

    /// Reports whether the state is a crash that slows the rider.
    pub(crate) fn is_crash(&self) -> bool {
        matches!(self, Self::Crash | Self::CrashBack | Self::WallCrash)
    }
}

/// Selects the effect of a balloon that the rider pops.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BalloonType {
    /// Type `0`: one point.
    OnePoint,
    /// Type `1`: three points.
    ThreePoints,
    /// Type `2`: five points.
    FivePoints,
    /// Type `3`: shows the banner and starts the time attack.
    TimeAttack,
    /// Type `4`: shows the banner and doubles the acceleration.
    Boost,
}

impl BalloonType {
    /// Decodes a balloon type value of a spawn; other values are none.
    pub(crate) fn from_raw(raw: i32) -> Option<Self> {
        match raw {
            0 => Some(Self::OnePoint),
            1 => Some(Self::ThreePoints),
            2 => Some(Self::FivePoints),
            3 => Some(Self::TimeAttack),
            4 => Some(Self::Boost),
            _ => None,
        }
    }

    /// Returns the type index `0..=4` into the balloon point tables.
    pub(crate) fn index(&self) -> usize {
        match self {
            Self::OnePoint => 0,
            Self::ThreePoints => 1,
            Self::FivePoints => 2,
            Self::TimeAttack => 3,
            Self::Boost => 4,
        }
    }
}

/// Selects how the camera yaw follows the rider in a state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CameraYaw {
    /// Mode `0`: keeps the yaw.
    Keep,
    /// Mode `1`: follows the motion.
    FollowMotion,
    /// Mode `2`: follows the slope.
    FollowSlope,
}

/// Selects the response of a rider state to a wall hit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum WallResponse {
    /// Value `0xff`: ignores the wall.
    Ignore,
    /// Value `0xfe`: slows the rider by a quarter.
    Slow,
    /// Enters the state.
    State(RiderState),
}

/// Selects the effect of an object hit on the rider.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) enum HitResult {
    /// Value `0xff`: marks the touch only.
    Pass,
    /// Value `0`: stops the rider.
    #[default]
    Stop,
    /// Value `0x80`: [`RiderState::CrashBack`] while falling or below speed
    /// `0x281`, else [`RiderState::Stumble`].
    CrashBySpeed,
    /// Value `0x81`: [`RiderState::CrashBack`] at a quarter of the speed. Only a
    /// Gold Saucer object uses it.
    SlowCrash,
    /// Enters the state.
    State(RiderState),
}

/// Holds a ground segment: a 7 by 7 vertex grid and 72 triangles.
///
/// The first grid row continues the previous segment of the course.
#[derive(Debug)]
pub(crate) struct Segment {
    /// Segment type; [`JUNCTION`] marks a junction.
    pub kind: i16,
    /// Camera pitch term, multiplied by 3 in angle units.
    pub camera: i16,
    /// Bend of a curved segment: the local X offset of the curve center,
    /// positive for one direction, negative for the other, `0` for a
    /// straight segment.
    pub curve: i16,
    /// Arc length divisor of a curved segment in angle units.
    pub arc: i16,
    /// Vertices `x, y, z, w` in segment-local world units.
    ///
    /// The `w` words of vertices `0..=5` hold the tracking thresholds,
    /// vertex 6 the triangle search radius and vertices `8..=19` the wall
    /// angles.
    pub vertices: [[i16; 4]; 49],
    /// Vertex colors `0x00BBGGRR`.
    pub colors: [u32; 49],
    /// Triangles: three vertex indices and an attribute byte.
    pub triangles: [[u8; 4]; 72],
}

/// Segment type of a junction.
pub(crate) const JUNCTION: i16 = 3;

/// Holds a course definition: a run of steps with its links.
#[derive(Debug)]
pub(crate) struct Course {
    /// Steps in course order.
    pub steps: &'static [CourseStep],
    /// Initial locked flag; the Gold Saucer writes it at the course start.
    pub locked: u8,
    /// Parent course index, `-1` for none.
    pub parent: i8,
    /// Branch course indices after a junction.
    pub branches: [i8; 2],
}

/// Holds a course step: the segment and its placement.
#[derive(Debug)]
pub(crate) struct CourseStep {
    /// Index into the segment table.
    pub segment: u8,
    /// Step flags: [`GOAL`], [`GROUNDED`], [`NO_SPRAY`], [`FLAT_CAMERA`],
    /// [`DEEP_SNOW`] and [`LIP`].
    pub flags: u8,
    /// Segments drawn ahead of this step.
    pub draw: u8,
    /// Scenery: TMD object id in the low byte, attachments in the higher
    /// bytes; `0` draws six trees.
    pub scenery: u32,
    /// Segment heading in angle units.
    pub heading: i16,
    /// Segment origin in world units.
    pub origin: [i32; 3],
}

/// Step flag: the goal step.
pub(crate) const GOAL: u8 = 0x80;
/// Step flag: keeps a grounded rider on the ground (Gold Saucer).
pub(crate) const GROUNDED: u8 = 0x20;
/// Step flag: shows no snow spray.
pub(crate) const NO_SPRAY: u8 = 0x10;
/// Step flag: the camera keeps a flat pitch.
pub(crate) const FLAT_CAMERA: u8 = 0x8;
/// Step flag: deep snow lowers the story music.
pub(crate) const DEEP_SNOW: u8 = 0x4;
/// Step flag: a jump lip; a fast jump becomes the lip jump.
pub(crate) const LIP: u8 = 0x1;

/// Holds a skeleton bone.
#[derive(Debug)]
pub(crate) struct Bone {
    /// Frame of the bone offset, applied after the bone rotation (Q12 3x3,
    /// row-major).
    pub offset_frame: [i16; 9],
    /// Frame before the pose rotation (Q12 3x3, row-major).
    pub pre: [i16; 9],
    /// Frame after the pose rotation (Q12 3x3, row-major).
    pub post: [i16; 9],
    /// Bone whose position this bone's position starts from, `-1` for none.
    pub position_parent: i16,
    /// Bone whose rotation precedes this bone's rotation, `-1` for none.
    pub rotation_parent: i16,
    /// Bone length in world units times 8.
    pub length: i16,
    /// Nonzero when the bone has no offset.
    pub no_offset: i16,
}

/// Holds a model part of a rider: a TMD object attached to a bone.
#[derive(Debug)]
pub(crate) struct Part {
    /// TMD object id.
    pub object: i16,
    /// Draw kind of the object.
    pub kind: i16,
    /// Bone that rotates the part.
    pub rotation_bone: i16,
    /// Bone that places the part, `-1` for the root.
    pub position_bone: i16,
}

/// Holds a rider: skeleton, poses, parts and animation scripts.
#[derive(Debug)]
pub(crate) struct Rider {
    /// Skeleton bones; each pose holds a rotation triple per bone.
    pub bones: &'static [Bone],
    /// Pose angles, [`POSE_COUNT`] poses of a triple per bone, in angle units.
    pub poses: &'static [[i16; 3]],
    /// Root offset per pose in world units.
    pub roots: &'static [[f32; 3]],
    /// Model parts.
    pub parts: &'static [Part],
    /// Animation script per rider state: 64 commands of four bytes.
    pub scripts: &'static [[[u8; 4]; 64]; 32],
    /// Pose ids of the state handlers: carve start, brake start, left lean,
    /// right lean and brake end.
    pub state_poses: [u32; 5],
}

/// Poses per rider.
pub(crate) const POSE_COUNT: usize = 0xd1;

/// Holds a texture slot: a texture file mapped to a texture page region.
#[derive(Debug)]
pub(crate) struct TextureSlot {
    /// Texture member in the archive.
    pub name: &'static str,
    /// Texel color depth of the texture page.
    pub depth: TextureDepth,
    /// Texture page column (64 VRAM words each).
    pub page_x: u8,
    /// Texture page row (256 lines each).
    pub page_y: u8,
    /// Region start in texels of the texture page: U, V.
    pub origin: [u16; 2],
    /// Region size in texels: width, height.
    pub size: [u16; 2],
    /// Blend mode: `4` alpha test, `1` additive, `0` translucent.
    pub blend: u8,
}

/// Holds a menu layout of the pause and result menus.
#[derive(Debug)]
pub(crate) struct Menu {
    /// Label X in screen pixels (640 by 480).
    pub x: i16,
    /// First label Y in screen pixels.
    pub y: i16,
    /// Box left, top, width and height in screen pixels.
    pub frame: [i16; 4],
}

/// Holds a glyph of the snowboard font.
#[derive(Debug)]
pub(crate) struct Glyph {
    /// Texel origin: U, V.
    pub origin: [u8; 2],
    /// Size in texels: width, height.
    pub size: [u16; 2],
}

/// Holds a sky gradient band.
#[derive(Debug)]
pub(crate) struct SkyBand {
    /// Top offset in screen half-pixels below the horizon line.
    pub offset: i16,
    /// Height in screen half-pixels.
    pub height: i16,
    /// Top color: red, green, blue.
    pub top: [u8; 3],
    /// Bottom color: red, green, blue.
    pub bottom: [u8; 3],
}

/// Holds a HUD sprite: screen rectangle, texture rectangle and stream.
#[derive(Debug)]
pub(crate) struct HudSprite {
    /// Left, top, width and height in screen pixels (640 by 480).
    pub rect: [i32; 4],
    /// Texture coordinates: left, top, right, bottom.
    pub uv: [f32; 4],
    /// Texture: `0` `estamp0`, `1` `estamp1`.
    pub stream: u8,
}

/// Holds a course object template: the start values of a spawned object.
#[derive(Debug)]
pub(crate) struct Template {
    /// TMD object, `0` for none.
    pub model: u16,
    /// Attached TMD object, `0` for none.
    pub attachment: u16,
    /// Matrix scale exponent.
    pub shift: i16,
    /// Raw draw kind `0..=3`: flat, lit, textured or translucent.
    pub draw_kind: u32,
    /// Draw parameter.
    pub draw_param: u32,
    /// Hit radius in world units.
    pub radius: i16,
    /// Hit height above the object in world units.
    pub height: i16,
    /// Split height of the low hit results in world units.
    pub split: i16,
    /// Hit result per hit: low, high, low fast, high fast.
    pub results: [HitResult; 4],
    /// Rotation `x, y, z` in angle units.
    pub rotation: [i16; 3],
    /// Position in Q12 world units; spawners replace it.
    pub position: [i32; 3],
    /// Rest height in Q12 world units.
    pub rest: i32,
    /// Behaviour, `None` for a static object.
    pub behaviour: Option<Behaviour>,
    /// Behaviour parameters.
    pub params: [i32; 4],
}

/// Holds the step event of global course steps.
#[derive(Debug)]
pub(crate) struct StepEvent {
    /// Spawns of the first call.
    pub spawns: &'static [Spawn],
    /// Check of every call.
    pub check: StepCheck,
}

/// Holds a spawn of a step event.
#[derive(Debug)]
pub(crate) struct Spawn {
    /// Spawner that creates and places the objects of the spawn.
    pub spawner: Spawner,
    /// Condition of the spawn.
    pub condition: Condition,
    /// Spawner arguments: rotation or model offset, then kind or flags.
    pub args: [i32; 2],
    /// Placement record.
    pub placement: Placement,
}

/// Names the placement record of a spawn.
#[derive(Debug)]
pub(crate) enum Placement {
    /// No record.
    None,
    /// Gold Saucer record: rotation, offset `x, y, z` from the step origin
    /// in world units, then spawner values.
    Shorts(&'static [i16]),
    /// Story record: Q12 world position, then spawner values.
    Ints(&'static [i32]),
    /// Offset from the step origin in world units.
    Offset([i32; 3]),
}

/// Names the condition of a spawn.
#[derive(Debug)]
pub(crate) enum Condition {
    /// Always spawns.
    Always,
    /// Spawns when the best score of a course exceeds a score.
    BestScoreAbove(usize, u8),
    /// Spawns while a course definition is locked.
    Locked(usize),
    /// Spawns in a time attack when the course's best time is under a
    /// limit in milliseconds.
    FastRecord(usize, u32),
    /// Spawns when the total score exceeds a score.
    TotalScoreAbove(i16),
}

/// Names the check of a step event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum StepCheck {
    /// No check.
    None,
    /// Starts the clock of a Gold Saucer course when the rider enters the
    /// step.
    CourseStart(i16),
    /// Crashes a rider that jumps into a Gold Saucer lip too high.
    JumpCrash,
    /// Crashes a rider that falls too far on a Gold Saucer step.
    GoldDrop,
    /// Crashes a rider that jumps into a story lip too high.
    StoryJumpCrash,
    /// Crashes a rider that falls too far on a story step.
    StoryDrop,
    /// Crashes a rider that falls more than the drop height of its triangle
    /// pair, counted from a first triangle.
    TableDrop(i16),
}

/// Names the spawner of a step event spawn.
///
/// Gold Saucer spawners place at the step origin plus the record offset;
/// story spawners place at the record's world position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Spawner {
    /// Gold Saucer balloon; time attack shows only boost balloons.
    Balloon,
    /// Static prop with its model and attachment from the record.
    Prop,
    /// Bouncing ball.
    Bouncer,
    /// Sign board.
    Sign,
    /// Rider that crosses the course.
    Crosser,
    /// Tree that falls backward.
    TreeBack,
    /// Tree that falls forward.
    TreeFront,
    /// Rider that chases the player.
    Chaser,
    /// Object that breaks into pieces.
    Breakable,
    /// Skater that crosses the course.
    Skater,
    /// Racer that chases the player.
    Racer,
    /// Gold Saucer post that keeps its template model.
    Post,
    /// Pole that falls aside.
    Pole,
    /// Object that circles a point.
    Circler,
    /// Object that bobs up and down.
    Bobber,
    /// Gold Saucer flag whose model is `0xb2` plus the record kind.
    Flag,
    /// Tree that falls when the rider comes near.
    Faller,
    /// Barrier whose record size selects the narrow or wide model.
    Barrier,
    /// Two-part object that turns around its center.
    Orbiter,
    /// Story tree that falls when the rider comes near.
    StoryFaller,
    /// Story post with model `0x103`, turned to `0x238`.
    StoryPost,
    /// Story marker whose model is `0x101` plus the record value.
    StoryMarker,
    /// Story snowman whose model and turn come from the record.
    Snowman,
    /// Story sign with model `0xea` plus the kind; kind `2` hops, others stand.
    StorySign,
    /// Icicle that drops from a slope.
    Icicle,
    /// Story bush whose model and turn come from the record.
    Bush,
    /// Story balloon whose record kind sets its points and colors.
    StoryBalloon,
    /// Rolling snow lump.
    Avalanche,
    /// Penguin that waits and walks.
    PenguinWait,
    /// Static story prop.
    StoryProp,
    /// Story flag whose model is `0xea` plus the record kind.
    StoryFlag,
    /// Story object that breaks into pieces.
    StoryBreakable,
    /// Penguin that walks between two points.
    Penguin,
    /// Story pole whose model is `0xed` plus the record kind.
    StoryPole,
    /// Row of four trees at fixed offsets.
    TreeRow,
    /// Plays a sound: channel and sound id.
    Sound,
}

/// Names a course object behaviour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Behaviour {
    /// Waits for a hit; a fast hit throws the sign.
    SignStand,
    /// Fades out after a second and frees the object.
    FadeOut,
    /// Flies up and falls until it passes its rest height.
    SignFly,
    /// Waits for a hit; a fast hit shakes the flag.
    FlagStand,
    /// Shakes and fades out.
    FlagShake,
    /// Waits until the rider comes near, then crosses.
    CrosserWait,
    /// Crosses the course; a hit throws the crosser.
    CrosserRide,
    /// Falls after a hit and leaves debris.
    CrosserFall,
    /// Tumbles away and fades out.
    Tumble,
    /// Spins its model frames and fades after a hit.
    DebrisSpin,
    /// Leaves the course and falls.
    CrosserLeave,
    /// Waits until the rider comes near, then chases.
    ChaserWait,
    /// Chases the rider along the course.
    ChaserRide,
    /// Jumps off the course.
    ChaserJump,
    /// Waits until the rider comes near, then crosses.
    SkaterWait,
    /// Crosses the course; a hit throws the skater.
    SkaterRide,
    /// Falls after a hit and lands on the ground.
    ThrownFall,
    /// Flies away and fades out.
    DebrisFly,
    /// Waits until the rider comes near, then races.
    RacerWait,
    /// Races the rider along the course.
    RacerRide,
    /// Jumps off the course.
    RacerJump,
    /// Waits for a hit; a fast hit breaks the object.
    BreakableStand,
    /// Flies away and fades out.
    ShardFly,
    /// Blinks its model after a second.
    PartBlink,
    /// Waits, then launches its linked parts.
    PartPop,
    /// Waits for a hit after the launch.
    PartPopped,
    /// Fades out with its linked part.
    PartFade,
    /// Hops toward the rider and lands.
    PartHop,
    /// Slides away and lands.
    PartSlide,
    /// Falls after a hit and lands.
    WaddlerFall,
    /// Walks along its heading until it leaves the course.
    WaddlerWalk,
    /// Turns around its center with its rider.
    OrbiterSpin,
    /// Flies away after a hit.
    OrbiterFly,
    /// Rests, then bounces.
    BouncerRest,
    /// Falls back to its rest height.
    BouncerFall,
    /// Flies away after a hit.
    BouncerFly,
    /// Floats; a touch collects the balloon.
    BalloonFloat,
    /// Rises and fades out.
    BalloonRise,
    /// Shows the time attack banner for a second.
    TimeAttackBanner,
    /// Shows the boost banner for a second.
    BoostBanner,
    /// Waits for a hit; a fast hit fells the tree.
    TreeBackStand,
    /// Falls backward.
    TreeBackFall,
    /// Waits for a hit; a fast hit fells the tree.
    TreeFrontStand,
    /// Falls forward.
    TreeFrontFall,
    /// Waits for a hit and fades out.
    PostStand,
    /// Waits for a hit; a fast hit fells the pole.
    PoleStand,
    /// Falls to one side.
    PoleFallLeft,
    /// Falls to the other side.
    PoleFallRight,
    /// Circles its center.
    CircleRide,
    /// Flies away after a hit.
    KnockedFly,
    /// Bobs up and down.
    BobRide,
    /// Waits until the rider comes near.
    FallerWait,
    /// Falls to its rest height.
    FallerFall,
    /// Rests and fades out.
    FallerRest,
    /// Waits for a hit; a fast hit shakes the flag.
    StoryFlagStand,
    /// Shakes and fades out.
    StoryFlagShake,
    /// Fades out after a second; the waving flag model sways.
    StoryFadeOut,
    /// Waits for a hit and fades out.
    StoryPoleStand,
    /// Waits for a hit; a fast hit breaks the object.
    StoryBreakableStand,
    /// Flies away and fades out.
    StoryShardFly,
    /// Fades out after a second.
    StoryShardFade,
    /// Pulses; a fast hit throws the snowman.
    SnowmanStand,
    /// Flies until it passes its rest height.
    SnowmanFly,
    /// Pulses and fades out.
    SnowmanFade,
    /// Pulses; a fast hit throws the bush.
    BushStand,
    /// Waits for a hit and fades out.
    StoryPostStand,
    /// Fades out after a second.
    StoryPostFade,
    /// Floats; a touch collects the balloon.
    StoryBalloonFloat,
    /// Rises and fades out.
    StoryBalloonRise,
    /// Waits for a hit; a fast hit fells the tree.
    StoryTreeStand,
    /// Falls forward.
    StoryTreeFall,
    /// Rests and fades out.
    StoryTreeRest,
    /// Walks between two points.
    PenguinWalk,
    /// Turns around at a walk end.
    PenguinTurn,
    /// Flies after a fast hit.
    PenguinKicked,
    /// Fades out after a hit.
    PenguinFade,
    /// Waits until the rider passes, then walks.
    PenguinWaitStand,
    /// Walks toward its turn point.
    PenguinApproach,
    /// Turns to face the course.
    PenguinFace,
    /// Hops in place.
    PenguinHop,
    /// Stands still.
    PenguinIdle,
    /// Spins and hops.
    PenguinSpin,
    /// Waits until the rider comes near.
    StoryFallerWait,
    /// Falls to its rest height.
    StoryFallerFall,
    /// Rests and fades out.
    StoryFallerRest,
    /// Waits, then rolls down.
    AvalancheWait,
    /// Rolls and bounces down the slope.
    AvalancheRoll,
    /// Waits, then drops.
    IcicleWait,
    /// Falls and spins.
    IcicleFall,
    /// Waits for a hit; a fast hit throws the sign.
    StorySignStand,
    /// Flies until it passes its rest height.
    StorySignFly,
    /// Fades out after a second.
    StorySignFade,
    /// Hops in place.
    StorySignHop,
}
