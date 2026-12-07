//! Defines Ifrit's ground morph, flame meshes, rising model and launched fire.
//!
//! [`Ifrit`] tints the arena red, raises a morphing ground mesh and flame
//! columns at frame 0, lifts the summon model, gathers a fireball beside it and
//! sends a stretched flame with rings toward the targets. Runtime controllers
//! own the model, meshes, sprites and the arena tint.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Captures frame 0; picks a camera variant; tints the arena red. |
//! | 4 | Grows the ground mesh and circle; the ground morphs through nine poses until 39. |
//! | 14 | Shows Ifrit rising from frame 0 and starts both flame columns. |
//! | 44..=48 | Starts an explosion shell per tick. |
//! | 115..=143 | Emits two smoke puffs per tick at model point 5. |
//! | 144 | Starts the fireball beside Ifrit. |
//! | 162 | Launches the stretched flame and its rings toward the targets; the flame births 15 screen sparks per tick through 181. |
//! | 182 | Removes Ifrit's model; starts flame sprites through 187. |
//! | 197 | Reveals result recipients; captures the screen above the menu; flashes the screen red through 206. |
//! | 198..=206 | Draws the captured screen as 42 bands that sway along X. |
//! | 212 | Returns; the arena tint clears over four ticks. |
//!
//! # Differences
//!
//! - The sparks' random green byte changes once per battle frame; the original
//!   samples it on every draw, also while paused (a randomness detail).
//! - The two right screen captures hold 64 columns; the original requests a
//!   65th column outside the 320-pixel viewport, whose contents the stage
//!   does not define.
//! - The screen bands draw with alpha blending over the scene. The original
//!   material keeps the blend and depth state of the preceding submission, which
//!   depends on the graphics backend and on other visible effects.

mod data;

use super::{heading, Summon};
use crate::native::{velocity_vec, world_vec};
use lifestream_battle::authoring::{color, BATTLE_RATE};
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::{palette_row, EffectBlend, MeshBlend};

use lifestream_battle::authoring::{
    asset::{
        EffectAsset, LmdGeometry, LmdSource, MeshSource, ModelSource, QuadSource, QuadWave,
        ShapeSource, SpriteFrames, SpriteSource, SpriteTableSource, SpriteTextures,
    },
    behavior::{births, EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorSlot, AnchorSource, ArenaFadeRecipe, ArenaTarget, CameraCommand, CameraMotion,
        CameraProgramSource, CaptureRecipe, CaptureSlot, CaptureSubject, CaptureView, EffectAnchor,
        EffectOperation, FrameRecipe, HistoryOrigin, MeshAnimation, MeshAssetId, MeshMotion,
        MeshRecipe, MeshSample, MeshTexture, ModelAssetId, ModelRecipe, ModelSlot, MotionFacing,
        MotionPath, MotionPhase, ParticleDistribution, ParticleIntegrator, ParticleRecipe,
        PointMotion, PointParticle, PointRecipe, PointSelection, PolygonBlend, ScreenOrigin,
        SoundRecipe, SoundVoice, SpriteAssetId, SpriteChoice, SpriteRecipe, SpriteScale,
        VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    wave::StripWave,
    BATTLE_SCALE,
};
use lifestream_render::model::ModelDepth;

use anyhow::Result;
use bevy::prelude::*;
use lifestream_formats::battle::CameraWordEasing;
use rand::{rngs::SmallRng, RngExt};
use std::{borrow::Cow, f32::consts::PI, iter, sync::Arc};

/// Declares Ifrit's action entry, framed between the invocation and the source actor.
pub(crate) static IFRIT: EffectScript = EffectScript {
    name: "ifrit",
    assets: Ifrit::ASSETS,
    entries: &EffectScriptEntry::start(&Summon::new(Ifrit {
        wide: false,
        heading: 1.0,
    })),
};

/// Plays Ifrit's ground morph, flame columns, model rise and launched fire.
///
/// Frame 0 projects the invocation onto the world Z axis, faces along the signed
/// world Z direction toward source actor 0 and moves 50 world units along that
/// heading. Every placement uses that frame.
#[derive(Clone, Copy)]
pub(crate) struct Ifrit {
    /// Invocation-owned camera variant drawn at age 0; set selects the wide program.
    pub wide: bool,
    /// Invocation-owned world Z sign of frame forward, sampled at age 0 through [`heading`].
    pub heading: f32,
}

/// Identifies the `CIRCLE` ground ring mesh.
const CIRCLE: usize = 0;
/// Identifies the `FLAME_2` flame column mesh.
const FLAME_2: usize = 1;
/// Identifies the `FLAME_1` flame column mesh.
const FLAME_1: usize = 2;
/// Identifies the `RING_1` launch ring mesh.
const RING: usize = 3;
/// Identifies the `EXP_2` explosion shell mesh.
const EXP_2: usize = 4;
/// Identifies the morphing ground mesh.
const GROUND: usize = 5;
/// Identifies the compiled fireball mesh.
const FIREBALL: usize = 6;
/// Identifies the red screen overlay quad.
const OVERLAY: usize = 7;
/// Identifies the first captured screen strip mesh; [`STRIPS`] lists the seven strips.
const STRIP: usize = 8;

/// Describes a captured screen strip: a run of bands with equal height.
struct Strip {
    /// Capture slot whose image the strip draws.
    slot: usize,
    /// Top-left corner in logical viewport pixels.
    origin: Vec2,
    /// Width and height in logical viewport pixels.
    size: Vec2,
    /// Number of bands.
    bands: u32,
    /// Normalized image rectangle of the strip.
    uv: Rect,
}

/// Defines the size of the main screen capture: the full view height.
///
/// The original captures the 166 rows of its scene viewport, below which it
/// shows no scene. The scene here reaches the view bottom, so the capture and
/// its bands extend to row 240; the bands keep the original's eight-row grid.
const MAIN_CAPTURE: UVec2 = UVec2::new(256, 240);

/// Defines the size of the upper right screen capture.
///
/// The original requests 65 columns from X 256; the 65th column lies outside
/// the 320-pixel viewport, so the captures stop at 64 columns.
const SIDE_CAPTURE: UVec2 = UVec2::new(64, 88);

/// Defines the size of the lower right screen capture, from Y 88 to the view bottom.
const LOWER_CAPTURE: UVec2 = UVec2::new(64, 152);

/// Returns a normalized image rectangle from texel bounds in a capture of `size`.
const fn texels(size: UVec2, min: Vec2, max: Vec2) -> Rect {
    Rect {
        min: Vec2::new(min.x / size.x as f32, min.y / size.y as f32),
        max: Vec2::new(max.x / size.x as f32, max.y / size.y as f32),
    }
}

/// Lists the screen strips in drawing order.
///
/// Bands are eight pixels tall and reach the view bottom. The first band of
/// each right region starts at image V 1. Main bands span 255 pixels from X 0
/// with image U 1..254; right bands span 65 pixels from X 255 with U 1..64.
static STRIPS: [Strip; 7] = [
    Strip {
        slot: 0,
        origin: Vec2::new(0.0, 0.0),
        size: Vec2::new(255.0, 160.0),
        bands: 20,
        uv: texels(MAIN_CAPTURE, Vec2::new(1.0, 0.0), Vec2::new(254.0, 160.0)),
    },
    Strip {
        slot: 0,
        origin: Vec2::new(0.0, 160.0),
        size: Vec2::new(255.0, 80.0),
        bands: 10,
        uv: texels(MAIN_CAPTURE, Vec2::new(1.0, 160.0), Vec2::new(254.0, 240.0)),
    },
    Strip {
        slot: 1,
        origin: Vec2::new(255.0, 0.0),
        size: Vec2::new(65.0, 8.0),
        bands: 1,
        uv: texels(SIDE_CAPTURE, Vec2::new(1.0, 1.0), Vec2::new(64.0, 8.0)),
    },
    Strip {
        slot: 1,
        origin: Vec2::new(255.0, 8.0),
        size: Vec2::new(65.0, 80.0),
        bands: 10,
        uv: texels(SIDE_CAPTURE, Vec2::new(1.0, 8.0), Vec2::new(64.0, 88.0)),
    },
    Strip {
        slot: 2,
        origin: Vec2::new(255.0, 88.0),
        size: Vec2::new(65.0, 8.0),
        bands: 1,
        uv: texels(LOWER_CAPTURE, Vec2::new(1.0, 1.0), Vec2::new(64.0, 8.0)),
    },
    Strip {
        slot: 2,
        origin: Vec2::new(255.0, 96.0),
        size: Vec2::new(65.0, 64.0),
        bands: 8,
        uv: texels(LOWER_CAPTURE, Vec2::new(1.0, 8.0), Vec2::new(64.0, 72.0)),
    },
    Strip {
        slot: 2,
        origin: Vec2::new(255.0, 160.0),
        size: Vec2::new(65.0, 80.0),
        bands: 10,
        uv: texels(LOWER_CAPTURE, Vec2::new(1.0, 72.0), Vec2::new(64.0, 152.0)),
    },
];

/// Declares the receiver of strip `index` in [`STRIPS`].
///
/// Each band edge at screen Y `y` moves by `(sin(((y + 8 * age) * 0x40) + 0x200) >> 10`
/// pixels: the Q12 sine `>> 10` gives four pixels at sine one, and `0x200`
/// rounds to the nearest pixel. Adjacent edges of a strip lie `h * 0x40` turn
/// units apart for band height `h`.
const fn strip(index: usize) -> EffectAsset {
    let strip = &STRIPS[index];
    EffectAsset::Quad(QuadSource {
        asset: MeshAssetId(STRIP + index),
        size: strip.size,
        uv: strip.uv,
        cells: UVec2::new(1, strip.bands),
        wave: Some(QuadWave::Strip(StripWave {
            amplitude: 4.0,
            step: strip.size.y / strip.bands as f32 * 0x40 as f32 * Angle::RADIANS_PER_UNIT,
            quantum: 1.0,
            bias: 0.5,
        })),
        blend: EffectBlend::Opaque,
        depth: ModelDepth::Overlay,
    })
}

/// Identifies the `SMOKE_1` sprite bank.
const SMOKE: usize = 0;
/// Identifies the `FLAME_A..FLAME_I` sprite bank.
const FLAMES: usize = 1;

impl Ifrit {
    /// Declares the summon model, flame and ground meshes, smoke and flame banks.
    pub(crate) const ASSETS: &'static [EffectAsset] = &[
        EffectAsset::Model(ModelSource {
            asset: ModelAssetId(0),
            prefix: "ff7/data/battle/ifreetda",
        }),
        // Descriptor parameters 0x4b, 0x64, 0x1f4 and 0xc8 select the mesh multipliers.
        EffectAsset::Mesh(MeshSource {
            scale: 75.0,
            ..MeshSource::new(
                CIRCLE,
                "ff7/data/battle/circle.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 75.0,
            // The descriptor names FLAME_1.TIM, which lives in the summon directory.
            texture_directory: Some("ff7/data/battle/summon/ifu"),
            ..MeshSource::new(
                FLAME_2,
                "ff7/data/battle/flame_2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 100.0,
            ..MeshSource::new(
                FLAME_1,
                "ff7/data/battle/flame_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 500.0,
            ..MeshSource::new(
                RING,
                "ff7/data/battle/summon/ifu/ring_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            ..MeshSource::new(
                EXP_2,
                "ff7/data/battle/summon/ifu/exp_2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Lmd(LmdSource {
            asset: MeshAssetId(GROUND),
            mesh: LmdGeometry::Table(&data::GROUND),
            uv_size: None,
            held_quads: 0,
            texture: Some("ff7/data/battle/graund.tex"),
            shape: Some(ShapeSource::Cycle(&GROUND_SHAPES)),
            scale: 1.0,
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
            palette: 0,
        }),
        EffectAsset::Lmd(LmdSource {
            asset: MeshAssetId(FIREBALL),
            mesh: LmdGeometry::Table(&data::FIREBALL),
            uv_size: None,
            held_quads: 0,
            texture: Some("ff7/data/battle/summon/ifu/flame_1.tex"),
            shape: None,
            scale: 1.0,
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
            palette: 0,
        }),
        EffectAsset::Quad(QuadSource::viewport(
            MeshAssetId(OVERLAY),
            EffectBlend::Additive,
        )),
        strip(0),
        strip(1),
        strip(2),
        strip(3),
        strip(4),
        strip(5),
        strip(6),
        EffectAsset::Sprite(SpriteSource {
            palette: palette_row(0x7b08),
            ..SpriteSource::new(
                SMOKE,
                "ff7/data/battle/summon/ifu/smoke_1.s",
                SpriteTextures::Single("ff7/data/battle/ifleet03.tex"),
                SpriteFrames::Range { start: 0, end: 16 },
                EffectBlend::Additive,
            )
        }),
        // Each flame table draws with its own row: packed palettes 0x7808 + 0x40 * n select rows 0..8.
        EffectAsset::Sprite(SpriteSource::new(
            FLAMES,
            "ff7/data/battle/flame_a.s",
            SpriteTextures::Pages(&[
                (44, "ff7/data/battle/ifleet00.tex"),
                (45, "ff7/data/battle/ifleet01.tex"),
            ]),
            SpriteFrames::Appended(&[
                (SpriteTableSource::File("ff7/data/battle/flame_b.s"), 1),
                (SpriteTableSource::File("ff7/data/battle/flame_c.s"), 2),
                (SpriteTableSource::File("ff7/data/battle/flame_d.s"), 3),
                (SpriteTableSource::File("ff7/data/battle/flame_e.s"), 4),
                (SpriteTableSource::File("ff7/data/battle/flame_f.s"), 5),
                (SpriteTableSource::File("ff7/data/battle/flame_g.s"), 6),
                (SpriteTableSource::File("ff7/data/battle/flame_h.s"), 7),
                (SpriteTableSource::File("ff7/data/battle/flame_i.s"), 8),
            ]),
            EffectBlend::Additive,
        )),
    ];
}

/// Defines the number of drawn ground states: ground ages 0..=35 each add a step, so ages 36..=39 repeat state 36.
const GROUND_STATES: usize = 37;

/// Lists the ground positions drawn at ground ages `0..=36`, one state per age.
///
/// At ages `0, 4, ..., 32` the ground selects the next of the nine poses and
/// computes each vertex step `(pose - current) / 4`, truncated toward zero.
/// Every age below 36 adds the latest steps after its drawing, so a state can
/// stop short of its pose.
static GROUND_MORPH: [[[i16; 3]; 202]; GROUND_STATES] = {
    let mut states = [data::GROUND_POSITIONS; GROUND_STATES];
    let mut steps = [[0_i16; 3]; 202];
    let mut age = 0;
    while age < GROUND_STATES - 1 {
        let current = states[age];
        let mut next = current;
        let mut vertex = 0;
        while vertex < 202 {
            let mut axis = 0;
            while axis < 3 {
                if age % 4 == 0 {
                    let target = data::POSES[age / 4][vertex][axis] as i32;
                    // Integer division truncates toward zero.
                    steps[vertex][axis] = ((target - current[vertex][axis] as i32) / 4) as i16;
                }
                next[vertex][axis] = current[vertex][axis].wrapping_add(steps[vertex][axis]);
                axis += 1;
            }
            vertex += 1;
        }
        states[age + 1] = next;
        age += 1;
    }
    states
};

/// Lists the ground states as shape-cycle positions; integer shape weight `n` draws state `n`.
static GROUND_SHAPES: [&[[i16; 3]]; GROUND_STATES] = {
    let mut shapes: [&[[i16; 3]]; GROUND_STATES] = [&GROUND_MORPH[0]; GROUND_STATES];
    let mut state = 0;
    while state < GROUND_STATES {
        shapes[state] = &GROUND_MORPH[state];
        state += 1;
    }
    shapes
};

/// Defines frame 0's origin.
const FRAME: EffectAnchor = EffectAnchor::frame(0, Vec3::ZERO);

/// Defines the close camera program in frame-local Bevy axes.
///
/// Native `(x, y, z)` becomes Bevy `(x, -y, -z)` at scale 0.01. Eased moves use
/// shape `0x2ff`: two nested sine applications with full weight.
const CLOSE_CAMERA: CameraProgramSource = CameraProgramSource {
    anchor: FRAME,
    follow: false,
    ticks: 211,
    commands: &[
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 50.0, -50.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::ZERO)),
        CameraCommand::eye(CameraMotion::Hold(13)),
        CameraCommand::focus(CameraMotion::Hold(13)),
        CameraCommand::focus(CameraMotion::Hold(5)),
        CameraCommand::eye(CameraMotion::Hold(5)),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 25,
            target: Vec3::new(0.0, 35.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 25,
            target: Vec3::new(-10.0, 10.0, -50.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 30.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(20.0, 20.0, -20.0))),
        CameraCommand::focus(CameraMotion::Hold(50)),
        CameraCommand::eye(CameraMotion::Interpolate {
            ticks: 50,
            target: Vec3::new(60.0, 20.0, -60.0),
            easing: CameraWordEasing::Shape(0x2ff),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 0.0, -20.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-20.0, 100.0, 20.0))),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 21,
            target: Vec3::new(0.0, 0.0, -20.0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 21,
            target: Vec3::new(-20.0, 90.0, 30.0),
        }),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-7.0, 35.0, -10.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 35.0, -7.0))),
        CameraCommand::eye(CameraMotion::Hold(29)),
        CameraCommand::focus(CameraMotion::Hold(29)),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 30.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-70.0, 30.0, -10.0))),
        CameraCommand::focus(CameraMotion::Hold(18)),
        CameraCommand::eye(CameraMotion::Hold(18)),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 0.0, 50.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-60.0, 30.0, -30.0))),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 10,
            target: Vec3::new(0.0, 0.0, -50.0),
        }),
        CameraCommand::eye(CameraMotion::Hold(20)),
        CameraCommand::focus(CameraMotion::Hold(10)),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 20,
            target: Vec3::new(-10.0, 0.0, -50.0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 20,
            target: Vec3::new(-120.0, 60.0, -10.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(10)),
        CameraCommand::eye(CameraMotion::Hold(10)),
        CameraCommand::End,
    ],
};

/// Defines the wide camera program in frame-local Bevy axes.
///
/// The zero-duration focus hold at tick 181 continues decoding at once.
const WIDE_CAMERA: CameraProgramSource = CameraProgramSource {
    anchor: FRAME,
    follow: false,
    ticks: 211,
    commands: &[
        CameraCommand::eye(CameraMotion::Set(Vec3::new(25.0, 50.0, -25.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::ZERO)),
        CameraCommand::eye(CameraMotion::Hold(13)),
        CameraCommand::focus(CameraMotion::Hold(13)),
        CameraCommand::focus(CameraMotion::Hold(5)),
        CameraCommand::eye(CameraMotion::Hold(5)),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 25,
            target: Vec3::new(0.0, 35.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 25,
            target: Vec3::new(-60.0, 10.0, -60.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 30.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-10.0, 20.0, -20.0))),
        CameraCommand::focus(CameraMotion::Hold(50)),
        CameraCommand::eye(CameraMotion::Interpolate {
            ticks: 50,
            target: Vec3::new(-40.0, 0.0, -60.0),
            easing: CameraWordEasing::Shape(0x2ff),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 0.0, -20.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(20.0, 100.0, 20.0))),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 21,
            target: Vec3::new(0.0, 0.0, -20.0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 21,
            target: Vec3::new(20.0, 90.0, 30.0),
        }),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-2.0, 35.0, -15.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 35.0, -7.0))),
        CameraCommand::eye(CameraMotion::Hold(29)),
        CameraCommand::focus(CameraMotion::Hold(29)),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 30.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-20.0, 30.0, -10.0))),
        CameraCommand::focus(CameraMotion::Hold(18)),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 18,
            target: Vec3::new(-110.0, 30.0, -50.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 0.0, 50.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-50.0, 10.0, -70.0))),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 20,
            target: Vec3::new(-10.0, 0.0, -50.0),
        }),
        CameraCommand::eye(CameraMotion::Hold(20)),
        CameraCommand::focus(CameraMotion::Hold(0)),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 20,
            target: Vec3::new(-10.0, 0.0, -50.0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 20,
            target: Vec3::new(-120.0, 20.0, 60.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(10)),
        CameraCommand::eye(CameraMotion::Hold(10)),
        CameraCommand::End,
    ],
};

/// Returns the arena modulation weight for an invocation age.
///
/// The stage fade rises by `0x100` per update to `0x400` and clears over four
/// updates from age 212.
fn tint(age: u32) -> f32 {
    let steps = (age + 1)
        .min(4)
        .min(4_u32.saturating_sub(age.saturating_sub(211)));
    color::stage_weight(steps as i32 * 0x100)
}

/// Samples the 15 screen sparks that the launched flame births on its frame `frame`.
///
/// Each spark starts at a random flame vertex `v` under the flame's native
/// transform: translation `(0, -1000, -5000 + frame * 1500)` and diagonal Q12
/// scale `s = (-0x300, 0x300, -(0x300 + frame * 0x1500 / 20))`. Its velocity is
/// `s * (v.x / 2, v.y / 2, random(50))` native units per frame, multiplied by
/// `0xe00 / 0x1000` after each move. Native `(x, y, z)` converts to Bevy frame
/// axes as `(x, -y, -z) * 0.01`, and native units per frame to units per second
/// by `* 0.01 * 30`. The opaque one-pixel sparks are raw red 255 with a random
/// green byte per frame and draw 15 frames unless they leave the viewport.
fn sparks(random: &mut SmallRng, frame: u32) -> PointRecipe {
    let scale = Vec3::new(-768.0, 768.0, -((0x300 + frame * 0x1500 / 20) as f32)) / 4096.0;
    let translation = Vec3::new(0.0, -1000.0, -5000.0 + frame as f32 * 1500.0);
    let points = (0..15)
        .map(|_| {
            let [x, y, z] = data::FIREBALL_POSITIONS
                [random.random_range(0..data::FIREBALL_POSITIONS.len())]
            .map(f32::from);
            let colors = (0..15)
                .map(|_| Vec3::new(1.0, color::flat(random.random_range(0..256)), 0.0))
                .collect::<Vec<_>>();
            // The vertex displacement halves X and Y with integer division.
            let displacement = Vec3::new(
                (x / 2.0).trunc(),
                (y / 2.0).trunc(),
                random.random_range(0..50) as f32,
            );
            PointParticle {
                position: world_vec(translation + scale * Vec3::new(x, y, z)),
                // The turned displacement truncates to native units like the original.
                velocity: velocity_vec((scale * displacement).trunc()),
                colors: colors.into(),
            }
        })
        .collect::<Vec<_>>();
    PointRecipe {
        blend: PolygonBlend::Opaque,
        motion: PointMotion {
            integrator: ParticleIntegrator::PositionFirst,
            velocity_scale: Vec3::splat(Q12(0xe00).to_f32()),
            ..PointMotion::DEFAULT
        },
        viewport: true,
        ..PointRecipe::new(FRAME, Arc::from(points))
    }
}

/// Returns a mesh sample with frame-local translation, rotation, scale and opacity.
fn pose(translation: Vec3, rotation: Quat, scale: Vec3, opacity: f32) -> MeshSample {
    MeshSample {
        transform: Transform {
            translation,
            rotation,
            scale,
        },
        opacity: opacity.clamp(0.0, 1.0),
        ..MeshSample::IDENTITY
    }
}

/// Defines the first path slot of the 58 smoke puffs; puff `n` uses slot `SMOKE_PATHS + n`.
const SMOKE_PATHS: usize = 0;

/// Defines the number of drawn smoke puff ages.
const SMOKE_TICKS: usize = 16;

/// Returns a smoke puff's world offsets from its birth point for its 16 drawn ages.
///
/// `displacement` is the native frame-local displacement at birth and
/// `heading` the sign of the frame's world Z heading. After each of the first
/// 15 drawings the puff moves by the displacement turned into world axes with
/// the signs `(-x, +y, -z)`; then every component becomes
/// `(d * 0xf00) >> 12` and Z adds 5. Frame yaw zero or `0x800` turns native
/// `(x, y, z)` into world `(h x, y, h z)`, so a step is native world
/// `(-h dx, dy, -h dz)` and Bevy world `(-h dx, -dy, h dz) * 0.01`.
fn smoke_path(mut displacement: IVec3, heading: f32) -> Vec<Vec3> {
    let mut offset = Vec3::ZERO;
    let mut offsets = Vec::with_capacity(SMOKE_TICKS);
    for _ in 0..SMOKE_TICKS {
        offsets.push(offset);
        let step = displacement.as_vec3();
        offset += Vec3::new(-heading * step.x, -step.y, heading * step.z) * BATTLE_SCALE;
        // Arithmetic shifts round toward negative infinity.
        displacement = Q12(0xf00).mul_ivec3(displacement);
        displacement.z += 5;
    }
    offsets
}

/// Returns the ground scale for local age `age`: `age * 0x1000 / 10` until age 10.
fn ground_scale(age: u16) -> f32 {
    (f32::from(age) / 10.0).min(1.0)
}

impl EffectBehavior for Ifrit {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            self.wide = context.random.random_bool(0.5);
            self.heading = heading(context);
        }
        let mut effect = context.branch(None, 0);
        match age {
            0 => {
                // Native center offset 5000 converts to 50 world units along the captured heading.
                effect.start(EffectOperation::CaptureFrame(FrameRecipe::along_z(
                    0,
                    EffectAnchor::INVOCATION,
                    EffectAnchor::source(PointSelection::Index(0)),
                    50.0,
                )))?;
                let camera = if self.wide { WIDE_CAMERA } else { CLOSE_CAMERA };
                effect.start(EffectOperation::WordCamera(camera.load()?))?;
                // Raw stage RGB is (0x80, 0, 0).
                effect.start(EffectOperation::ArenaFade {
                    recipe: ArenaFadeRecipe {
                        samples: Cow::Owned((0..216).map(tint).collect()),
                        color: Vec3::new(color::flat(0x80), 0.0, 0.0),
                    },
                    target: ArenaTarget::Modulate,
                })?;
            }
            4 => {
                for sound in [428, 429, 430] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
                // Each ground age draws its own truncated morph state.
                let ground = (0..40_u16)
                    .map(|age| MeshSample {
                        shape: f32::from(age.min(GROUND_STATES as u16 - 1)),
                        ..MeshSample::scaled(ground_scale(age))
                    })
                    .collect::<Vec<_>>();
                effect.start(EffectOperation::Mesh(MeshRecipe {
                    mesh: MeshAssetId(GROUND),
                    anchor: FRAME,
                    animation: MeshAnimation::Samples(ground.into()),
                    ..MeshRecipe::DEFAULT
                }))?;
                let circle = (0..40)
                    .map(|age| MeshSample::scaled(ground_scale(age)))
                    .collect::<Vec<_>>();
                effect.start(EffectOperation::Mesh(MeshRecipe {
                    mesh: MeshAssetId(CIRCLE),
                    anchor: FRAME,
                    animation: MeshAnimation::Samples(circle.into()),
                    ..MeshRecipe::DEFAULT
                }))?;
            }
            14 => {
                effect.start(EffectOperation::Model(self.model()))?;
                effect.start(EffectOperation::Mesh(flame_column()))?;
                for (index, base) in [6656.0, 7168.0].into_iter().enumerate() {
                    effect.start(EffectOperation::Mesh(twin_flame(index == 0, base / 4096.0)))?;
                }
            }
            44 => {
                for sound in [431, 432, 433] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
            }
            94 => {
                for sound in [434, 435, 436] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
            }
            144 => effect.start(EffectOperation::Mesh(fireball()))?,
            162 => {
                for sound in [437, 438, 439] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
                effect.start(EffectOperation::Mesh(launch()))?;
            }
            182 => effect.start(EffectOperation::RemoveModel(ModelSlot(0)))?,
            197 => {
                // Overlay red bytes rise by 127 / 5 per tick, then fall: 25..127..26.
                let reds = [25, 50, 76, 101, 127, 102, 77, 51, 26];
                effect.start(EffectOperation::Mesh(MeshRecipe {
                    mesh: MeshAssetId(OVERLAY),
                    // The red overlay is submitted after the strips and covers them.
                    overlay_order: 1,
                    motion: Some(MeshMotion::Screen(ScreenOrigin::CENTER)),
                    animation: MeshAnimation::Samples(
                        // Receiver age zero only prepares its captures.
                        iter::once(0)
                            .chain(reds)
                            .map(|red: i32| MeshSample {
                                display_mix: Vec4::new(color::flat(red), 0.0, 0.0, 1.0),
                                ..MeshSample::IDENTITY
                            })
                            .collect::<Vec<_>>()
                            .into(),
                    ),
                    ..MeshRecipe::DEFAULT
                }))?;
                // The captures hold the picture of this age and live until age 212.
                for (slot, origin, size) in [
                    (0, UVec2::ZERO, MAIN_CAPTURE),
                    (1, UVec2::new(256, 0), SIDE_CAPTURE),
                    (2, UVec2::new(256, 88), LOWER_CAPTURE),
                ] {
                    effect.start(EffectOperation::CaptureImage(CaptureRecipe {
                        slot: CaptureSlot(slot),
                        view: CaptureView::Scene,
                        subject: CaptureSubject::History {
                            origin: HistoryOrigin::Fixed(origin),
                        },
                        size,
                        // The cap outlasts the return at 212 and the visual tails after it;
                        // visual drainage frees the image earlier.
                        key: false,
                        ticks: 200,
                    }))?;
                }
            }
            // Receiver ages 1..=9 draw the captured strips.
            198 => {
                for (index, strip) in STRIPS.iter().enumerate() {
                    let samples = (1..10_u32)
                        .map(|age| MeshSample {
                            // Native phase `(y + 8 * age) * 0x40` turn units at the strip's top edge.
                            phase: (strip.origin.y + 8.0 * age as f32)
                                * 0x40 as f32
                                * Angle::RADIANS_PER_UNIT,
                            shape: 1.0,
                            ..MeshSample::IDENTITY
                        })
                        .collect::<Vec<_>>();
                    effect.start(EffectOperation::Mesh(MeshRecipe {
                        mesh: MeshAssetId(STRIP + index),
                        texture: MeshTexture::Capture(CaptureSlot(strip.slot)),
                        motion: Some(MeshMotion::Screen(ScreenOrigin::Fixed(
                            strip.origin + strip.size / 2.0,
                        ))),
                        animation: MeshAnimation::Samples(samples.into()),
                        ..MeshRecipe::DEFAULT
                    }))?;
                }
            }
            _ => {}
        }
        for birth in births(age, 44, 5, 1) {
            let height = context.random.random_range(2501..=3500) as f32 * BATTLE_SCALE;
            let yaw = context.random.random_range(0..4096) as f32;
            let scale = Q12(context.random.random_range(0x180..=0x1ff)).to_f32();
            context
                .branch(None, birth)
                .start(EffectOperation::Mesh(explosion(height, yaw, scale)))?;
        }
        if let Some(puff) = age.checked_sub(115).filter(|puff| *puff < 29) {
            for (index, base) in [IVec3::new(-10, 0, -10), IVec3::new(20, 0, -30)]
                .into_iter()
                .enumerate()
            {
                let jitter = IVec3::new(
                    context.random.random_range(-5..5),
                    context.random.random_range(-5..5),
                    context.random.random_range(-5..5),
                );
                let slot = AnchorSlot(SMOKE_PATHS + (puff * 2) as usize + index);
                context
                    .branch(None, 0)
                    .start(EffectOperation::CapturePath {
                        slot,
                        // Native point-local (0, 150, 0) converts to the joint
                        // frame's Bevy (x, -y, -z) * 0.01.
                        origin: EffectAnchor::model_local(
                            0,
                            PointSelection::Index(5),
                            Vec3::new(0.0, -1.5, 0.0),
                        ),
                        offsets: smoke_path(base + jitter, self.heading).into(),
                    })?;
                // Native Q12 scale 0x200..0x3ff converts to 0.125..0.25.
                let scale = Q12(context.random.random_range(0x200..0x400)).to_f32();
                context
                    .branch(None, puff * 2 + index as u32)
                    .start(EffectOperation::Sprite(SpriteRecipe {
                        assets: SpriteChoice::Fixed(SpriteAssetId(SMOKE)),
                        palettes: SpriteChoice::Fixed(12),
                        anchor: EffectAnchor {
                            source: AnchorSource::Path(slot),
                            ..EffectAnchor::default()
                        },
                        scale: SpriteScale::uniform(scale),
                        ..SpriteRecipe::DEFAULT
                    }))?;
            }
        }
        let mut effect = context.branch(None, 0);
        for birth in births(age, 182, 6, 1) {
            effect
                .birth(birth)
                .start(EffectOperation::ParticleBurst(ParticleRecipe {
                    sprite: SpriteRecipe {
                        assets: SpriteChoice::Fixed(SpriteAssetId(FLAMES)),
                        anchor: FRAME,
                        // Native Q12 scale 0x1800..0x27ff converts to 1.5..2.5.
                        scale: SpriteScale::UniformRange {
                            min: Q12(0x1800).to_f32(),
                            max: Q12(0x27ff).to_f32(),
                        },
                        ..SpriteRecipe::DEFAULT
                    },
                    count: 3,
                    distribution: ParticleDistribution::Independent {
                        // Native X -3000..2999 and Z 0..9999 convert to Bevy local X -30..30 and Z -100..0.
                        position: VectorSpread::BoxRange {
                            min: Vec3::new(-30.0, 0.0, -99.99),
                            max: Vec3::new(29.99, 0.0, 0.0),
                        },
                        velocity: VectorSpread::Fixed { value: Vec3::ZERO },
                    },
                    ..ParticleRecipe::DEFAULT
                }))?;
        }
        if (162..182).contains(&age) {
            let sparks = sparks(&mut context.random, age - 162);
            context
                .branch(None, 0)
                .start(EffectOperation::Points(sparks))?;
        }
        // The launched flame leaves a ring on each of its even ages.
        for ring in births(age, 162, 10, 2) {
            let width = Q12(0x300 + context.random.random_range(0..0x100)).to_f32();
            let height = Q12(0x400 + context.random.random_range(0..0x200)).to_f32();
            context
                .branch(None, ring)
                .start(EffectOperation::Mesh(launch_ring(ring, width, height)))?;
        }
        if age == 197 {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= 212))
    }
}

impl Ifrit {
    /// Builds Ifrit's rise, hold, fireball wind-up and lunge toward the targets.
    ///
    /// Native local ages 0..29 rise by `age * -2000 / 30`; 130..144 move by
    /// (0, -10, -20) and 145..147 by (0, 1000, 2000) per update; 148..167 fly
    /// along native Z from -5000 by 1500 per update at native Y 500. Path
    /// velocities use world axes, so Z and X apply the sampled frame heading.
    fn model(&self) -> ModelRecipe {
        let h = self.heading;
        // Bevy per-tick steps convert to per-second rates by 30.
        let step = |x: f32, y: f32, z: f32, ticks: u16| MotionPhase {
            ticks,
            travel: 0.0,
            velocity: Vec3::new(x * h, y, z * h) * BATTLE_RATE,
            acceleration: Vec3::ZERO,
        };
        ModelRecipe {
            asset: ModelAssetId(0),
            slot: ModelSlot(0),
            ticks: 168,
            anchor: FRAME,
            transform: Transform::from_rotation(Quat::from_xyzw(0.0, 1.0, 0.0, 0.0)),
            motion: Some(MotionPath {
                target: FRAME,
                offset: Vec3::ZERO,
                facing: MotionFacing::Fixed,
                phases: Cow::Owned(vec![
                    step(0.0, 2000.0 / 30.0 * BATTLE_SCALE, 0.0, 29),
                    step(0.0, 0.0, 0.0, 100),
                    step(0.0, 0.1, 0.2, 15),
                    step(0.0, -10.0, -20.0, 3),
                    // Native (0, 917, 5700) jumps to (0, 500, -5000).
                    step(0.0, 4.17, 107.0, 1),
                    step(0.0, 0.0, -15.0, 20),
                ]),
            }),
            ..ModelRecipe::DEFAULT
        }
    }
}

/// Builds the `FLAME_2` column that widens and rises over ten ticks, then fades over five.
///
/// Native X/Z scale `0x2000 + age * 0x800 / 10` and Y scale `age * 0x3000 / 10`
/// hold at `0x2800` and `0x3000` from age 10.
fn flame_column() -> MeshRecipe {
    let samples = (0..15)
        .map(|age| {
            let age = age as f32;
            if age < 10.0 {
                let width = 2.0 + age * 0.05;
                pose(
                    Vec3::ZERO,
                    Quat::IDENTITY,
                    Vec3::new(width, age * 0.3, width),
                    1.0,
                )
            } else {
                pose(
                    Vec3::ZERO,
                    Quat::IDENTITY,
                    Vec3::new(2.5, 3.0, 2.5),
                    1.0 - (age - 10.0) / 5.0,
                )
            }
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: MeshAssetId(FLAME_2),
        anchor: FRAME,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds a turning `FLAME_1` column that rises, then stretches and fades.
///
/// `tall` stretches Y by the larger factor; otherwise X takes it. `base` is
/// the dimensionless uniform scale. Native Y `-1200 - age * 2000 / 30` holds at
/// -3200 from age 30, and the yaw word advances by `0x40` per tick.
fn twin_flame(tall: bool, base: f32) -> MeshRecipe {
    let samples = (0..80)
        .map(|age| {
            let age = age as f32;
            let rotation = Quat::from_rotation_y(-age * 64.0 * Angle::RADIANS_PER_UNIT);
            if age < 30.0 {
                pose(
                    Vec3::new(0.0, 12.0 + age * 2000.0 / 30.0 * BATTLE_SCALE, 0.0),
                    rotation,
                    Vec3::splat(base),
                    1.0,
                )
            } else {
                let grown = age - 30.0;
                let large = 1.0 + grown * 5.0 / 50.0;
                let small = 1.0 + grown / 50.0;
                let scale = if tall {
                    Vec3::new(small, large, small)
                } else {
                    Vec3::new(large, small, small)
                };
                pose(
                    Vec3::new(0.0, 32.0, 0.0),
                    rotation,
                    scale * base,
                    1.0 - grown / 50.0,
                )
            }
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: MeshAssetId(FLAME_1),
        anchor: FRAME,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds an `EXP_2` shell that fades in, swells and fades out over 20 ticks.
///
/// `height` is the Bevy local height, `yaw` the native Q12 birth yaw and
/// `scale` the dimensionless birth scale. X/Z scale is
/// `scale * (1 + 3 * sin(age * 0x1000 / 20 / 4))` and the yaw advances by `0x80` per tick.
fn explosion(height: f32, yaw: f32, scale: f32) -> MeshRecipe {
    let samples = (0..20)
        .map(|age| {
            let age = age as f32;
            let swell = scale * (1.0 + 3.0 * (age * 4096.0 / 80.0 * Angle::RADIANS_PER_UNIT).sin());
            let opacity = if age < 10.0 {
                age / 10.0
            } else {
                1.0 - (age - 10.0) / 10.0
            };
            pose(
                Vec3::new(0.0, height, 0.0),
                Quat::from_rotation_y(-(yaw + age * 128.0) * Angle::RADIANS_PER_UNIT),
                Vec3::new(swell, scale, swell),
                opacity,
            )
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: MeshAssetId(EXP_2),
        anchor: FRAME,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds the fireball that flickers in beside Ifrit, then follows its lunge.
///
/// Native translation (0, -2500, 1500) moves by (0, -10, -20) per update for
/// 15 updates, then by (0, 1000, 2000). Rotation is X `0x100`, Y `0x800` and a
/// roll that grows by `0x10 + age * 0x30 / 18`; scale is (0x400, 0x400) with Z
/// `0x100 + age * 0x700 / 15`. Fade `0x1000 + age * -0x800 / 15` on even ages and
/// `0x1000 + age * -0x1000 / 15` on odd ages sets opacity `1 - fade / 0x1000`.
fn fireball() -> MeshRecipe {
    let mut roll = 0.0;
    let samples = (0..18u32)
        .map(|age| {
            let step = age.min(15) as f32;
            let lunge = age.saturating_sub(15) as f32;
            let y = -2500.0 - 10.0 * step + 1000.0 * lunge;
            let z = 1500.0 - 20.0 * step + 2000.0 * lunge;
            let opacity = match age {
                15.. => 1.0,
                _ if age % 2 == 0 => age as f32 * 0.5 / 15.0,
                _ => age as f32 / 15.0,
            };
            // Native X and Z angles keep and negate their sign about Bevy X and Z.
            let rotation = Quat::from_rotation_y(PI)
                * Quat::from_rotation_x(256.0 * Angle::RADIANS_PER_UNIT)
                * Quat::from_rotation_z(-roll * Angle::RADIANS_PER_UNIT);
            roll += 16.0 + (age + 1) as f32 * 48.0 / 18.0;
            pose(
                world_vec(Vec3::new(0.0, y, z)),
                rotation,
                Vec3::new(0.25, 0.25, (256.0 + age as f32 * 1792.0 / 15.0) / 4096.0),
                opacity,
            )
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: MeshAssetId(FIREBALL),
        anchor: FRAME,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds the launched flame that stretches along its path toward the targets.
///
/// Native translation (0, -1000, -5000 + age * 1500) and diagonal scale
/// (-0x300, 0x300, -(0x300 + age * 0x1500 / 20)) become a half turn about Y
/// with positive scale.
fn launch() -> MeshRecipe {
    let samples = (0..20)
        .map(|age| {
            let age = age as f32;
            pose(
                Vec3::new(0.0, 10.0, 50.0 - 15.0 * age),
                Quat::from_rotation_y(PI),
                Vec3::new(0.1875, 0.1875, (768.0 + age * 5376.0 / 20.0) / 4096.0),
                1.0,
            )
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: MeshAssetId(FIREBALL),
        anchor: FRAME,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds the ring left by the launched flame on its `ring`-th even age.
///
/// The ring stands 10 units behind the flame's position on that age and
/// grows from Q12 scale `0x300` toward `width` in X/Z and `height` in Y over ten
/// ticks, fading over its last five.
fn launch_ring(ring: u32, width: f32, height: f32) -> MeshRecipe {
    let launch_age = (ring * 2) as f32;
    // Native Z offset -1000 from the flame converts to +10 Bevy local Z.
    let position = Vec3::new(0.0, 10.0, 60.0 - 15.0 * launch_age);
    let samples = (0..10)
        .map(|age| {
            let amount = age as f32 / 10.0;
            let scale = Vec3::new(
                0.1875 + (width - 0.1875) * amount,
                0.1875 + (height - 0.1875) * amount,
                0.1875 + (width - 0.1875) * amount,
            );
            let opacity = if age < 5 {
                1.0
            } else {
                1.0 - (age - 5) as f32 / 5.0
            };
            pose(position, Quat::IDENTITY, scale, opacity)
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: MeshAssetId(RING),
        anchor: FRAME,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}
