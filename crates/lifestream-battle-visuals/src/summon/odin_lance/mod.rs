//! Defines Odin's Gunge Lance: the storm, the raised lance and its plunge on the target.
//!
//! [`OdinLance`] darkens the arena under flashes of lightning, rides the summon
//! model in, throws the lance into the sky and drops it onto frame 0's target
//! side with a burst of wind, a ring and smoke. Runtime controllers own the
//! model, meshes, sprites and arena fade.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Captures frame 0; starts the 394-tick camera. |
//! | 5 | Grows the portal mesh through 189; the sky flashes seven times through 201. |
//! | 5..=249 | Rain lines fall in frame 0; all of them vanish after 249. |
//! | 20 | Darkens the arena over 110 ticks; smoke streams in through 99 along 15 retained directions. |
//! | 99 | Shows Odin, who rides forward and brightens from black for 30 ticks. |
//! | 100 | Odin holds the lance through 261; smoke rises from his body through 129. |
//! | 101..=261 | Draws an additive quad from the lance's previous position, black, to its current position, raw RGB `(128, 0, 64)`. |
//! | 130 | Bursts 25 smoke puffs around Odin. |
//! | 261 | Narrows the camera to focal length 128 through 278. |
//! | 262 | Captures frame 1 at the lance point; the lance turns up and launches through 279. |
//! | 279 | Freezes Odin's motion through 313. |
//! | 280 | The lance flies into the sky and shrinks through 314; two cloud layers hang above through 314. |
//! | 300..=314 | The clouds clear and open; starts a quad light streak per tick. |
//! | 315 | Turns the arena color white, which shows the arena unchanged, through 379. |
//! | 315..=339 | Starts a triangle light streak per tick. |
//! | 338 | Removes Odin's model. |
//! | 339 | Narrows the camera to focal length 256 through 353. |
//! | 355 | Starts four wind meshes. |
//! | 360 | Drops the lance onto the target side. |
//! | 365 | Bursts the ring, the flash and smoke; shakes the camera; reveals result recipients. |
//! | 395 | Returns. |
//!
//! # Differences
//!
//! - The lance streak draws only while Odin holds the lance. Its quads at ages
//!   281..=314 and 361..=394 have no area: there the lance moves along its own
//!   axis, so all four corners lie on one line.
//! - Each cast starts the lance streak without a previous position, and the
//!   light streak and stream smoke yaw accumulators at zero; the original
//!   keeps these values from the previous cast (cross-cast state).
//!
//! # Compatibility notes
//!
//! - `KEMU` draws from the `SEFFECT1` page with palette row 8, which its
//!   table's page word `0x3a` and palette word `0x7a07` select on the
//!   PlayStation (`0x7a07 >> 6` is 488, less the texture palette origin 480).
//!   The PC release binds the descriptor's `SMOKE_X` texture instead and falls
//!   back to its palette row 0: the 32-pixel cells at V 160 cut the `SMOKE_X`
//!   puffs into squares, and the 20 additive puffs at Q12 scale `0x4000` form
//!   bright square blocks at age 365. Lifestream does not draw these blocks.

mod data;

use super::{heading, Summon};
use crate::native::{acceleration, velocity, velocity_vec, world, world_float, world_vec};
use lifestream_battle::authoring::{color, BATTLE_RATE};
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{palette_row, EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{
        EffectAsset, LmdGeometry, LmdSource, MeshSource, ModelSource, ShapeSource, SpriteFrames,
        SpriteSource, SpriteTextures,
    },
    behavior::{births, EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorRadial, ArenaFadeRecipe, ArenaTarget, CameraCommand, CameraMotion,
        CameraProgramSource, EffectAnchor, EffectOperation, FocalRecipe, FrameHeading, FrameRecipe,
        FrameSlot, LinePath, LineRecipe, LineSegment, LineVertex, MeshAnimation, MeshAssetId,
        MeshMotion, MeshRecipe, MeshSample, ModelAssetId, ModelRecipe, ModelShade, ModelSlot,
        MotionFacing, MotionPath, MotionPhase, OverlayRamp, ParticleDistribution,
        ParticleIntegrator, ParticleRecipe, PointSelection, PointTracking, Polygon, PolygonRecipe,
        PolygonShape, PolygonVertex, QuadTrailBuilder, QuadTrailFrame, QuadTrailRecipe,
        ScalarCurve, ShakeRecipe, SoundRecipe, SoundVoice, SpriteAssetId, SpriteChoice,
        SpriteColor, SpritePlayback, SpriteRecipe, SpriteScale, TrailQuad, TrailVertex,
        VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    table::MeshTable,
    BATTLE_SCALE,
};
use lifestream_render::model::ModelDepth;

use anyhow::Result;
use bevy::prelude::*;
use lifestream_formats::battle::CameraWordEasing;
use rand::{rngs::SmallRng, RngExt};
use std::{borrow::Cow, f32::consts::FRAC_PI_2, num::NonZeroU8, sync::Arc};

/// Declares the Gunge Lance entry, framed between the invocation and the source actor.
pub(crate) static ODIN_LANCE: EffectScript = EffectScript {
    name: "odin-lance",
    assets: OdinLance::ASSETS,
    entries: &EffectScriptEntry::start(&Summon::new(OdinLance {
        heading: 1.0,
        streak_yaw: 0,
        smoke_yaw: 0,
        smoke: [SmokeDirection::NEW; 15],
    })),
};

/// Plays Odin's storm, lance throw and plunge.
///
/// Frame 0 takes the X and Z of the lowest-lane target's attachment
/// point at ground level, faces along the signed world Z direction toward
/// source actor 0 and moves 34 world units along that heading, so the target
/// lies at frame-local Z -34.
#[derive(Clone)]
pub(crate) struct OdinLance {
    /// Invocation-owned world Z sign of frame forward, sampled at age 0 through [`heading`].
    pub heading: f32,
    /// Invocation-owned native yaw of the latest light streak, in `0x1000` units per turn.
    pub streak_yaw: i32,
    /// Invocation-owned native yaw that each new stream smoke direction turns, in `0x1000` units per turn.
    pub smoke_yaw: i32,
    /// Invocation-owned stream smoke directions; each birth tick visits one group of five.
    pub smoke: [SmokeDirection; 15],
}

/// Holds a retained stream smoke direction.
///
/// A visit with `visits` at zero draws a new direction; every visit turns the
/// yaw by `0x100`.
#[derive(Clone, Copy)]
pub(crate) struct SmokeDirection {
    /// Native X angle in `0x1000` units per turn.
    angle: i32,
    /// Native roll in `0x1000` units per turn, in `0x180..0x200`.
    roll: i32,
    /// Native speed in units per battle frame, in `100..150`.
    speed: i32,
    /// Visits left before the next redraw.
    visits: i32,
}

impl SmokeDirection {
    /// Supplies a direction that redraws on its first visit.
    const NEW: Self = Self {
        angle: 0,
        roll: 0,
        speed: 0,
        visits: 0,
    };
}

/// Identifies the `01` portal mesh.
const PORTAL: usize = 0;
/// Identifies the `GUNG` lance shaft mesh.
const SHAFT: usize = 1;
/// Identifies the `YARI_1` lance blade mesh.
const BLADE: usize = 2;
/// Identifies the `WIND_1` mesh.
const WIND: usize = 3;
/// Identifies the `RING_2` mesh.
const RING: usize = 4;
/// Identifies the `FLASH_1` mesh.
const FLASH: usize = 5;
/// Identifies the near `SKY_A` cloud layer.
const SKY_A: usize = 6;
/// Identifies the far `SKY_C` cloud layer.
const SKY_C: usize = 7;

/// Identifies the `SMOKE_X2` sprite bank.
const SMOKE: usize = 0;
/// Identifies the `KEMU_1` sprite bank.
const KEMU: usize = 1;
/// Selects the `SEFFECT1` palette row of the `KEMU_1` bank.
const KEMU_PALETTE: u8 = palette_row(0x7a07);

impl OdinLance {
    /// Declares the summon model, lance, portal, wind, ring and flash meshes and smoke banks.
    pub(crate) const ASSETS: &'static [EffectAsset] = &[
        EffectAsset::Model(ModelSource {
            asset: ModelAssetId(0),
            prefix: "ff7/data/battle/odin_gda",
        }),
        // Descriptor parameters 0xc8 and 0x32 select the mesh multipliers 200 and 50.
        // Descriptor 0x00b6 keeps the file blend, which sets no blend state, so
        // the portal uses the blend of the draw before it. Video of the
        // PC release shows a dark portal that darkens Odin as he rides through it,
        // so the portal subtracts its white center. The draw that sets this blend
        // is not identified.
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            ..MeshSource::new(
                PORTAL,
                "ff7/data/battle/summon/odin1/01.rsd",
                MeshBlend::Fixed(EffectBlend::Subtractive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 50.0,
            ..MeshSource::new(SHAFT, "ff7/data/battle/gung.rsd", MeshBlend::Source)
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 50.0,
            ..MeshSource::new(BLADE, "ff7/data/battle/yari_1.rsd", MeshBlend::Source)
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            ..MeshSource::new(
                WIND,
                "ff7/data/battle/summon/odin1/wind_1.rsd",
                MeshBlend::Source,
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            ..MeshSource::new(
                RING,
                "ff7/data/battle/summon/odin1/ring_2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            ..MeshSource::new(
                FLASH,
                "ff7/data/battle/summon/odin1/flash_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        // The cloud groups draw additively (their material blend is additive). The opened
        // shapes are the weight-one positions of the collapse.
        cloud(
            SKY_A,
            &data::SKY_A,
            "ff7/data/battle/cloud_1.tex",
            &data::SKY_A_OPEN,
        ),
        cloud(
            SKY_C,
            &data::SKY_C,
            "ff7/data/battle/cloud_2.tex",
            &data::SKY_A_OPEN,
        ),
        // Descriptor flags 0x2a38 draw half transparent.
        EffectAsset::Sprite(SpriteSource::new(
            SMOKE,
            "ff7/data/battle/summon/odin1/smoke_x2.s",
            SpriteTextures::Single("ff7/data/battle/summon/odin1/smoke_x.tex"),
            SpriteFrames::Range { start: 0, end: 16 },
            EffectBlend::Half,
        )),
        // Page word 0x3a names the `SEFFECT1` page.
        EffectAsset::Sprite(SpriteSource {
            palette: KEMU_PALETTE,
            ..SpriteSource::new(
                KEMU,
                "ff7/data/battle/summon/odin1/kemu_1.s",
                SpriteTextures::Single("ff7/data/battle/seffect1.tex"),
                SpriteFrames::Range { start: 0, end: 8 },
                EffectBlend::Additive,
            )
        }),
    ];
}

/// Declares a compiled cloud layer in native units with its opened shape.
const fn cloud(
    asset: usize,
    mesh: &'static MeshTable,
    texture: &'static str,
    open: &'static [[i16; 3]],
) -> EffectAsset {
    EffectAsset::Lmd(LmdSource {
        asset: MeshAssetId(asset),
        mesh: LmdGeometry::Table(mesh),
        uv_size: None,
        held_quads: 0,
        texture: Some(texture),
        shape: Some(ShapeSource::Positions(open)),
        scale: 1.0,
        blend: EffectBlend::Additive,
        depth: ModelDepth::Automatic,
        palette: 0,
    })
}

/// Defines frame 0's origin.
const FRAME: EffectAnchor = EffectAnchor::frame(0, Vec3::ZERO);

/// Selects the attachment point of the lowest-lane target, which the setup reads.
///
/// Bound target slot 0 is the first distinct recipient, and recipients follow AI lane order.
const TARGET_POINT: EffectAnchor = EffectAnchor::actor(0, PointSelection::Attachment(0));

/// Frame slot holding the target point captured at setup, with all axes and no turn.
const FLASH_SLOT: usize = 2;

/// Defines frame 1's origin: the lance point at the throw, in frame 0's axes.
const THROW: EffectAnchor = EffectAnchor::frame(1, Vec3::ZERO);

/// Defines the first age of the quad light streaks.
const QUAD_STREAK_AGE: u32 = 300;

/// Defines the first age of the triangle light streaks.
const TRIANGLE_STREAK_AGE: u32 = 315;

/// Lists the light streaks' raw gray on local ages 0..=9.
///
/// Ages 0..=4 are `(a * 0x1000 / 5) * 255 >> 12`; ages 5..=9 are
/// `((a - 5) * 0x1000 / 5) * -255 >> 12) + 255`.
const STREAK_GRAY: [u8; 10] = [0, 50, 101, 152, 203, 255, 204, 153, 102, 51];

/// Lists the quad streaks' shared native roll on main ages 300..=305; later ages use `0x300`.
///
/// The roll is `0x400 + (w * -0x100 >> 12)`, where `w` applies `sin(x >> 2)`
/// four times to `(age - 300) * 0x1000 / 15`.
const QUAD_STREAK_ROLL: [i32; 6] = [0x400, 0x39e, 0x350, 0x322, 0x30c, 0x303];

/// Returns the streak gray on local age `age` as normalized RGB.
fn streak_gray(age: usize) -> Vec3 {
    Vec3::splat(color::flat(i32::from(
        STREAK_GRAY.get(age).copied().unwrap_or(0),
    )))
}

/// Builds the light streak born on main age `age` with native yaw `yaw`.
///
/// Quads born on ages 300..=314 sit at native `(0, -22000, 0)` with corners
/// `(2000, 0, -100)` and `(2000, 0, 100)` black and `(4000, 0, -300)` and
/// `(4000, 0, 300)` gray; their roll follows the shared roll of each drawn age.
/// Triangles born on ages 315..=339 sit at native `(0, -9000, 3400)` at Q12
/// scale `0x4000` with a gray apex at the origin and black corners
/// `(3000, 0, -width)` and `(3000, 0, width)`, at the fixed `roll`. A streak
/// born `i` ticks after its family's first age draws `min(10, n - i)` ticks,
/// where `n` is 15 for quads and 25 for triangles.
fn light_streak(age: u32, yaw: i32, roll: i32, width: i32) -> EffectOperation {
    let quad = age < TRIANGLE_STREAK_AGE;
    let (first, total) = if quad {
        (QUAD_STREAK_AGE, 15)
    } else {
        (TRIANGLE_STREAK_AGE, 25)
    };
    let index = age.saturating_sub(first) as usize;
    let draws = 10.min(total - index.min(total));
    let frames: Arc<[PolygonShape]> = (0..draws)
        .map(|local| {
            let gray = streak_gray(local);
            let corner =
                |rotation: Quat, translation: IVec3, point: IVec3, color: &Vec3| PolygonVertex {
                    position: world_float(translation) + rotation * world_float(point),
                    offset: Vec2::ZERO,
                    color: *color,
                };
            if quad {
                let roll = QUAD_STREAK_ROLL
                    .get(index + local)
                    .copied()
                    .unwrap_or(0x300);
                let rotation = euler_yxz(IVec3::new(0, yaw, roll));
                let center = IVec3::new(0, -22000, 0);
                PolygonShape::Quad([
                    corner(rotation, center, IVec3::new(2000, 0, -100), &Vec3::ZERO),
                    corner(rotation, center, IVec3::new(2000, 0, 100), &Vec3::ZERO),
                    corner(rotation, center, IVec3::new(4000, 0, -300), &gray),
                    corner(rotation, center, IVec3::new(4000, 0, 300), &gray),
                ])
            } else {
                // Q12 scale 0x4000 multiplies the local corners by four.
                let rotation = euler_yxz(IVec3::new(0, yaw, roll));
                let center = IVec3::new(0, -9000, 3400);
                PolygonShape::Triangle([
                    corner(rotation, center, IVec3::ZERO, &gray),
                    corner(
                        rotation,
                        center,
                        IVec3::new(3000, 0, -width) * 4,
                        &Vec3::ZERO,
                    ),
                    corner(
                        rotation,
                        center,
                        IVec3::new(3000, 0, width) * 4,
                        &Vec3::ZERO,
                    ),
                ])
            }
        })
        .collect();
    EffectOperation::Polygons(PolygonRecipe::new(
        FRAME,
        Arc::new([Polygon { delay: 0, frames }]),
    ))
}

/// Defines the camera program in frame-local Bevy axes.
///
/// Native `(x, y, z)` becomes Bevy `(x, -y, -z)` at scale 0.01. Easing `0x3a0`
/// applies three quarter-sine passes with weight 0xa0 / 256, which shape `0x39f`
/// reproduces. The original
/// `0xfd80` applies three mirrored passes with weight 0x80 / 256, which shape
/// `-0x37f` reproduces.
const CAMERA: CameraProgramSource = CameraProgramSource {
    anchor: FRAME,
    follow: false,
    ticks: 394,
    commands: &[
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 10.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-30.0, 10.0, -80.0))),
        CameraCommand::focus(CameraMotion::Hold(69)),
        CameraCommand::eye(CameraMotion::Hold(69)),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 0.0, -10.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-100.0, 50.0, -120.0))),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 30,
            target: Vec3::new(0.0, 15.0, 5.0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 30,
            target: Vec3::new(-50.0, 50.0, -30.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(30)),
        CameraCommand::eye(CameraMotion::Hold(30)),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 10.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 5.0, -50.0))),
        CameraCommand::focus(CameraMotion::Hold(60)),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 60,
            target: Vec3::new(100.0, 10.0, -80.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 23.0, 4.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-4.0, 23.0, -1.0))),
        CameraCommand::focus(CameraMotion::Hold(15)),
        CameraCommand::eye(CameraMotion::Hold(15)),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 45,
            target: Vec3::new(0.0, 18.0, 5.0),
        }),
        CameraCommand::eye(CameraMotion::Distance {
            ticks: 45,
            target: Vec3::new(-50.0, 5.0, -50.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 25.0, 10.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-20.0, 8.0, 10.0))),
        CameraCommand::focus(CameraMotion::Hold(12)),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 12,
            target: Vec3::new(-40.0, 5.0, 25.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 0.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-5.0, 50.0, -5.0))),
        CameraCommand::focus(CameraMotion::Hold(18)),
        CameraCommand::eye(CameraMotion::Interpolate {
            ticks: 18,
            target: Vec3::new(0.0, 250.0, -15.0),
            easing: CameraWordEasing::Shape(0x39f),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 200.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 180.0, 40.0))),
        CameraCommand::focus(CameraMotion::Hold(35)),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 35,
            target: Vec3::new(0.0, 185.0, 30.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 0.0, -30.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 50.0, 100.0))),
        CameraCommand::focus(CameraMotion::Hold(25)),
        CameraCommand::eye(CameraMotion::Hold(25)),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 0.0, -34.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 300.0, -64.0))),
        CameraCommand::focus(CameraMotion::Hold(15)),
        CameraCommand::eye(CameraMotion::Interpolate {
            ticks: 15,
            target: Vec3::new(0.0, 100.0, -44.0),
            easing: CameraWordEasing::Shape(-0x37f),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 80.0, -30.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 20.0, -120.0))),
        CameraCommand::eye(CameraMotion::Hold(10)),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 10,
            target: Vec3::new(0.0, 10.0, -50.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(30)),
        CameraCommand::eye(CameraMotion::Hold(30)),
        CameraCommand::End,
    ],
};

/// Lists the flash ages: main age 5 plus local ages 20, 43, 80, 83, 105, 150 and 196.
const FLASHES: [u32; 7] = [25, 48, 85, 88, 110, 155, 201];

/// Returns the arena darkening weight and color for an invocation age.
///
/// Stage fade `0xff0` rises over 110 ticks from age 20 toward raw RGB
/// (16, 16, 0). From age 315 the sweep moves the signed fade toward `-0x1000`
/// over 15 ticks, holds 10 and recovers over 40; nonpositive fades use white
/// with the negated weight. The weight multiplies the arena by white mixed
/// toward the color, so the white phase leaves the arena unchanged.
fn darkness(age: u32) -> (f32, Vec3) {
    let dark = color::flat_rgb(IVec3::new(16, 16, 0));
    let full = color::stage_weight(0xff0);
    let signed = match age {
        _ if age < 20 => 0.0,
        _ if age < 315 => full * ((age - 19) as f32 / 110.0).min(1.0),
        _ if age < 330 => full + (-1.0 - full) * ((age - 314) as f32 / 15.0),
        _ if age < 340 => -1.0,
        _ if age < 380 => -1.0 + (age - 339) as f32 / 40.0,
        _ => 0.0,
    };
    if signed > 0.0 {
        (signed, dark)
    } else {
        (-signed, Vec3::ONE)
    }
}

/// Returns Odin's frame-local position at model age `age`.
///
/// Native `(0, -1000, -3000)` moves by (0, 33, 100) per update for 30
/// updates.
fn rider(age: u32) -> Vec3 {
    let steps = (age + 1).min(30) as f32;
    Vec3::new(
        0.0,
        (1000.0 - 33.0 * steps) * BATTLE_SCALE,
        (3000.0 - 100.0 * steps) * BATTLE_SCALE,
    )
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

/// Builds a frame-anchored mesh clip from per-tick samples.
fn clip(mesh: usize, anchor: EffectAnchor, samples: Vec<MeshSample>) -> MeshRecipe {
    MeshRecipe {
        mesh: MeshAssetId(mesh),
        anchor,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Eases Q12 `progress` with the packed easing word `easing`.
///
/// The signed high byte is the pass count and the low byte the weight `w`. A
/// positive count applies the quarter sine to the progress that many times; a
/// nonpositive count applies it `-count` times to `1 - progress` and
/// complements the result. The return value is `(eased * w + progress * (256 - w)) / 256`.
fn ease(progress: f32, easing: i16) -> f32 {
    let passes = easing >> 8;
    let weight = f32::from(easing & 0xff) / 256.0;
    let quarter =
        |start: f32, count: i16| (0..count).fold(start, |value, _| (value * FRAC_PI_2).sin());
    let eased = if passes > 0 {
        quarter(progress, passes)
    } else {
        1.0 - quarter(1.0 - progress, -passes)
    };
    eased * weight + progress * (1.0 - weight)
}

/// Returns the Q12 phase progress `index * 0x1000 / count`, with truncated division, as a fraction.
fn progress(index: u32, count: u32) -> f32 {
    Q12::ratio(index as i32, count.max(1) as i32).to_f32()
}

/// Returns the native vector `(0, cos, sin) * length >> 12` of a native X angle, with truncated Q12 sine and cosine.
fn swing(angle: i32, length: i32) -> IVec2 {
    let (sin, cos) = Trig::F32Trunc.sin_cos(Angle(angle));
    IVec2::new(cos.mul(length), sin.mul(length))
}

/// Builds the lance launch on main ages 262..=279 in frame 1, which starts at the lance point.
///
/// The lance turns to native X angle `0x7cb` and moves by
/// `(0, cos, sin) * 30000 * ease(t, 0xfc80)`, where `t` is `i * 0x1000 / 18`.
/// Its Q12 scale is `0x1000 + 2 * ease(t, 0xfd80)`.
fn launch() -> Vec<MeshSample> {
    let travel = swing(0x7cb, 30000);
    // The packed easing words 0xfc80 and 0xfd80 are negative 16-bit values.
    let (position, scale) = (0xfc80u16 as i16, 0xfd80u16 as i16);
    (0..18)
        .map(|index| {
            let t = progress(index, 18);
            let eased = ease(t, position);
            // Native (0, y, z) converts to Bevy (0, -y, -z) * 0.01.
            let offset = Vec3::new(0.0, -travel.x as f32, -travel.y as f32) * eased * BATTLE_SCALE;
            pose(
                offset,
                euler_yxz(IVec3::new(0x7cb, 0, 0)),
                Vec3::splat(1.0 + 2.0 * ease(t, scale)),
                1.0,
            )
        })
        .collect()
}

/// Builds the lance flight into the sky on main ages 280..=314 in frame 0.
///
/// With `v = (0, cos, sin) * 7000` of native X angle `0x540`, the lance starts
/// at native `(0, -20000 - v.y, -v.z)` and moves by `v * 35 / 20 * ease(t, 0x1ff)`,
/// where `t` is `j * 0x1000 / 35`. Its Q12 scale `s` is
/// `0xf000 - ease(t, 0x4ff) * 0xee00`. Before the scale and turn, the lance
/// moves along its native Y axis by `0xa79 - s * 0xa79`.
fn flight() -> Vec<MeshSample> {
    let swing = swing(0x540, 7000);
    let start = IVec2::new(-20000 - swing.x, -swing.y);
    let travel = swing * 35 / 20;
    let rotation = euler_yxz(IVec3::new(0x540, 0, 0));
    (0..35)
        .map(|index| {
            let t = progress(index, 35);
            let eased = ease(t, 0x1ff);
            let native = start.as_vec2() + travel.as_vec2() * eased;
            let scale = (0xf000 as f32 - ease(t, 0x4ff) * 0xee00 as f32) / 4096.0;
            let lift = 0xa79 as f32 * (1.0 - scale);
            // Native (0, y, z) converts to Bevy (0, -y, -z) * 0.01; the lift follows native +Y.
            let translation = world_vec(Vec3::new(0.0, native.x, native.y))
                + rotation * Vec3::new(0.0, -lift * scale * BATTLE_SCALE, 0.0);
            pose(translation, rotation, Vec3::splat(scale), 1.0)
        })
        .collect()
}

/// Returns the cloud opening weight on main age `age`.
///
/// Ages 300..=314 apply the truncated Q12 quarter sine four times to
/// `(age - 300) * 0x1000 / 15`; the weight holds before and after.
fn opening(age: u32) -> f32 {
    let local = age.clamp(300, 314) - 300;
    let mut weight = Q12::ratio(local as i32, 15).0;
    for _ in 0..4 {
        weight = Q12::from_f32_trunc((Q12(weight).to_f32() * FRAC_PI_2).sin()).0;
    }
    Q12(weight).to_f32()
}

/// Builds a cloud layer over main ages 280..=314 in frame 0.
///
/// The near layer sits at native `(0, -20000, 0)`. The far layer sits at
/// native `(x, -19850, 0)`, where `x` starts at -95 and grows by 5 per tick to
/// 0 at age 299. Both mix toward black by Q12 `0xc00` through age 299, clear
/// over five ticks and open by [`opening`] from age 300, while the near layer
/// turns by native yaw `+8` per tick and the far layer by `-8`.
fn collapse(far: bool) -> Vec<MeshSample> {
    (0..35u32)
        .map(|local| {
            let age = 280 + local;
            let x = if far {
                (-95 + 5 * local.min(19) as i32) as f32
            } else {
                0.0
            };
            let y = if far { -19850.0 } else { -20000.0 };
            let turn = local.saturating_sub(19) as i32 * if far { -8 } else { 8 };
            let fade = match local {
                0..20 => 0xc00,
                20..25 => 0xc00 - Q12::ratio((local - 20) as i32, 5).mul(0xc00),
                _ => 0,
            };
            let opening = if local < 20 { 0.0 } else { opening(age) };
            MeshSample {
                // Native (x, y, 0) converts to Bevy (x, -y, 0) * 0.01.
                transform: Transform::from_xyz(x * BATTLE_SCALE, -y * BATTLE_SCALE, 0.0)
                    .with_rotation(euler_yxz(IVec3::new(0, turn, 0))),
                display_mix: Vec4::new(0.0, 0.0, 0.0, Q12(fade).to_f32()),
                shape: opening,
                ..MeshSample::IDENTITY
            }
        })
        .collect()
}

/// Defines the age of the first rain lines.
const RAIN_AGE: u32 = 5;

/// Defines the number of rain frames; every rain line vanishes after the last one.
const RAIN_TICKS: u32 = 245;

/// Returns the rain lines born on rain frame `local`, or `None` when none is born.
///
/// The Q12 rate is `0x80` through frame 109, rises by
/// `trunc((local - 110) * 0x1000 / 15) * 0xe80 >> 12` over 15 frames and holds
/// `0xf00` from frame 125. A frame births `((rate * local & 0xff) + rate) >> 8`
/// lines. Each line starts at native `X = -4500..4500`, `Y = -5000..-4500` and
/// `Z = 0..5000` in frame 0 and moves by native `(0, 500, -50)` per frame. It
/// draws from its point, black, to its next point, raw grey `0x80`, while the
/// next point stays at or above the ground, from its birth frame.
fn rain(random: &mut SmallRng, local: u32) -> Option<LineRecipe> {
    let local = local as i32;
    let rate = match local {
        0..110 => 0x80,
        110..125 => Q12::ratio(local - 110, 15).mul(0xe80) + 0x80,
        _ => 0xf00,
    };
    let count = (((rate * local) & 0xff) + rate) >> 8;
    let last = RAIN_TICKS as i32 - 1;
    let segments: Vec<_> = (0..count)
        .filter_map(|_| {
            let x = random.random_range(0..9000) - 4500;
            let y = random.random_range(0..500) - 5000;
            let z = random.random_range(0..5000);
            // Native (x, y, z) converts to frame-local Bevy (x, -y, -z) * 0.01.
            let point = |step: i32| world(IVec3::new(x, y + 500 * step, z - 50 * step));
            // The line draws while y + 500 * (step + 1) <= 0 and the rain lasts.
            let draws = (-y / 500).min(last - local + 1);
            let frames: Arc<[[LineVertex; 2]]> = (0..draws)
                .map(|step| {
                    [
                        LineVertex {
                            position: point(step),
                            color: Vec3::ZERO,
                        },
                        LineVertex {
                            position: point(step + 1),
                            color: Vec3::splat(color::flat(128)),
                        },
                    ]
                })
                .collect();
            (!frames.is_empty()).then_some(LineSegment {
                delay: 0,
                path: LinePath::Samples(frames),
            })
        })
        .collect();
    (!segments.is_empty()).then(|| LineRecipe::new(FRAME, segments.into()))
}

/// Defines the smoke color: raw RGB 32.
///
/// The bank's half-alpha blend of a quarter-bright texture darkens the scene behind the puff.
const SMOKE_COLOR: Vec4 = Vec4::new(
    color::modulation(32),
    color::modulation(32),
    color::modulation(32),
    1.0,
);

/// Scales the stream, radial and attached smoke puffs.
///
/// Their sprite matrices hold Q12 scale `0x2000` on the diagonal, so each puff
/// draws at twice the bank's frame size.
const SMOKE_SCALE: f32 = 2.0;

/// Defines a smoke sprite birth from `bank` at `anchor`.
fn smoke(bank: usize, anchor: EffectAnchor, playback: SpritePlayback, scale: f32) -> SpriteRecipe {
    SpriteRecipe {
        assets: SpriteChoice::Fixed(SpriteAssetId(bank)),
        playback,
        anchor,
        scale: SpriteScale::uniform(scale),
        ..SpriteRecipe::DEFAULT
    }
}

/// Builds a radial smoke puff from the visual random stream.
///
/// The native draws, in order, are the X angle `p = (rand & 0xff) + 0x100`, the
/// Y angle `y = (rand & 0x3ff) - 0x200`, the radius `r = rand % 200 + 300` and the
/// speed `s = rand % 100 + 200`. The puff starts at native `(r sin y, 0, r cos y)`
/// in frame 0 and moves by `Ry(y) * Rx(p) * (0, 0, s)` per battle frame, so the
/// puffs rise and spread within 45 degrees of the target direction. After each move,
/// X and Z velocity scale by `0xf00 / 0x1000` and Y by `0x1080 / 0x1000`.
fn radial_puff(random: &mut SmallRng) -> ParticleRecipe {
    let pitch = (random.random::<u32>() & 0xff) as i32 + 0x100;
    let yaw = (random.random::<u32>() & 0x3ff) as i32 - 0x200;
    let radius = random.random_range(0..200) as f32 + 300.0;
    let speed = random.random_range(0..100) as f32 + 200.0;
    let angle = yaw as f32 * Angle::RADIANS_PER_UNIT;
    let start = Vec3::new(radius * angle.sin(), 0.0, radius * angle.cos());
    // Native (0, 0, s) per battle frame turns by the native pitch and yaw.
    let velocity = euler_yxz(IVec3::new(pitch, yaw, 0)) * velocity_vec(Vec3::new(0.0, 0.0, speed));
    ParticleRecipe {
        sprite: SpriteRecipe {
            color: SpriteColor::Fixed { color: SMOKE_COLOR },
            ..smoke(
                SMOKE,
                EffectAnchor::frame(0, world_vec(start)),
                SpritePlayback::Bank,
                SMOKE_SCALE,
            )
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: Vec3::ZERO },
            velocity: VectorSpread::Fixed { value: velocity },
        },
        velocity_scale: Vec3::new(
            Q12(0xf00).to_f32(),
            Q12(0x1080).to_f32(),
            Q12(0xf00).to_f32(),
        ),
        integrator: ParticleIntegrator::PositionFirst,
        ..ParticleRecipe::DEFAULT
    }
}

/// Builds KEMU spark `index` of 20 from the visual random stream.
///
/// The native angle is `index * 0x1000 / 20 + rand % 0xcc` and the speed
/// `rand % 200 + 200`, so the sparks spread evenly around the plunge point
/// `(0, 0, 3400)` in frame 0. They move by `(sin a, 0, cos a) * speed` per battle
/// frame, X and Z damping by `0xe00 / 0x1000` and Y accelerating by -15.
fn kemu_spark(index: i32, random: &mut SmallRng) -> ParticleRecipe {
    let angle =
        (Q12::ratio(index, 20).0 + random.random_range(0..0xcc)) as f32 * Angle::RADIANS_PER_UNIT;
    let speed = random.random_range(0..200) as f32 + 200.0;
    // Native velocity per update is (sin a, 0, cos a) * speed.
    let velocity = velocity_vec(Vec3::new(angle.sin(), 0.0, angle.cos()) * speed);
    ParticleRecipe {
        // Ray offset `scale * -16 >> 9` with scale 0x4000 is -512 native.
        sprite: SpriteRecipe {
            palettes: SpriteChoice::Fixed(KEMU_PALETTE),
            ..smoke(
                KEMU,
                EffectAnchor {
                    radial: AnchorRadial::Fixed { distance: -5.12 },
                    ..EffectAnchor::frame(0, Vec3::new(0.0, 0.0, -34.0))
                },
                SpritePlayback::Bank,
                4.0,
            )
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: Vec3::ZERO },
            velocity: VectorSpread::Fixed { value: velocity },
        },
        // Native Y acceleration -15 per update squared points up.
        acceleration: acceleration(IVec3::new(0, -15, 0)),
        velocity_scale: Vec3::new(Q12(0xe00).to_f32(), 1.0, Q12(0xe00).to_f32()),
        integrator: ParticleIntegrator::PositionFirst,
        ..ParticleRecipe::DEFAULT
    }
}

/// Builds a stream smoke puff born on emitter tick `birth` at frame-local `position` with world `velocity`.
///
/// The puff draws group 0 at raw RGB 32 while `birth + age < 80`, then fades by
/// `32 * (birth + age - 80) / 15`. It draws while `age < 45` and
/// `birth + age < 95`. After each move, native X and Y velocity scale by
/// `0xff0 / 0x1000` and Z by `0x1040 / 0x1000`.
fn stream_puff(position: Vec3, velocity: Vec3, birth: u32) -> ParticleRecipe {
    let ticks = 45.min(95 - birth.min(94));
    // Raw RGB 32 dims the puff to about a quarter.
    let gray = |combined: u32| {
        let fade = Q12::ratio(combined.saturating_sub(80) as i32, 15).mul(32);
        let level = color::modulation((32 - fade).max(0));
        Vec4::new(level, level, level, 1.0)
    };
    let last = ticks - 1;
    // The fade starts at local age 80 - birth, which is at least 1 for births below 80.
    let start = 80u32.saturating_sub(birth);
    let color = if start < last {
        SpriteColor::Fade {
            from: gray(80),
            to: gray(birth + last),
            start: start as u16,
            end: last as u16,
        }
    } else {
        SpriteColor::Fixed { color: gray(80) }
    };
    ParticleRecipe {
        sprite: SpriteRecipe {
            color,
            ..smoke(
                SMOKE,
                EffectAnchor::frame(0, position),
                SpritePlayback::Hold {
                    frame: SpriteChoice::Fixed(0),
                    ticks: ticks as u16,
                },
                SMOKE_SCALE,
            )
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: Vec3::ZERO },
            velocity: VectorSpread::Fixed { value: velocity },
        },
        velocity_scale: Vec3::new(Q12(4080).to_f32(), Q12(4080).to_f32(), Q12(4160).to_f32()),
        integrator: ParticleIntegrator::PositionFirst,
        ..ParticleRecipe::DEFAULT
    }
}

impl EffectBehavior for OdinLance {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            self.heading = heading(context);
        }
        let rain = age
            .checked_sub(RAIN_AGE)
            .filter(|local| *local < RAIN_TICKS)
            .and_then(|local| rain(&mut context.random, local));
        let streak = (QUAD_STREAK_AGE..TRIANGLE_STREAK_AGE + 25)
            .contains(&age)
            .then(|| {
                let random = &mut context.random;
                // Each streak turns the shared yaw by 0x400 + (rand & 0x7ff).
                self.streak_yaw += 0x400 + random.random_range(0..0x800);
                if age < TRIANGLE_STREAK_AGE {
                    // Quads follow the shared roll of each drawn age.
                    light_streak(age, self.streak_yaw, 0, 0)
                } else {
                    let roll = 0x280 + random.random_range(0..0x80);
                    let width = random.random_range(0..200) + 100;
                    light_streak(age, self.streak_yaw, roll, width)
                }
            });
        let radial: Vec<(u32, Vec<ParticleRecipe>)> = births(age, 130, 5, 1)
            .map(|birth| {
                let puffs = (0..5).map(|_| radial_puff(&mut context.random)).collect();
                (birth, puffs)
            })
            .collect();
        let sparks: Vec<ParticleRecipe> = if age == 365 {
            (0..20)
                .map(|index| kemu_spark(index, &mut context.random))
                .collect()
        } else {
            Vec::new()
        };
        let mut effect = context.branch(None, 0);
        if let Some(streak) = streak {
            effect.start(streak)?;
        }
        if let Some(rain) = rain {
            effect.start(EffectOperation::Lines(rain))?;
        }
        if (20..381).contains(&age) {
            let (weight, color) = darkness(age);
            effect.start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(vec![weight]),
                    color,
                },
                target: ArenaTarget::Modulate,
            })?;
        }
        if FLASHES.contains(&age) {
            effect.start(EffectOperation::ScreenOverlay(OverlayRamp::Rise {
                updates: NonZeroU8::MIN,
            }))?;
        }
        // Intensity 65535 drops by 32768 per draw, so each flash lasts two ticks.
        if FLASHES.iter().any(|flash| flash + 1 == age) {
            if let Some(updates) = NonZeroU8::new(2) {
                effect.start(EffectOperation::ScreenOverlay(OverlayRamp::Reverse {
                    updates,
                }))?;
            }
        }
        match age {
            0 => {
                // The center takes X and Z from the lowest-lane target's attachment
                // point; native center offset 3400 converts to 34 world units along
                // the captured heading.
                effect.start(EffectOperation::CaptureFrame(FrameRecipe {
                    axes: Vec3::new(1.0, 0.0, 1.0),
                    ..FrameRecipe::along_z(
                        0,
                        TARGET_POINT,
                        EffectAnchor::source(PointSelection::Index(0)),
                        34.0,
                    )
                }))?;
                // The flash later shows at the target point as it stood at setup.
                effect.start(EffectOperation::CaptureFrame(FrameRecipe {
                    axes: Vec3::ONE,
                    heading: FrameHeading::Direction(Vec3::Z),
                    offset: Vec3::ZERO,
                    ..FrameRecipe::along_z(FLASH_SLOT, TARGET_POINT, TARGET_POINT, 0.0)
                }))?;
                effect.start(EffectOperation::WordCamera(CAMERA.load()?))?;
            }
            5 => {
                for sound in [595, 596, 597] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
                // Scale grows to 0xc00 over 15 ticks, holds 110 and shrinks over 60. The
                // portal sits at native (0, -2000, -3000) in frame 0.
                let samples = (0..185)
                    .map(|age| {
                        let scale = match age {
                            0..15 => 0.75 * age as f32 / 15.0,
                            15..125 => 0.75,
                            _ => 0.75 * (1.0 - (age - 125) as f32 / 60.0),
                        };
                        pose(
                            world_float(IVec3::new(0, -2000, -3000)),
                            Quat::IDENTITY,
                            Vec3::splat(scale),
                            1.0,
                        )
                    })
                    .collect();
                effect.start(EffectOperation::Mesh(clip(PORTAL, FRAME, samples)))?;
            }
            99 => effect.start(EffectOperation::Model(self.model()))?,
            100 => {
                for mesh in [SHAFT, BLADE] {
                    effect.start(EffectOperation::Mesh(held(mesh)))?;
                }
                effect.start(EffectOperation::QuadTrail(QuadTrailRecipe::new(
                    vec![
                        EffectAnchor::model_local(0, PointSelection::Index(8), LANCE_ENDS[0]),
                        EffectAnchor::model_local(0, PointSelection::Index(8), LANCE_ENDS[1]),
                    ],
                    STREAK_FRAMES,
                    STREAK_FRAMES,
                    Arc::new(LanceStreak),
                )))?;
            }
            130 => {
                for sound in [598, 599] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
            }
            190 => {
                for sound in [600, 601, 602] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
            }
            // Focal length 128 holds over 261..278; removal restores 512 at 279.
            261 => effect.start(EffectOperation::Focal(FocalRecipe {
                ticks: 18,
                start: 128,
                end: 128,
            }))?,
            262 => {
                // Frame 1 keeps the lance point of the throw with frame 0's heading.
                effect.start(EffectOperation::CaptureFrame(FrameRecipe {
                    slot: FrameSlot(1),
                    origin: EffectAnchor::model(0, PointSelection::Index(8)),
                    axes: Vec3::ONE,
                    heading: FrameHeading::Axis {
                        toward: EffectAnchor::source(PointSelection::Index(0)),
                        axis: Vec3::Z,
                    },
                    offset: Vec3::ZERO,
                    reach: None,
                    floor: false,
                }))?;
                let samples = launch();
                for mesh in [SHAFT, BLADE] {
                    effect.start(EffectOperation::Mesh(clip(mesh, THROW, samples.clone())))?;
                }
            }
            280 => {
                let samples = flight();
                for mesh in [SHAFT, BLADE] {
                    effect.start(EffectOperation::Mesh(clip(mesh, FRAME, samples.clone())))?;
                }
                for (mesh, samples) in [(SKY_A, collapse(false)), (SKY_C, collapse(true))] {
                    effect.start(EffectOperation::Mesh(clip(mesh, FRAME, samples)))?;
                }
            }
            300 => {
                for sound in [603, 604, 605] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
            }
            338 => effect.start(EffectOperation::RemoveModel(ModelSlot(0)))?,
            // Focal length 256 holds over 339..353; removal restores 512 at 354.
            339 => effect.start(EffectOperation::Focal(FocalRecipe {
                ticks: 15,
                start: 256,
                end: 256,
            }))?,
            360 => {
                // Native (0, -17700, 3400) falls by 3000 on each of the first five updates.
                for mesh in [SHAFT, BLADE] {
                    let samples = (0..35)
                        .map(|age| {
                            let fall = (age + 1).min(5) as f32 * 30.0;
                            pose(
                                Vec3::new(0.0, 177.0 - fall, -34.0),
                                Quat::IDENTITY,
                                Vec3::ONE,
                                1.0,
                            )
                        })
                        .collect();
                    effect.start(EffectOperation::Mesh(clip(mesh, FRAME, samples)))?;
                }
            }
            365 => {
                for sound in [606, 607, 608] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
                let target = EffectAnchor::frame(0, Vec3::new(0.0, 0.0, -34.0));
                // Ring scale `sin((age * 0x1000 / 15) / 4) * 0x3000` fades in after five ticks.
                let ring = (0..15)
                    .map(|age| {
                        let scale = 3.0 * (age as f32 / 15.0 * FRAC_PI_2).sin();
                        let opacity = if age < 5 {
                            1.0
                        } else {
                            1.0 - (age - 5) as f32 / 10.0
                        };
                        pose(Vec3::ZERO, Quat::IDENTITY, Vec3::splat(scale), opacity)
                    })
                    .collect();
                effect.start(EffectOperation::Mesh(clip(RING, target.clone(), ring)))?;
                // The flash grows to 0x4000 over five ticks at the setup target point,
                // then fades over five.
                let flash = (0..10u32)
                    .map(|age| {
                        let scale = 4.0 * age.min(5) as f32 / 5.0;
                        let opacity = 1.0 - age.saturating_sub(5) as f32 / 5.0;
                        pose(Vec3::ZERO, Quat::IDENTITY, Vec3::splat(scale), opacity)
                    })
                    .collect();
                effect.start(EffectOperation::Mesh(MeshRecipe {
                    motion: Some(MeshMotion::Camera),
                    ..clip(FLASH, EffectAnchor::frame(FLASH_SLOT, Vec3::ZERO), flash)
                }))?;
                for spark in sparks.iter().cloned() {
                    effect.start(EffectOperation::ParticleBurst(spark))?;
                }
                // Native stage shake 200 falls over ten ticks.
                effect.start(EffectOperation::Camera(
                    ShakeRecipe {
                        ticks: 10,
                        axis: Vec3::Y,
                        amplitude: ScalarCurve {
                            start: 2.0,
                            linear: -0.2,
                            quadratic: 0.0,
                        },
                    }
                    .sample()?,
                ))?;
            }
            _ => {}
        }
        // Three puffs per tick leave random model points and drift up and away.
        for birth in births(age, 100, 30, 1) {
            effect
                .birth(birth)
                .start(EffectOperation::ParticleBurst(ParticleRecipe {
                    sprite: SpriteRecipe {
                        color: SpriteColor::Fixed { color: SMOKE_COLOR },
                        ..smoke(
                            SMOKE,
                            EffectAnchor::model(0, PointSelection::Random),
                            SpritePlayback::Bank,
                            SMOKE_SCALE,
                        )
                    },
                    count: 3,
                    distribution: ParticleDistribution::Independent {
                        // Native center-local X -1200..-801, Y -200..199 and Z 300..699
                        // convert to world Bevy `(h x, -y, -h z) * 0.01` for the frame heading `h`.
                        position: VectorSpread::BoxRange {
                            min: Vec3::new(
                                (-12.0 * self.heading).min(-8.01 * self.heading),
                                -1.99,
                                (-6.99 * self.heading).min(-3.0 * self.heading),
                            ),
                            max: Vec3::new(
                                (-12.0 * self.heading).max(-8.01 * self.heading),
                                2.0,
                                (-6.99 * self.heading).max(-3.0 * self.heading),
                            ),
                        },
                        // Native Y -20 and Z -40 per update convert by 0.01 * 30.
                        velocity: VectorSpread::Fixed {
                            value: Vec3::new(0.0, 20.0, 40.0 * self.heading)
                                * BATTLE_SCALE
                                * BATTLE_RATE,
                        },
                    },
                    ..ParticleRecipe::DEFAULT
                }))?;
        }
        // Five puffs per tick burst toward the target for five ticks.
        for (birth, puffs) in radial {
            for puff in puffs {
                effect
                    .birth(birth)
                    .start(EffectOperation::ParticleBurst(puff))?;
            }
        }
        // Five smoke puffs per tick stream in near the model's entry point.
        if let Some(birth) = age.checked_sub(20).filter(|birth| *birth < 80) {
            for puff in self.stream_smoke(context, birth) {
                context
                    .branch(None, birth)
                    .start(EffectOperation::ParticleBurst(puff))?;
            }
        }
        if age == 355 {
            // Native anchors and Q12 base scales of the four wind meshes.
            let winds = [
                (Vec3::new(-2.0, 0.0, -32.0), 0x300),
                (Vec3::new(2.0, 2.0, -34.0), 0x400),
                (Vec3::new(-2.5, 4.0, -35.0), 0x500),
                (Vec3::new(0.5, 6.0, -36.0), 0x400),
            ];
            for (index, (position, base)) in winds.into_iter().enumerate() {
                let yaw = context.random.random_range(0..4096) as f32;
                let samples = (0..10)
                    .map(|age| {
                        let age = age as f32;
                        // Fade `0x1000 - age * 0x1000 / 5`, then `(age - 5) * 0x1000 / 5`.
                        let opacity = if age < 5.0 {
                            age / 5.0
                        } else {
                            1.0 - (age - 5.0) / 5.0
                        };
                        // Yaw adds 0x80 and native Y drops by 50 per tick.
                        pose(
                            position + Vec3::new(0.0, 0.5 * age, 0.0),
                            Quat::from_rotation_y(-(yaw + 128.0 * age) * Angle::RADIANS_PER_UNIT),
                            Vec3::splat(Q12(base).to_f32() * (1.0 + age / 20.0)),
                            opacity,
                        )
                    })
                    .collect();
                context
                    .branch(None, index as u32)
                    .start(EffectOperation::Mesh(clip(WIND, FRAME, samples)))?;
            }
        }
        if age == 365 {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= 395))
    }
}

impl OdinLance {
    /// Builds the five stream smoke puffs born on emitter tick `birth`, in `0..80`.
    ///
    /// Birth tick `b` visits directions `5 * (b % 3)` through `5 * (b % 3) + 4`.
    /// A direction redraws when its visit count is zero: its yaw becomes the
    /// shared smoke angle after `+= 0x400 + (rand & 0x7ff)`, its roll
    /// `0x180 + (rand & 0x7f)`, its speed `100 + rand % 50` and its visit count
    /// `3 + (rand & 1)`. The native velocity turns `(0, speed, 0)` by
    /// `Ry(0x400) * Rx(angle) * Rz(roll)`, so every puff moves toward the target
    /// while the directions fan out around it; the angle then grows by `0x100`. Each
    /// puff starts at native `(-100..99, -2100..-1901, -3100..-2901)` in frame 0.
    fn stream_smoke(&mut self, context: &mut EffectContext, birth: u32) -> Vec<ParticleRecipe> {
        let first = (birth % 3 * 5) as usize;
        let mut puffs = Vec::new();
        for index in first..first + 5 {
            let random = &mut context.random;
            let start = IVec3::new(
                random.random_range(0..200) - 100,
                random.random_range(0..200) - 2100,
                random.random_range(0..200) - 3100,
            );
            let Some(direction) = self.smoke.get_mut(index) else {
                continue;
            };
            direction.visits -= 1;
            if direction.visits == -1 {
                self.smoke_yaw += 0x400 + random.random_range(0..0x800);
                direction.angle = self.smoke_yaw;
                direction.roll = 0x180 + random.random_range(0..0x80);
                direction.speed = 100 + random.random_range(0..50);
                direction.visits = 3 + random.random_range(0..2);
            }
            let turn = euler_yxz(IVec3::new(direction.angle, 0x400, direction.roll));
            // Native (0, speed, 0) per battle frame converts in frame 0, which turns it to the world.
            let local = turn * velocity(IVec3::new(0, direction.speed, 0));
            direction.angle += 0x100;
            puffs.push(stream_puff(world_float(start), local, birth));
        }
        puffs
    }

    /// Builds Odin's 239-tick ride from native (0, -1000, -3000) to (0, -10, 0).
    ///
    /// Each tick is a path phase whose velocity reaches the next position.
    /// Path velocities use world axes, so Z applies the frame heading.
    fn model(&self) -> ModelRecipe {
        let h = self.heading;
        let phases = (0..239)
            .map(|age| {
                let step = rider(age + 1) - rider(age);
                MotionPhase {
                    ticks: 1,
                    travel: 0.0,
                    // Per-tick displacements convert to per-second rates by 30.
                    velocity: Vec3::new(step.x * h, step.y, step.z * h) * BATTLE_RATE,
                    acceleration: Vec3::ZERO,
                }
            })
            .collect::<Vec<_>>();
        ModelRecipe {
            asset: ModelAssetId(0),
            slot: ModelSlot(0),
            ticks: 239,
            anchor: EffectAnchor::frame(0, rider(0)),
            transform: Transform::from_rotation(Quat::from_xyzw(0.0, 1.0, 0.0, 0.0)),
            motion: Some(MotionPath {
                target: FRAME,
                offset: Vec3::ZERO,
                facing: MotionFacing::Fixed,
                phases: Cow::Owned(phases),
            }),
            // The tint bytes start black; the Q12 fade `0x1000 - (age + 1) * 0x1000 / 30`
            // brightens Odin over 30 ticks and ends at zero.
            shades: Cow::Owned(
                (0..30)
                    .map(|age| ModelShade {
                        tint: Vec4::new(
                            0.0,
                            0.0,
                            0.0,
                            Q12(0x1000 - Q12::ratio(age + 1, 30).0).to_f32(),
                        ),
                        additive: false,
                    })
                    .collect(),
            ),
            // The presentation flag freezes the stream from local age 180 until 215, so
            // Odin holds his pose.
            frozen: Cow::Borrowed(&[180..215]),
            ..ModelRecipe::DEFAULT
        }
    }
}

/// Lists the lance ends in the frame of model point 8.
///
/// Native point-local `(0, -2515, 0)` and `(0, 2681, 0)` convert to Bevy
/// `(x, -y, -z) * 0.01`.
const LANCE_ENDS: [Vec3; 2] = [Vec3::new(0.0, 25.15, 0.0), Vec3::new(0.0, -26.81, 0.0)];

/// Defines the lance streak lifetime: it samples ages 100..=261 and draws ages 101..=261.
const STREAK_FRAMES: u16 = 162;

/// Defines the lance streak's newer edge color: raw RGB `(128, 0, 64)`.
const STREAK_COLOR: [u8; 3] = [128, 0, 64];

/// Draws the quad from the lance's previous position, in black, to its current position.
#[derive(Debug)]
struct LanceStreak;

impl QuadTrailBuilder for LanceStreak {
    fn build(&self, frame: &QuadTrailFrame, quads: &mut Vec<TrailQuad>) -> Result<bool> {
        // The birth frame has no previous position.
        let [.., previous, current] = frame.samples else {
            return Ok(true);
        };
        let (Some(old_low), Some(old_high), Some(low), Some(high)) = (
            previous.first(),
            previous.get(1),
            current.first(),
            current.get(1),
        ) else {
            return Ok(false);
        };
        quads.push(TrailQuad([
            TrailVertex::raw(old_low.position, [0, 0, 0]),
            TrailVertex::raw(old_high.position, [0, 0, 0]),
            TrailVertex::raw(low.position, STREAK_COLOR),
            TrailVertex::raw(high.position, STREAK_COLOR),
        ]));
        Ok(true)
    }
}

/// Builds a lance mesh that follows the frame of Odin's model point 8 for 162 ticks.
fn held(mesh: usize) -> MeshRecipe {
    MeshRecipe {
        mesh: MeshAssetId(mesh),
        anchor: EffectAnchor::model(0, PointSelection::Index(8)),
        motion: Some(MeshMotion::Point(PointTracking::Live)),
        animation: MeshAnimation::hold(162),
        ..MeshRecipe::DEFAULT
    }
}
