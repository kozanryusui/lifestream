//! Defines Landscaper's rock projectile, blast, raised ground and ground breakup.
//!
//! [`Landscaper`] runs a timeline for the whole invocation. A projectile flies
//! from Yuffie to the recipients' center and leaves smoke and bouncing rocks. A
//! ring and a blast dome flash at the center. The arena below the center is
//! captured into an image, drawn on a ground mesh that rises into hills, and
//! then breaks into flying triangles. The recipients ride the hills, jump and
//! land; each result appears when its recipient lands. The actor stream owns
//! Yuffie's motion.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 32..=41 | Moves the projectile a tenth of the way to the center per frame, births two smoke sprites and a rock at it per frame, shakes the camera focus for six frames and plays sound `0x175` at Yuffie. |
//! | 42 | Starts the 15-frame `RING` and `BAKUHA` meshes and the two-frame white flash, shakes the camera focus for 40 frames and plays sound `0xfa`. |
//! | 56 | Captures the arena image below the center. |
//! | 57..=86 | Raises the captured ground mesh into hills, births three rising smoke sprites per frame at its vertices and lifts the recipients onto the hills. Plays sound `0x1ac` at age 57. |
//! | 87..=106 | Breaks the ground mesh into triangles; the recipients jump and fall. Plays sound `0x152` at age 87. |
//! | 86 + n | Reveals a recipient's result and plays sound `0x149` at it on landing visit `n`. |
//! | 111 | Ends the effect, or later when a recipient lands later. |
//!
//! # Center
//!
//! The center lies on the ground at native X zero and the midpoint of the
//! recipients' native placement Z range, in world axes. The ground mesh is the `LIMIT2/GAISEI` receiver: 69 vertices
//! and 112 textured triangles in [`data::GROUND`]. Its weight-one shape is
//! [`HILLS`]. The texture coordinates map the mesh's native X/Z linearly into
//! a 256x256 image: `u = 160 + x * 96 / 2445` and `v = 128 - z * 128 / 2652`.
//! The capture therefore looks straight down on the arena so that each vertex
//! samples the ground below it.
//!
//! # Ground mesh
//!
//! On receiver frame `a` in `0..30` the mesh draws the pose written after frame
//! `a - 1`: `initial + (hills - initial) * (a - 1) / 30`, with frame 0 drawing
//! the initial pose. After each draw every recipient's native Y becomes the
//! absolute Y of its nearest vertex by X/Z distance from the center. From frame 30 the
//! 29/30 pose breaks into triangles for 20 frames. Each triangle starts with
//! native velocity `(0, -300 + 2 * (r % 100), 0)` turned by random native X and
//! Z angles in `-400..400`, gains native gravity `20` per frame and turns by
//! native `400` around X, then `200` around Y per frame. A triangle that falls
//! below its start height reflects its vertical velocity. The triangles draw
//! additively with gray `(50 - a) * 16`, whose low byte wraps on frames 30..=34.
//!
//! # Landing
//!
//! From receiver frame 30 each recipient starts at height `Y0` with native
//! velocity `-40`, which grows by `10` per frame. After `n` landing visits its
//! height is `Y0 + 5 * n * n - 45 * n`. The first visit that reaches its
//! placement height clamps the height to it and reveals the result.
//!
//! Native `(x, y, z)` converts to Bevy `(x, -y, -z) * 0.01`; native speed per
//! frame converts to Bevy units per second by `* 0.01 * 30`.
//!
//! # Differences from the original
//!
//! - The triangle launch velocities sample a box that spans the original's
//!   randomly turned vertical vector instead of turning it (randomness details).
//!
//! The original also lifts and lands the actor slots that are not result
//! recipients. Landscaper strikes every opponent, and the hills' outer vertices
//! lie on the ground, so the other actors keep their height.

mod data;

use crate::native::{acceleration, velocity_vec, world};
use lifestream_battle::authoring::{color, BATTLE_RATE};
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::{palette_row, EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{angular_rate, spin_rate};
use lifestream_battle::authoring::{
    asset::{
        EffectAsset, LmdGeometry, LmdSource, MeshSource, QuadSource, ShapeSource, SpriteFrames,
        SpriteSource, SpriteTextures,
    },
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ActorSlot, AnchorSlot, CameraOffset, CameraRecipe, CaptureRecipe, CaptureSlot,
        CaptureSubject, CaptureView, EffectAnchor, EffectOperation, FragmentFade, FragmentFloor,
        FragmentLaunch, FragmentRecipe, FragmentSnapshot, FrameHeading, FrameRecipe, FrameSlot,
        MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample, MeshTexture,
        ParticleDistribution, ParticleIntegrator, ParticleRecipe, ParticleResponse, PointSelection,
        ScalarCurve, ScreenOrigin, SoundRecipe, SpinOrder, SpriteAssetId, SpriteChoice,
        SpriteColor, SpritePlayback, SpriteRecipe, SpriteRotation, SpriteScale, StageCoincident,
        StageFollow, StageHinge, StageOrigin, StagePhase, StageRecipe, StageSelection,
        VectorSpread, VisualSlot,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_render::model::ModelDepth;

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::borrow::Cow;

const PROJECTILE_SOUND: u16 = 0x175;
const BLAST_SOUND: u16 = 0xfa;
const RISE_SOUND: u16 = 0x1ac;
const BREAKUP_SOUND: u16 = 0x152;

/// Declares the blast meshes, the sprite banks, the ground mesh, the flash quad and the dispatch entry.
pub(crate) static LANDSCAPER: EffectScript = EffectScript {
    name: "landscaper",
    assets: &[
        // Both descriptors use native multiplier 100 before world-unit conversion.
        EffectAsset::Mesh(MeshSource {
            scale: 100.0,
            ..MeshSource::new(
                BAKUHA,
                "ff7/data/battle/bakuha.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 100.0,
            ..MeshSource::new(
                RING,
                "ff7/data/battle/ring.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Sprite(SpriteSource::new(
            B_EXPLD,
            "ff7/data/battle/b_expld.s",
            SpriteTextures::Single("ff7/data/battle/gaisei00.tex"),
            SpriteFrames::Range { start: 0, end: 5 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource {
            palette: palette_row(0x7848),
            ..SpriteSource::new(
                SMOKE_1,
                "ff7/data/battle/limit2/gaisei/smoke_1.s",
                SpriteTextures::Single("ff7/data/battle/gaisei00.tex"),
                SpriteFrames::Range { start: 0, end: 8 },
                EffectBlend::Additive,
            )
        }),
        EffectAsset::Sprite(SpriteSource {
            palette: palette_row(0x78c8),
            ..SpriteSource::new(
                IWA,
                "ff7/data/battle/iwa.s",
                SpriteTextures::Single("ff7/data/battle/gaisei00.tex"),
                SpriteFrames::Range { start: 0, end: 3 },
                EffectBlend::Additive,
            )
        }),
        EffectAsset::Lmd(LmdSource {
            asset: MeshAssetId(GROUND),
            mesh: LmdGeometry::Table(&data::GROUND),
            // Texture coordinates address the 256x256 capture page.
            uv_size: Some(UVec2::splat(256)),
            held_quads: 0,
            texture: None,
            shape: Some(ShapeSource::Positions(&HILLS)),
            scale: 1.0,
            blend: EffectBlend::Opaque,
            depth: ModelDepth::Automatic,
            palette: 0,
        }),
        EffectAsset::Quad(QuadSource::viewport(
            MeshAssetId(FLASH_QUAD),
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&LANDSCAPER_START),
};

/// Supplies the state cloned at each Landscaper invocation.
static LANDSCAPER_START: Landscaper = Landscaper {
    landings: Vec::new(),
    center: 0,
};

/// Flies the projectile, raises and breaks the ground and lands each recipient.
#[derive(Clone)]
struct Landscaper {
    /// Lists each lifted recipient and the age that reveals its result, filled at [`RECEIVER_AGE`].
    landings: Vec<(usize, u32)>,
    /// Native Z of the center, set at age 0.
    center: i32,
}

/// Identifies the `BAKUHA` blast dome mesh.
const BAKUHA: usize = 0;

/// Identifies the `RING` mesh.
const RING: usize = 1;

/// Identifies the `B_EXPLD` smoke bank.
const B_EXPLD: usize = 2;

/// Identifies the `SMOKE_1` smoke bank.
const SMOKE_1: usize = 3;

/// Identifies the `IWA` rock bank.
const IWA: usize = 4;

/// Identifies the ground mesh.
const GROUND: usize = 5;

/// Identifies the white flash quad.
const FLASH_QUAD: usize = 6;

/// Defines the number of ground mesh vertices.
const VERTICES: usize = 69;

/// Defines the age that starts the projectile.
const PROJECTILE_AGE: u32 = 32;

/// Defines the projectile's flight in battle frames.
const PROJECTILE_TICKS: u32 = 10;

/// Defines the first age that shows the projectile's focus offsets.
const PROJECTILE_FOCUS_AGE: u32 = PROJECTILE_AGE + 1;

/// Defines the age that starts the blast meshes and the flash.
const BLAST_AGE: u32 = 42;

/// Defines the first age that shows the blast's focus offsets.
const BLAST_FOCUS_AGE: u32 = BLAST_AGE + 1;

/// Defines the age that captures the arena image.
const CAPTURE_AGE: u32 = 56;

/// Defines the age of the ground mesh's first frame.
const RECEIVER_AGE: u32 = 57;

/// Defines the number of ground mesh frames that raise the hills.
const RAISE_TICKS: u32 = 30;

/// Defines the number of ground mesh frames that break the mesh.
const BREAK_TICKS: u16 = 20;

/// Defines the age at which the effect ends unless a recipient lands later.
const RETURN_AGE: u32 = 111;

/// Defines the blast mesh lifetime in battle frames.
const BLAST_TICKS: u16 = 15;

/// Defines the rock lifetime in battle frames.
const ROCK_TICKS: usize = 30;

/// Defines the center frame slot.
const CENTER: usize = 0;

/// Defines the anchor slot of the projectile's start point.
const LAUNCH: usize = 0;

/// Defines the anchor slot of the projectile's target point.
const TARGET: usize = 1;

/// Defines the ground mesh's visual slot.
const GROUND_VISUAL: usize = 0;

/// Lists the actor slots that a staging can select, one per bound actor.
static ACTOR_SLOTS: [ActorSlot; 10] = [
    ActorSlot(0),
    ActorSlot(1),
    ActorSlot(2),
    ActorSlot(3),
    ActorSlot(4),
    ActorSlot(5),
    ActorSlot(6),
    ActorSlot(7),
    ActorSlot(8),
    ActorSlot(9),
];

/// Lists the ground mesh's hill pose: native vertex positions in geometry vertex order.
static HILLS: [[i16; 3]; VERTICES] = [
    [-2445, 0, 0],
    [0, 0, 2652],
    [2445, 0, 0],
    [0, 0, -2636],
    [0, -1156, 0],
    [-2266, 0, -1222],
    [-1222, 0, -2445],
    [-1222, -674, 0],
    [-1222, 0, 2445],
    [-2240, 0, 1222],
    [0, -1687, 1222],
    [2252, 0, 1222],
    [1222, 0, 2445],
    [1222, -1105, 0],
    [0, -676, -1222],
    [1222, 0, -2445],
    [2235, 0, -1222],
    [1222, -519, -1222],
    [1222, -414, 1222],
    [-1222, -273, 1222],
    [-1012, -1717, -937],
    [-611, 0, -2636],
    [-1012, -1717, -1548],
    [-1833, 0, -1222],
    [-2445, 0, -611],
    [-1222, -1461, -611],
    [-408, -1154, -1282],
    [-2445, 0, 611],
    [-1833, -401, 0],
    [-1833, -860, 1222],
    [-1222, -398, 1833],
    [-611, 0, 2652],
    [-611, -1947, 1222],
    [-1222, -860, 611],
    [-611, -912, 0],
    [611, 0, 2652],
    [0, -363, 1833],
    [1222, -974, 2063],
    [1833, -32, 1222],
    [2445, 0, 611],
    [1222, -991, 611],
    [611, -901, 1452],
    [0, -1570, 611],
    [2445, 0, -611],
    [1833, -1105, 0],
    [1833, -235, -1222],
    [1222, -1217, -1833],
    [0, -474, -1833],
    [611, 0, -2636],
    [611, -1166, -1222],
    [1222, -694, -611],
    [611, -773, 0],
    [0, -1156, -611],
    [611, -757, -611],
    [611, -1210, -1833],
    [1833, 0, -1833],
    [1833, -298, -611],
    [611, -570, 611],
    [1833, -1171, 611],
    [1833, 0, 1833],
    [611, -1010, 2063],
    [-611, -1624, 611],
    [-611, -901, 1833],
    [-1833, 0, 1833],
    [-1833, -923, 611],
    [-611, -1156, -611],
    [-1833, -1037, -611],
    [-1833, 0, -1833],
    [-400, -1717, -1548],
];

/// Returns vertex `index`'s native position after receiver frame `frame` writes it.
///
/// The position is `initial + (hills - initial) * frame / 30`, truncated toward zero.
fn vertex(index: usize, frame: u32) -> Option<[i32; 3]> {
    let initial = data::GROUND_POSITIONS.get(index)?;
    let hills = HILLS.get(index)?;
    let frame = frame.min(RAISE_TICKS) as i32;
    Some([0, 1, 2].map(|axis| {
        let start = i32::from(initial[axis]);
        start + (i32::from(hills[axis]) - start) * frame / RAISE_TICKS as i32
    }))
}

/// Returns the center frame: world axes on the ground at native X zero and native Z `z`.
fn center_frame(z: i32) -> FrameRecipe {
    FrameRecipe {
        slot: FrameSlot(CENTER),
        // The world-axis mask zero moves the origin to the world origin.
        origin: EffectAnchor::INVOCATION,
        axes: Vec3::ZERO,
        heading: FrameHeading::Direction(Vec3::Z),
        // Native Z is Bevy -Z at 0.01.
        offset: Vec3::new(0.0, 0.0, -z as f32 * BATTLE_SCALE),
        reach: None,
        floor: false,
    }
}

/// Defines the arena capture that looks straight down on the center.
///
/// The view maps a center-local native point `p` to
/// `Rx(0x400) * diag(0xc00, 0x1000, 0x1000) * p / 0x1000 + (0, 0, 0x2800)`:
/// view `(0.75 x, -z, y + 10240)`, with world X compressed to three quarters.
/// The 256x256 image uses the battle field of view at focal length `0x200`,
/// `2 * atan(120 / 512)`, with square pixels.
const CAPTURE: CaptureRecipe = CaptureRecipe {
    slot: CaptureSlot(0),
    view: CaptureView::Native {
        anchor: EffectAnchor::frame(CENTER, Vec3::ZERO),
        matrix: Mat3::from_cols(
            Vec3::new(0.75, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(0.0, -1.0, 0.0),
        ),
        translation: Vec3::new(0.0, 0.0, 10240.0),
        // 2 * atan(120 / 512) radians.
        fov: 0.460_44,
    },
    subject: CaptureSubject::Arena(0),
    key: false,
    size: UVec2::new(256, 256),
    ticks: 60,
};

/// Returns the camera focus offsets of a perturbation in Bevy world units.
///
/// `native` lists native focus Y offsets per frame; native Y converts to Bevy `-y * 0.01`.
fn focus_shake(native: impl Iterator<Item = i32>) -> CameraRecipe {
    let samples: Vec<_> = native
        .map(|y| CameraOffset {
            eye: Vec3::ZERO,
            focus: Vec3::new(0.0, -y as f32 * BATTLE_SCALE, 0.0),
            turn: Quat::IDENTITY,
        })
        .collect();
    CameraRecipe {
        ticks: samples.len() as u16,
        samples: Cow::Owned(samples),
    }
}

/// Returns a smoke sprite birth from `bank` with palette row `palette` at `anchor`, rising at `rise` Bevy units per second.
///
/// Smoke draws at Q12 scale `0x2000` and plays its bank once.
fn smoke(bank: usize, palette: u8, anchor: EffectAnchor, rise: f32) -> ParticleRecipe {
    ParticleRecipe {
        sprite: SpriteRecipe {
            assets: SpriteChoice::Fixed(SpriteAssetId(bank)),
            palettes: SpriteChoice::Fixed(palette),
            anchor,
            // Native Q12 scale 0x2000 is 2.
            scale: SpriteScale::uniform(2.0),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: Vec3::ZERO },
            velocity: VectorSpread::Fixed {
                value: Vec3::new(0.0, rise, 0.0),
            },
        },
        ..ParticleRecipe::DEFAULT
    }
}

/// Lists the rock colors: raw grey 128 through age 22, then `16 * (30 - age)`.
static ROCK_COLORS: [Vec4; ROCK_TICKS] = rock_colors();

/// Builds the rock color list.
const fn rock_colors() -> [Vec4; ROCK_TICKS] {
    let mut colors = [Vec4::ONE; ROCK_TICKS];
    let mut age = 23;
    while age < ROCK_TICKS {
        let level = color::modulation((16 * (30 - age)) as i32);
        colors[age] = Vec4::new(level, level, level, 1.0);
        age += 1;
    }
    colors
}

/// Returns a rock birth on the ground below `anchor`.
///
/// The rock leaves at native planar speed 100 along a random angle and native
/// vertical speed `-100..=-299`, falls with native gravity 20 per frame and
/// bounces without loss.
fn rock(context: &mut EffectContext, anchor: EffectAnchor) -> ParticleRecipe {
    let angle = context.random.random_range(0..0x1000_u16) as f32 * Angle::RADIANS_PER_UNIT;
    let rise = f32::from(context.random.random_range(100..300_u16));
    // Native velocity per frame is (100 cos, -rise, 100 sin).
    let velocity = velocity_vec(Vec3::new(100.0 * angle.cos(), -rise, 100.0 * angle.sin()));
    ParticleRecipe {
        sprite: SpriteRecipe {
            assets: SpriteChoice::Fixed(SpriteAssetId(IWA)),
            palettes: SpriteChoice::Fixed(3),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Random(&[0, 1, 2]),
                ticks: ROCK_TICKS as u16,
            },
            color: SpriteColor::Steps(&ROCK_COLORS),
            anchor: anchor.ground(),
            // Native billboard half scale 0x800 is 0.5.
            scale: SpriteScale::uniform(0.5),
            // The roll grows by 0x200 per frame.
            rotation: SpriteRotation {
                speed: angular_rate(0x200 as f32),
                ..SpriteRotation::DEFAULT
            },
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: Vec3::ZERO },
            velocity: VectorSpread::Fixed { value: velocity },
        },
        // Native gravity 20 per frame squared points down.
        acceleration: acceleration(IVec3::new(0, 20, 0)),
        response: ParticleResponse::Plane {
            height: 0.0,
            restitution: 1.0,
        },
        integrator: ParticleIntegrator::PositionFirst,
        ..ParticleRecipe::DEFAULT
    }
}

/// Returns a blast mesh clip whose Q12 scale on frame `a` is `scale(a)`.
///
/// A black tint with Q12 interpolation `256 * a` sets the control byte to
/// `255 - 16 * a`, so the source color fades over the 15 frames.
fn blast(mesh: usize, scale: impl Fn(i32) -> i32) -> MeshRecipe {
    let samples: Vec<_> = (0..i32::from(BLAST_TICKS))
        .map(|age| MeshSample {
            transform: Transform::from_scale(Vec3::splat(Q12(scale(age)).to_f32())),
            display_mix: color::keep(color::inverse_level(256 * age)),
            ..MeshSample::IDENTITY
        })
        .collect();
    MeshRecipe {
        mesh: MeshAssetId(mesh),
        anchor: EffectAnchor::frame(CENTER, Vec3::ZERO),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Returns the raised ground clip: frame `a` draws the pose written after frame `a - 1`.
fn raised() -> MeshRecipe {
    let samples: Vec<_> = (0..RAISE_TICKS)
        .map(|age| MeshSample {
            shape: age.saturating_sub(1) as f32 / RAISE_TICKS as f32,
            ..MeshSample::IDENTITY
        })
        .collect();
    MeshRecipe {
        mesh: MeshAssetId(GROUND),
        texture: MeshTexture::Capture(CaptureSlot(0)),
        anchor: EffectAnchor::frame(CENTER, Vec3::ZERO),
        animation: MeshAnimation::Samples(samples.into()),
        visual: Some(VisualSlot(GROUND_VISUAL)),
        ..MeshRecipe::DEFAULT
    }
}

/// Lists the fracture intensity for each breakup frame.
///
/// Receiver frame `30 + e` draws textured gray `(50 - (30 + e)) * 16` in its
/// low byte, so frames 30..=34 give 64, 48, 32, 16, 0 and frame 35 gives 240;
/// gray `g` modulates the image by `min(2g, 255) / 255`.
static FRACTURE_INTENSITY: [f32; BREAK_TICKS as usize] = {
    let mut intensity = [0.0; BREAK_TICKS as usize];
    let mut frame = 0;
    while frame < BREAK_TICKS as usize {
        let gray = ((20 - frame) * 16) & 0xff;
        intensity[frame] = color::modulation(gray as i32);
        frame += 1;
    }
    intensity
};

/// Returns the ground breakup from the raised mesh's final pose.
fn breakup() -> FragmentRecipe {
    let mut breakup = FragmentRecipe::new(GROUND, BREAK_TICKS);
    breakup.texture = MeshTexture::Capture(CaptureSlot(0));
    breakup.snapshot = FragmentSnapshot::Visual {
        slot: VisualSlot(GROUND_VISUAL),
    };
    // Native upward speed 102..=300 turned by up to 400 / 0x1000 of a turn, about
    // 35 degrees, spans horizontal 300 * sin(35) = 172 and vertical 300 * cos(35) = 84
    // through 300 per frame.
    breakup.motion.launch = FragmentLaunch::Centroid {
        rate: Vec3::ZERO,
        shape: None,
        min: Vec3::new(-172.0, 84.0, -172.0) * BATTLE_SCALE * BATTLE_RATE,
        max: Vec3::new(172.0, 300.0, 172.0) * BATTLE_SCALE * BATTLE_RATE,
    };
    // Native gravity 20 per frame squared points down.
    breakup.motion.acceleration = acceleration(IVec3::new(0, 20, 0));
    // Native X and Y rotations of 400 and 200 per frame, X first.
    let spin = spin_rate(IVec3::new(400, 200, 0));
    breakup.motion.spin_min = spin;
    breakup.motion.spin_max = spin;
    breakup.motion.spin_order = SpinOrder::XFirst;
    // A positive native Y offset clamps to zero and negates the Y velocity.
    breakup.motion.floor = Some(FragmentFloor::Bounce {
        height: 0.0,
        restitution: 1.0,
    });
    breakup.release.mode = FragmentFade::Additive(&FRACTURE_INTENSITY);
    breakup
}

impl Landscaper {
    /// Starts the projectile's frame-`k` births at the point `(k + 1) / 10` of the way to the center.
    fn projectile(&self, context: &mut EffectContext, frame: u32) -> Result<()> {
        let anchor =
            EffectAnchor::between(LAUNCH, TARGET, (frame + 1) as f32 / PROJECTILE_TICKS as f32);
        let rock = rock(context, anchor.clone());
        let mut effect = context.branch(None, 0);
        for (variant, (bank, palette)) in [(B_EXPLD, 0), (SMOKE_1, 1)].into_iter().enumerate() {
            effect
                .birth(frame * 3 + variant as u32)
                .start(EffectOperation::ParticleBurst(smoke(
                    bank,
                    palette,
                    anchor.clone(),
                    0.0,
                )))?;
        }
        effect
            .birth(frame * 3 + 2)
            .start(EffectOperation::ParticleBurst(rock))
    }

    /// Starts three rising smoke sprites at random vertices of the pose written after receiver frame `frame`.
    fn ground_smoke(&self, context: &mut EffectContext, frame: u32) -> Result<()> {
        for puff in 0..3 {
            let index = context.random.random_range(0..VERTICES);
            let Some([x, y, z]) = vertex(index, frame) else {
                continue;
            };
            // Smoke starts native 400 above the vertex and rises native 100 per frame.
            let point = world(IVec3::new(x, y - 400, z));
            context
                .branch(None, frame * 3 + puff)
                .start(EffectOperation::ParticleBurst(smoke(
                    SMOKE_1,
                    1,
                    EffectAnchor::frame(CENTER, point),
                    100.0 * BATTLE_SCALE * BATTLE_RATE,
                )))?;
        }
        Ok(())
    }

    /// Lifts each recipient onto its nearest vertex and plans its landing.
    ///
    /// Recipient `r` pairs with actor slot `r`; recipients without a sampled
    /// point or actor slot keep their placement and reveal at [`RETURN_AGE`].
    fn lift(&mut self, context: &mut EffectContext) -> Result<()> {
        let points: Vec<_> = context
            .recipient_points
            .iter()
            .map(|point| {
                point
                    .as_ref()
                    .map(|point| (point.position, point.placement.y))
            })
            .collect();
        let center = self.center as f32;
        for (recipient, point) in points.into_iter().enumerate() {
            let (Some((point, base)), Some(slot)) = (point, ACTOR_SLOTS.get(recipient..=recipient))
            else {
                continue;
            };
            if recipient >= context.actors {
                continue;
            }
            // Native actor X/Z relative to the center, whose native X is zero.
            let x = point.x / BATTLE_SCALE;
            let z = -point.z / BATTLE_SCALE - center;
            let nearest = data::GROUND_POSITIONS
                .iter()
                .enumerate()
                .min_by(|(_, a), (_, b)| {
                    let distance = |vertex: &[i16; 3]| {
                        (f32::from(vertex[0]) - x).powi(2) + (f32::from(vertex[2]) - z).powi(2)
                    };
                    distance(a).total_cmp(&distance(b))
                })
                .map(|(index, _)| index);
            let Some(nearest) = nearest else {
                continue;
            };
            // The native placement height; native Y is the negated Bevy Y times 100.
            let saved = (-base / BATTLE_SCALE).round() as i32;
            // Frame a shows the absolute height written after frame a - 1; frame 0 shows the placement.
            let mut heights: Vec<i32> = vec![saved];
            for frame in 1..=RAISE_TICKS {
                heights.push(vertex(nearest, frame - 1).map_or(0, |[_, y, _]| y));
            }
            let start = vertex(nearest, RAISE_TICKS - 1).map_or(0, |[_, y, _]| y);
            let mut visit = 1;
            loop {
                let height = start + 5 * visit * visit - 45 * visit;
                if height >= saved || visit > 64 {
                    heights.push(saved);
                    break;
                }
                heights.push(height);
                visit += 1;
            }
            let phases: Vec<_> = heights
                .into_iter()
                .map(|height| StagePhase {
                    ticks: 1,
                    angle: ScalarCurve::ZERO,
                    // The slide moves the placement to the absolute native height: -y * 0.01.
                    slide: ScalarCurve {
                        start: (saved - height) as f32 * BATTLE_SCALE,
                        ..ScalarCurve::ZERO
                    },
                    ..StagePhase::HOLD
                })
                .collect();
            context
                .branch(None, 0)
                .start(EffectOperation::StageActors(StageRecipe {
                    selection: StageSelection::Actors(slot),
                    coincident: StageCoincident::Exclude,
                    follow: StageFollow::Off,
                    anchor: EffectAnchor::INVOCATION,
                    origin: StageOrigin::Birth,
                    rotation: Quat::IDENTITY,
                    hinge: StageHinge {
                        axis: Vec3::X,
                        slide_axis: Vec3::Y,
                        ..StageHinge::DEFAULT
                    },
                    phases: Cow::Owned(phases),
                }))?;
            // Landing visit n runs on receiver frame 29 + n.
            self.landings
                .push((recipient, RECEIVER_AGE + RAISE_TICKS - 1 + visit as u32));
        }
        Ok(())
    }
}

impl EffectBehavior for Landscaper {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            // The center Z is the midpoint of the recipients' native placement Z range,
            // truncated; native Z is the negated Bevy Z times 100.
            let range = context
                .recipient_points
                .iter()
                .flatten()
                .map(|point| (-point.placement.z / BATTLE_SCALE).round() as i32)
                .fold(None, |range: Option<(i32, i32)>, z| {
                    Some(range.map_or((z, z), |(low, high)| (low.min(z), high.max(z))))
                });
            self.center = range.map_or(0, |(low, high)| (low + high) / 2);
        }
        let source = EffectAnchor::source(PointSelection::Attachment(0));
        let mut effect = context.branch(None, 0);
        match age {
            0 => effect.start(EffectOperation::CaptureFrame(center_frame(self.center)))?,
            PROJECTILE_AGE => {
                effect.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(LAUNCH),
                    anchor: source.clone(),
                })?;
                effect.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(TARGET),
                    anchor: EffectAnchor::frame(CENTER, Vec3::ZERO),
                })?;
                effect.start(EffectOperation::sound(SoundRecipe::at(
                    PROJECTILE_SOUND,
                    source,
                )))?;
            }
            // The focus offsets of a frame change the published focus after the camera
            // commit, so the view shows them from the next frame.
            PROJECTILE_FOCUS_AGE => {
                // Native focus Y offsets (6 - a) * 10, negated on odd frames.
                effect.start(EffectOperation::Camera(focus_shake(
                    (0..6).map(|age| (6 - age) * 10 * if age % 2 == 0 { 1 } else { -1 }),
                )))?;
            }
            BLAST_AGE => {
                effect.start(EffectOperation::Mesh(blast(RING, |age| age * 1000)))?;
                effect.start(EffectOperation::Mesh(blast(BAKUHA, |age| {
                    0x4000 - age * 1000
                })))?;
                // The white flash draws raw 128, then 64.
                effect.start(EffectOperation::Mesh(MeshRecipe {
                    mesh: MeshAssetId(FLASH_QUAD),
                    motion: Some(MeshMotion::Screen(ScreenOrigin::CENTER)),
                    animation: MeshAnimation::Samples(
                        [128, 64]
                            .map(|level: i32| MeshSample {
                                display_mix: Vec3::splat(color::flat(level)).extend(1.0),
                                ..MeshSample::IDENTITY
                            })
                            .to_vec()
                            .into(),
                    ),
                    ..MeshRecipe::DEFAULT
                }))?;
                effect.start(EffectOperation::sound(SoundRecipe::center(BLAST_SOUND)))?;
            }
            BLAST_FOCUS_AGE => {
                // Native focus Y offsets +32 on even frames and -32 on odd frames.
                effect.start(EffectOperation::Camera(focus_shake((0..40).map(|age| {
                    if age % 2 == 0 {
                        32
                    } else {
                        -32
                    }
                }))))?;
            }
            // Receivers bind the captured image from the following tick.
            CAPTURE_AGE => effect.start(EffectOperation::CaptureImage(CAPTURE))?,
            RECEIVER_AGE => {
                effect.start(EffectOperation::Mesh(raised()))?;
                effect.start(EffectOperation::sound(SoundRecipe::center(RISE_SOUND)))?;
            }
            _ => {}
        }
        if age == RECEIVER_AGE + RAISE_TICKS {
            effect.start(EffectOperation::Fragments(breakup()))?;
            effect.start(EffectOperation::sound(SoundRecipe::center(BREAKUP_SOUND)))?;
        }
        if let Some(frame) = age
            .checked_sub(PROJECTILE_AGE)
            .filter(|frame| *frame < PROJECTILE_TICKS)
        {
            self.projectile(context, frame)?;
        }
        if let Some(frame) = age
            .checked_sub(RECEIVER_AGE)
            .filter(|frame| *frame < RAISE_TICKS)
        {
            self.ground_smoke(context, frame)?;
        }
        if age == RECEIVER_AGE {
            self.lift(context)?;
        }
        for (recipient, landing) in self.landings.clone() {
            if age == landing {
                let mut branch = context.branch(Some(recipient), 0);
                branch.start(EffectOperation::RevealRecipient)?;
                branch.start(EffectOperation::sound(SoundRecipe::at(
                    0x149,
                    EffectAnchor::recipient(PointSelection::Attachment(0)),
                )))?;
            }
        }
        let last = self
            .landings
            .iter()
            .fold(RETURN_AGE, |last, (_, landing)| last.max(*landing));
        if age >= last {
            // Recipients without a landing reveal when the effect ends.
            for recipient in 0..context.recipients {
                if !self.landings.iter().any(|(lifted, _)| *lifted == recipient) {
                    context
                        .branch(Some(recipient), 0)
                        .start(EffectOperation::RevealRecipient)?;
                }
            }
            return Ok(Flow::Return);
        }
        Ok(Flow::Running)
    }
}
