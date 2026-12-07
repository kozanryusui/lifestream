//! Defines SYAKU and RE_DO, an energy shot from the acting enemy toward the recipients' center that tears up the ground.
//!
//! Wave Artillery and Golem Laser play [`SYAKU`](crate::enemy::re_do::SYAKU) (enemy effect `0x6d`);
//! Big Breath plays [`RE_DO`](crate::enemy::re_do::RE_DO) (enemy effect `0x6e`). [`ReDo`] is a
//! mask-wide owner of 70 ticks; its children run on their own ages and the cast shares their state.
//! A [`Variant`] holds the values in which the two effects differ:
//!
//! | Value | SYAKU | RE_DO |
//! | --- | --- | --- |
//! | Source age `s` | 0 | 4 |
//! | Age-20 sound | `0x176` | `0x164` |
//! | Age-40 sound | `0xfa`, unpanned | none |
//! | Source `KOU` camera offset `v` | 0 | 500 |
//! | Overlay channel | red | blue |
//! | `MOTO` multiplier | 50 | 25 |
//! | `ISI1..4` blending | additive | unblended |
//! | Textures | `shaku00`, `syaku/baku1` | `energy00`, `energy02` |
//!
//! # Timeline
//!
//! Ages are owner ages.
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Saves the center of the recipients' attachment selector 0 points. Darkens the arena toward black: stage fade `0x100` per tick to `0x1000`. |
//! | `s` | Saves the acting enemy's attachment selector 8 point as the source, the source-to-center rotation and a 600-unit native step toward the center. Starts the `SENKOU1` flash and the source `KOU` glow; plays sound `0x174`. |
//! | 20 | Starts the `HADO/HADO1` expansion, the moving assembly and the overlay; plays the age-20 sound. |
//! | 21..=69 | Moves the camera focus by native Y `+0x10` on even ages and `-0x10` on odd ages; the change reaches the view on the next tick. |
//! | 37..=43 | Starts a `BAKU1` burst at each recipient's attachment selector 0 point. |
//! | 40 | Reveals every result; plays the age-40 sound. |
//! | 54 | Brings the arena back: stage fade `-0x100` per tick to zero. |
//! | 70 | Returns; children in flight finish their own lifetimes. |
//!
//! # Children
//!
//! The rotation `R` is the source-to-center direction basis (see
//! [`direction_basis`]) after native Euler X `-0x400`. Children draw first
//! and then move. A fade control `f` keeps `(255 - (f >> 4)) & 255` of 255
//! when `f >> 4 < 256` and none otherwise; a plain control `k` below 128
//! keeps `2 * k`; a sprite gray `g` below 128 draws at `2 * g` of 255.
//!
//! | Child | Ages | Drawing |
//! | --- | --- | --- |
//! | `SENKOU1` | 0..=19 | At the source, rotation `R`, Q12 scale `1500 * a`, fade control `0x100 * a`. |
//! | Source `KOU` | 0..=39 | At the source, `v` native units toward the camera, group `a & 1`, Q12 scale `0x1000 + 128 * ((sin(51 * a) * 128) >> 12)`. |
//! | `HADO/HADO1` | 0..=19 | At the source, rotation `R`, Q12 axes `(0x4000 - 300 * a, 900 * a, 0x4000 - 300 * a)`, fade control `0x1000 - 0x100 * e`. |
//! | Assembly | 0..=19 | `TAMA1`, `TAMA2` and `MOTO` at the assembly point, rotation `R`, Q12 scale `0x3000`, control `16 * p`; `KOU` group `a & 1` at Q12 scale `0x4000`, gray `20 * p`. Then moves by the step. |
//! | `SOTO` | 3..=19 | At its birth point, rotation `R`, Q12 scale `0x4000 - 400 * a`, fade control `200 * a`. |
//! | `HAHEN1` | 0..=19 | Additive group `random % 7`, Q12 scale `0x2000`, rolled by its roll word, gray 128 on ages 0..=11 and `16 * (20 - a)` after. |
//! | `ISI1..4` | 0..=19 | Mesh `random % 4` at Q12 scale `0x3000`, rolled about native Z by its roll word, control `128 - 6 * a`. Then rises by native Y 200 and rolls by `0x100`. |
//! | `BAKU1` | 0..=15 | Group `a` at Q12 scale `0x4000`, gray 128. Then moves by its velocity. |
//! | Overlay | 0..=49 | Additive screen channel `c` (red or blue); after the draw `c` rises by 15 on ages 0..=15 and falls by 15 on ages 35..=49. |
//!
//! The expansion control `e` and the assembly control `p` start at 8. The
//! expansion lowers `e` by 1 after its draws of ages 13..=19, and the
//! assembly lowers `p` by 1 after its draws of ages 13..=19.
//!
//! After each move the assembly starts a `SOTO` on even ages. When its native
//! Y is negative (above the floor) it also starts a `HAHEN1` at its X/Z on the
//! floor, with native velocity `(cos(t) * 120 >> 12, -(random % 300) - 50,
//! sin(t) * 120 >> 12)` for a random angle `t`; on ages divisible by 3 it
//! also starts an `ISI` at its X/Z plus independent offsets in
//! `[-2000, 1999]` on the floor. A `HAHEN1` adds its velocity; a positive
//! native Y (below the floor) clamps to zero and reverses the Y velocity; then
//! the Y velocity gains 20 and the roll gains `0x200`.
//!
//! A `BAKU1` velocity is native `(0, 80, 0)` turned about Z, then X, by
//! random angles. Bursts belong to the actor pool and draw from the tick after
//! their birth.
//!
//! # Differences
//!
//! - SYAKU's `BAKU1` table selects palette row 6, which the PC texture
//!   `syaku/baku1` lacks; its single palette is the one the original loads
//!   there.
//! - The `HAHEN1` and `ISI` roll words start from values that the original
//!   never writes; Lifestream starts them at zero (uninitialized values).
//! - The children of the cast update in creation order. The original updates
//!   them in callback slot order, which can differ when a slot is reused
//!   (slot order).

use super::frames::continued;
use crate::direction_basis;
use crate::native::{native, world_float};
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::recipe::{RampTop, StageRamp};
use lifestream_fixed::{Angle, Q12Vec3, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{euler_xyz, euler_yxz, from_native_matrix};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, QuadSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorRadial, ArenaFadeRecipe, ArenaTarget, CameraRecipe, EffectAnchor, EffectOperation,
        FrameHeading, FrameRecipe, FrameSlot, MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe,
        MeshSample, ParticleDistribution, ParticleRecipe, PointSelection, ScreenOrigin,
        SoundRecipe, SpriteAngle, SpriteAssetId, SpriteChoice, SpriteColor, SpritePlayback,
        SpriteRecipe, SpriteRotation, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, sync::Arc};

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F32Trunc;

/// Declares the meshes, the sprite banks, the overlay quad and the dispatch entry of Big Breath.
///
/// Mesh descriptors have multiplier 25; `ISI1..4` use flags `0x00b4`
/// (unblended) and the others `0x00b1` (additive). Sprite descriptors have
/// flags `0x2a39` (additive); palette rows are the packed palette `>> 6`
/// minus 480.
pub(crate) static RE_DO: EffectScript = EffectScript {
    name: "re_do",
    assets: &[
        mesh(BEAM.0, "ff7/data/battle/special/re_do/hado.rsd"),
        mesh(BEAM_INNER.0, "ff7/data/battle/special/re_do/hado1.rsd"),
        mesh(HEAD.0, "ff7/data/battle/special/re_do/tama1.rsd"),
        mesh(HEAD_INNER.0, "ff7/data/battle/special/re_do/tama2.rsd"),
        mesh(HEAD_CORE.0, "ff7/data/battle/special/re_do/moto.rsd"),
        mesh(SHELL.0, "ff7/data/battle/special/re_do/soto.rsd"),
        mesh(FLASH.0, "ff7/data/battle/special/re_do/senkou1.rsd"),
        rock(ROCKS[0].0, "ff7/data/battle/special/re_do/isi1.rsd"),
        rock(ROCKS[1].0, "ff7/data/battle/special/re_do/isi2.rsd"),
        rock(ROCKS[2].0, "ff7/data/battle/special/re_do/isi3.rsd"),
        rock(ROCKS[3].0, "ff7/data/battle/special/re_do/isi4.rsd"),
        // Packed palette 0x7808 selects row 0.
        EffectAsset::Sprite(SpriteSource::new(
            GLOW.0,
            "ff7/data/battle/special/re_do/kou.s",
            SpriteTextures::Single("ff7/data/battle/special/re_do/energy00.tex"),
            SpriteFrames::Range { start: 0, end: 2 },
            EffectBlend::Additive,
        )),
        // Packed palette 0x78c8 selects row 3.
        EffectAsset::Sprite(SpriteSource {
            palette: 3,
            ..SpriteSource::new(
                FRAGMENT.0,
                "ff7/data/battle/special/re_do/hahen1.s",
                SpriteTextures::Single("ff7/data/battle/special/re_do/energy00.tex"),
                SpriteFrames::Range { start: 0, end: 7 },
                EffectBlend::Additive,
            )
        }),
        // Packed palette 0x7988 selects row 6.
        EffectAsset::Sprite(SpriteSource {
            palette: 6,
            ..SpriteSource::new(
                BURST.0,
                "ff7/data/battle/special/re_do/baku1.s",
                SpriteTextures::Single("ff7/data/battle/special/re_do/energy02.tex"),
                SpriteFrames::Range { start: 0, end: 16 },
                EffectBlend::Additive,
            )
        }),
        overlay_quad(OVERLAY),
    ],
    entries: &EffectScriptEntry::start(&RE_DO_TEMPLATE),
};

/// Declares the meshes, the sprite banks, the overlay quad and the dispatch entry of Wave Artillery and Golem Laser.
///
/// Mesh descriptors have multiplier 25, except `MOTO` with 50, and flags
/// `0x00b1` (additive). Sprite descriptors have flags `0x2a39` (additive);
/// palette rows are the packed palette `>> 6` minus 480, except `BAKU1`,
/// whose texture holds only the row that packed palette `0x7988` selects.
pub(crate) static SYAKU: EffectScript = EffectScript {
    name: "syaku",
    assets: &[
        mesh(BEAM.0, "ff7/data/battle/special/syaku/hado.rsd"),
        mesh(BEAM_INNER.0, "ff7/data/battle/special/syaku/hado1.rsd"),
        mesh(HEAD.0, "ff7/data/battle/special/syaku/tama1.rsd"),
        mesh(HEAD_INNER.0, "ff7/data/battle/special/syaku/tama2.rsd"),
        EffectAsset::Mesh(MeshSource {
            scale: 50.0,
            ..MeshSource::new(
                HEAD_CORE.0,
                "ff7/data/battle/special/syaku/moto.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        mesh(SHELL.0, "ff7/data/battle/special/syaku/soto.rsd"),
        mesh(FLASH.0, "ff7/data/battle/special/syaku/senkou1.rsd"),
        mesh(ROCKS[0].0, "ff7/data/battle/special/syaku/isi1.rsd"),
        mesh(ROCKS[1].0, "ff7/data/battle/special/syaku/isi2.rsd"),
        mesh(ROCKS[2].0, "ff7/data/battle/special/syaku/isi3.rsd"),
        mesh(ROCKS[3].0, "ff7/data/battle/special/syaku/isi4.rsd"),
        // Packed palette 0x7808 selects row 0.
        EffectAsset::Sprite(SpriteSource::new(
            GLOW.0,
            "ff7/data/battle/special/syaku/kou.s",
            SpriteTextures::Single("ff7/data/battle/shaku00.tex"),
            SpriteFrames::Range { start: 0, end: 2 },
            EffectBlend::Additive,
        )),
        // Packed palette 0x78c8 selects row 3.
        EffectAsset::Sprite(SpriteSource {
            palette: 3,
            ..SpriteSource::new(
                FRAGMENT.0,
                "ff7/data/battle/special/syaku/hahen1.s",
                SpriteTextures::Single("ff7/data/battle/shaku00.tex"),
                SpriteFrames::Range { start: 0, end: 7 },
                EffectBlend::Additive,
            )
        }),
        EffectAsset::Sprite(SpriteSource::new(
            BURST.0,
            "ff7/data/battle/special/syaku/baku1.s",
            SpriteTextures::Single("ff7/data/battle/special/syaku/baku1.tex"),
            SpriteFrames::Range { start: 0, end: 16 },
            EffectBlend::Additive,
        )),
        overlay_quad(OVERLAY),
    ],
    entries: &EffectScriptEntry::start(&SYAKU_TEMPLATE),
};

/// Declares an additive mesh with the descriptor multiplier 25.
const fn mesh(asset: usize, descriptor: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        ..MeshSource::new(asset, descriptor, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Declares an unblended rock mesh with the descriptor multiplier 25.
const fn rock(asset: usize, descriptor: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        // The descriptor draws the mesh opaque.
        ..MeshSource::new(asset, descriptor, MeshBlend::Fixed(EffectBlend::Opaque))
    })
}

/// Identifies the `HADO` expansion mesh.
const BEAM: MeshAssetId = MeshAssetId(0);
/// Identifies the `HADO1` expansion mesh.
const BEAM_INNER: MeshAssetId = MeshAssetId(1);
/// Identifies the `TAMA1` assembly mesh.
const HEAD: MeshAssetId = MeshAssetId(2);
/// Identifies the `TAMA2` assembly mesh.
const HEAD_INNER: MeshAssetId = MeshAssetId(3);
/// Identifies the `MOTO` assembly mesh.
const HEAD_CORE: MeshAssetId = MeshAssetId(4);
/// Identifies the `SOTO` shell mesh.
const SHELL: MeshAssetId = MeshAssetId(5);
/// Identifies the `SENKOU1` flash mesh.
const FLASH: MeshAssetId = MeshAssetId(6);
/// Identifies the `ISI1..4` rock meshes.
const ROCKS: [MeshAssetId; 4] = [
    MeshAssetId(7),
    MeshAssetId(8),
    MeshAssetId(9),
    MeshAssetId(10),
];
/// Identifies the overlay quad.
const OVERLAY: MeshAssetId = MeshAssetId(11);
/// Identifies the `KOU` glow bank.
const GLOW: SpriteAssetId = SpriteAssetId(0);
/// Identifies the `HAHEN1` fragment bank.
const FRAGMENT: SpriteAssetId = SpriteAssetId(1);
/// Identifies the `BAKU1` burst bank.
const BURST: SpriteAssetId = SpriteAssetId(2);

/// Identifies the world-axis frame that [`clip`] and [`sprite`] place native points in; [`capture_world`] captures it.
pub(super) const WORLD: usize = 0;
/// Defines the owner age at which the root returns.
const OWNER_TICKS: u32 = 70;
/// Defines the owner age that starts the expansion, the assembly and the overlay.
const SHOT_AGE: u32 = 20;
/// Defines the owner age that reveals every result.
const REVEAL_AGE: u32 = 40;
/// Defines the owner age that starts the arena fade back.
const FADE_BACK_AGE: u32 = 54;
/// Defines the stage fade ramp duration in battle frames.
const FADE_TICKS: u32 = 16;
/// Defines the lifetime of the flash, the expansion, the assembly and its descendants.
const CHILD_TICKS: i32 = 20;
/// Defines the lifetime of the source glow.
const GLOW_TICKS: i32 = 40;
/// Defines the lifetime of a burst, one tick per `BAKU1` group.
const BURST_TICKS: i32 = 16;
/// Defines the lifetime of the overlay.
const OVERLAY_TICKS: i32 = 50;

/// Continuity keys of the `BEAM` and `BEAM_INNER` expansion meshes.
const BEAM_KEY: u16 = 0;
/// Continuity keys of the assembly `HEAD` meshes and the assembly glow after them.
const ASSEMBLY_KEY: u16 = 2;
/// Continuity keys of the shells, plus the assembly age at their start.
const SHELL_KEY: u16 = 0x100;
/// Continuity keys of the fragments, plus the assembly age at their start.
const FRAGMENT_KEY: u16 = 0x200;
/// Continuity keys of the rocks, plus the assembly age at their start.
const ROCK_KEY: u16 = 0x300;
/// Continuity keys of the bursts, plus eight per birth age and the recipient's birth order.
const BURST_KEY: u16 = 0x400;

/// Holds the values in which SYAKU and RE_DO differ.
struct Variant {
    /// Effect name for error messages.
    name: &'static str,
    /// Owner age that samples the source and starts the source children.
    source_age: u32,
    /// Sound played at the shot age.
    shot_sound: u16,
    /// Unpanned sound played at the reveal age, if any.
    reveal_sound: Option<u16>,
    /// Native units that move the source `KOU` toward the camera.
    glow_offset: f32,
    /// Overlay RGB per channel unit: the overlay draws `channel * tint / 255`.
    tint: Vec3,
    /// Palette rows of the glow, fragment and burst banks.
    palettes: [u8; 3],
}

/// Supplies the SYAKU values.
static SYAKU_VARIANT: Variant = Variant {
    name: "syaku",
    source_age: 0,
    shot_sound: 0x176,
    reveal_sound: Some(0xfa),
    glow_offset: 0.0,
    tint: Vec3::X,
    palettes: [0, 3, 0],
};

/// Supplies the RE_DO values.
static RE_DO_VARIANT: Variant = Variant {
    name: "re_do",
    source_age: 4,
    shot_sound: 0x164,
    reveal_sound: None,
    glow_offset: 500.0,
    tint: Vec3::Z,
    palettes: [0, 3, 6],
};

/// Plays the owner timeline and every child of the cast.
///
/// Action bindings must supply the acting actor's attachment selector 8 and
/// each recipient's attachment selector 0.
#[derive(Clone)]
struct ReDo {
    /// Values of the played effect.
    variant: &'static Variant,
    /// Native center of the recipients' points, saved on age 0.
    center: IVec3,
    /// Source geometry, saved on the source age.
    shot: Option<Shot>,
    /// Flash age, or `None` before the source age.
    flash: Option<i32>,
    /// Source glow age, or `None` before the source age.
    glow: Option<i32>,
    /// Expansion age, or `None` before age 20.
    expansion: Option<i32>,
    /// Expansion control `e`.
    expansion_control: i32,
    /// Assembly native point and age, or `None` before age 20.
    assembly: Option<(IVec3, i32)>,
    /// Assembly control `p`.
    assembly_control: i32,
    /// Overlay age, or `None` before age 20.
    overlay: Option<i32>,
    /// Overlay channel `c`.
    channel: i32,
    /// Live `SOTO` shells: native point, age and continuity key.
    shells: Vec<(IVec3, i32, u16)>,
    /// Live `HAHEN1` fragments.
    fragments: Vec<Fragment>,
    /// Live `ISI` rocks.
    rocks: Vec<Rock>,
    /// Live `BAKU1` bursts.
    bursts: Vec<Burst>,
}

/// Supplies the empty SYAKU invocation state cloned at each start.
static SYAKU_TEMPLATE: ReDo = ReDo::new(&SYAKU_VARIANT);

/// Supplies the empty RE_DO invocation state cloned at each start.
static RE_DO_TEMPLATE: ReDo = ReDo::new(&RE_DO_VARIANT);

/// Stores the source point, the step and the rotation saved on the source age.
#[derive(Clone)]
struct Shot {
    /// Native source point.
    source: IVec3,
    /// Native assembly step per tick: 600 units toward the center.
    step: IVec3,
    /// Bevy rotation `R`; `None` collapses the meshes for a vertical or zero direction.
    rotation: Option<Quat>,
}

/// Stores a `HAHEN1` fragment.
#[derive(Clone)]
struct Fragment {
    /// Native position.
    position: IVec3,
    /// Native velocity per tick.
    velocity: IVec3,
    /// `HAHEN1` group `0..=6`.
    group: usize,
    /// Native roll word, `0x1000` per turn.
    roll: i32,
    /// Fragment age.
    age: i32,
    /// Continuity key of the fragment sprite.
    key: u16,
}

/// Stores an `ISI` rock.
#[derive(Clone)]
struct Rock {
    /// Native position.
    position: IVec3,
    /// Rock mesh index `0..=3`.
    variant: usize,
    /// Native Z roll word, `0x1000` per turn.
    roll: i32,
    /// Rock age.
    age: i32,
    /// Continuity key of the rock mesh.
    key: u16,
}

/// Stores a `BAKU1` burst.
#[derive(Clone)]
struct Burst {
    /// Native position.
    position: IVec3,
    /// Native velocity per tick.
    velocity: IVec3,
    /// Burst age; negative on the birth tick, which does not draw.
    age: i32,
    /// Continuity key of the burst sprite.
    key: u16,
}

/// Declares an untextured additive quad `asset` that covers the 320x240 logical viewport, for [`overlay`].
pub(super) const fn overlay_quad(asset: MeshAssetId) -> EffectAsset {
    EffectAsset::Quad(QuadSource::viewport(asset, EffectBlend::Additive))
}

/// Builds a one-tick additive screen overlay of the [`overlay_quad`] `mesh` in normalized RGB `color`.
pub(super) fn overlay(mesh: MeshAssetId, color: Vec3) -> EffectOperation {
    EffectOperation::Mesh(MeshRecipe {
        mesh,
        motion: Some(MeshMotion::Screen(ScreenOrigin::CENTER)),
        animation: MeshAnimation::Samples(Arc::new([MeshSample {
            display_mix: color.extend(1.0),
            ..MeshSample::IDENTITY
        }])),
        ..MeshRecipe::DEFAULT
    })
}

/// Captures the [`WORLD`] frame at the world origin with world axes; start it on age 0 before the first [`clip`] or [`sprite`].
pub(super) fn capture_world() -> EffectOperation {
    EffectOperation::CaptureFrame(FrameRecipe {
        slot: FrameSlot(WORLD),
        origin: EffectAnchor::INVOCATION,
        // A zero axis mask places the frame at the world origin; heading +Z keeps world axes.
        axes: Vec3::ZERO,
        heading: FrameHeading::Direction(Vec3::Z),
        offset: Vec3::ZERO,
        reach: None,
        floor: false,
    })
}

/// Returns the sprite color of request gray `gray`: below 128 it draws at `2 * gray` of 255, otherwise white.
pub(super) fn gray(gray: i32) -> Vec4 {
    let value = color::modulation(gray);
    Vec4::new(value, value, value, 1.0)
}

/// Builds a one-tick mesh clip at native `point` with rotation, Q12 axes and display mix.
pub(super) fn clip(
    mesh: MeshAssetId,
    point: IVec3,
    rotation: Option<Quat>,
    axes: Vec3,
    mix: Vec4,
) -> EffectOperation {
    // A collapsed basis draws nothing, as the original's zero columns do.
    let linear = if rotation.is_some() {
        Mat3::IDENTITY
    } else {
        Mat3::ZERO
    };
    EffectOperation::Mesh(MeshRecipe {
        anchor: EffectAnchor::frame(WORLD, world_float(point)).unshifted(),
        mesh,
        animation: MeshAnimation::Samples(Arc::new([MeshSample {
            transform: Transform {
                rotation: rotation.unwrap_or(Quat::IDENTITY),
                scale: axes / 4096.0,
                ..Transform::IDENTITY
            },
            display_mix: mix,
            linear,
            ..MeshSample::IDENTITY
        }])),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds a one-tick camera-facing sprite of `bank` group `group` with palette row `palette` at native `point`.
#[allow(clippy::too_many_arguments)]
pub(super) fn sprite(
    bank: SpriteAssetId,
    palette: u8,
    group: usize,
    point: IVec3,
    toward_camera: f32,
    scale: i32,
    roll: i32,
    color: Vec4,
) -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor {
                // Native camera-ray offsets convert at 0.01; negative moves toward the camera.
                radial: AnchorRadial::Fixed {
                    distance: -toward_camera * BATTLE_SCALE,
                },
                ..EffectAnchor::frame(WORLD, world_float(point))
            },
            assets: SpriteChoice::Fixed(bank),
            palettes: SpriteChoice::Fixed(palette),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(group),
                ticks: 1,
            },
            scale: SpriteScale::uniform(Q12(scale).to_f32()),
            // Native view roll turns the other way in Bevy view axes, where Y points up.
            rotation: SpriteRotation {
                phase: SpriteAngle::Fixed {
                    angle: -Angle(roll).radians(),
                },
                speed: 0.0,
            },
            color: SpriteColor::Fixed { color },
            ..SpriteRecipe::DEFAULT
        },
        count: 1,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: Vec3::ZERO },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    })
}

/// Samples a burst's native velocity: `(0, 80, 0)` turned about native Z, then X.
fn burst_velocity(context: &mut EffectContext) -> IVec3 {
    let (sin_x, cos_x) = TRIG.sin_cos(Angle(context.random.random_range(0..0x1000)));
    let (sin_z, cos_z) = TRIG.sin_cos(Angle(context.random.random_range(0..0x1000)));
    // Rz maps (0, 80, 0) to (-sin_z * 80, cos_z * 80, 0); Rx then turns Y into Z.
    let y = cos_z.mul(80);
    IVec3::new((-sin_z).mul(80), cos_x.mul(y), sin_x.mul(y))
}

impl ReDo {
    /// Returns the empty invocation state of `variant`.
    const fn new(variant: &'static Variant) -> Self {
        Self {
            variant,
            center: IVec3::ZERO,
            shot: None,
            flash: None,
            glow: None,
            expansion: None,
            expansion_control: 8,
            assembly: None,
            assembly_control: 8,
            overlay: None,
            channel: 0,
            shells: Vec::new(),
            fragments: Vec::new(),
            rocks: Vec::new(),
            bursts: Vec::new(),
        }
    }

    /// Draws the flash, the glow, the expansion and the assembly, moves the assembly and starts its descendants.
    fn shot(&mut self, context: &mut EffectContext, operations: &mut Vec<EffectOperation>) {
        let Some(shot) = self.shot.clone() else {
            return;
        };
        let rotation = shot.rotation;
        if let Some(age) = self.flash.filter(|age| *age < CHILD_TICKS) {
            operations.push(clip(
                FLASH,
                shot.source,
                rotation,
                Vec3::splat((1500 * age) as f32),
                color::control_mix(0x100 * age),
            ));
            self.flash = Some(age + 1);
        }
        if let Some(age) = self.glow.filter(|age| *age < GLOW_TICKS) {
            let (sin, _) = TRIG.sin_cos(Angle(51 * age));
            let scale = 0x1000 + 128 * (sin.mul(128));
            operations.push(sprite(
                GLOW,
                self.variant.palettes[0],
                (age & 1) as usize,
                shot.source,
                self.variant.glow_offset,
                scale,
                0,
                gray(128),
            ));
            self.glow = Some(age + 1);
        }
        if let Some(age) = self.expansion.filter(|age| *age < CHILD_TICKS) {
            let width = (0x4000 - 300 * age) as f32;
            let axes = Vec3::new(width, (900 * age) as f32, width);
            let mix = color::control_mix(0x1000 - 0x100 * self.expansion_control);
            for (key, mesh) in [(BEAM_KEY, BEAM), (BEAM_KEY + 1, BEAM_INNER)] {
                operations.push(continued(clip(mesh, shot.source, rotation, axes, mix), key));
            }
            if age > 12 {
                self.expansion_control -= 1;
            }
            self.expansion = Some(age + 1);
        }
        if let Some((point, age)) = self.assembly.filter(|(_, age)| *age < CHILD_TICKS) {
            let mix = color::keep(color::modulation(16 * self.assembly_control));
            for (key, mesh) in (ASSEMBLY_KEY..).zip([HEAD, HEAD_INNER, HEAD_CORE]) {
                operations.push(continued(
                    clip(mesh, point, rotation, Vec3::splat(0x3000 as f32), mix),
                    key,
                ));
            }
            operations.push(continued(
                sprite(
                    GLOW,
                    self.variant.palettes[0],
                    (age & 1) as usize,
                    point,
                    0.0,
                    0x4000,
                    0,
                    gray(20 * self.assembly_control),
                ),
                ASSEMBLY_KEY + 3,
            ));
            // The assembly starts at most one shell, fragment and rock per age.
            let birth = age as u16;
            let point = point + shot.step;
            if age % 2 == 0 {
                self.shells.push((point, 0, SHELL_KEY + birth));
            }
            // Native Y points down: the descendants start while the assembly is above the floor.
            if point.y < 0 {
                let (sin, cos) = TRIG.sin_cos(Angle(context.random.random_range(0..0x1000)));
                let rise = context.random.random_range(0..300);
                let group = context.random.random_range(0..7);
                self.fragments.push(Fragment {
                    position: IVec3::new(point.x, 0, point.z),
                    velocity: IVec3::new(cos.mul(120), -rise - 50, sin.mul(120)),
                    group,
                    roll: 0,
                    age: 0,
                    key: FRAGMENT_KEY + birth,
                });
                if age % 3 == 0 {
                    let x = point.x - 2000 + context.random.random_range(0..4000);
                    let z = point.z - 2000 + context.random.random_range(0..4000);
                    let variant = context.random.random_range(0..4);
                    self.rocks.push(Rock {
                        position: IVec3::new(x, 0, z),
                        variant,
                        roll: 0,
                        age: 0,
                        key: ROCK_KEY + birth,
                    });
                }
            }
            if age > 12 {
                self.assembly_control -= 1;
            }
            self.assembly = Some((point, age + 1));
        }
        for (point, age, key) in &mut self.shells {
            if *age >= 3 {
                operations.push(continued(
                    clip(
                        SHELL,
                        *point,
                        rotation,
                        Vec3::splat((0x4000 - 400 * *age) as f32),
                        color::control_mix(200 * *age),
                    ),
                    *key,
                ));
            }
            *age += 1;
        }
        self.shells.retain(|(_, age, _)| *age < CHILD_TICKS);
    }

    /// Draws and moves the fragments, the rocks, the bursts and the overlay.
    fn debris(&mut self, operations: &mut Vec<EffectOperation>) {
        for fragment in &mut self.fragments {
            let color = if fragment.age < 12 {
                gray(128)
            } else {
                gray(16 * (20 - fragment.age))
            };
            operations.push(continued(
                sprite(
                    FRAGMENT,
                    self.variant.palettes[1],
                    fragment.group,
                    fragment.position,
                    0.0,
                    0x2000,
                    fragment.roll,
                    color,
                ),
                fragment.key,
            ));
            fragment.position += fragment.velocity;
            // Native Y points down: a fragment below the floor returns to it and reverses.
            if fragment.position.y > 0 {
                fragment.position.y = 0;
                fragment.velocity.y = -fragment.velocity.y;
            }
            fragment.velocity.y += 20;
            fragment.roll += 0x200;
            fragment.age += 1;
        }
        self.fragments.retain(|fragment| fragment.age < CHILD_TICKS);
        for rock in &mut self.rocks {
            let Some(mesh) = ROCKS.get(rock.variant).cloned() else {
                continue;
            };
            operations.push(continued(
                clip(
                    mesh,
                    rock.position,
                    Some(euler_xyz(IVec3::new(0, 0, rock.roll))),
                    Vec3::splat(0x3000 as f32),
                    color::keep(color::modulation(128 - 6 * rock.age)),
                ),
                rock.key,
            ));
            rock.position.y -= 200;
            rock.roll += 0x100;
            rock.age += 1;
        }
        self.rocks.retain(|rock| rock.age < CHILD_TICKS);
        for burst in &mut self.bursts {
            if burst.age >= 0 {
                operations.push(continued(
                    sprite(
                        BURST,
                        self.variant.palettes[2],
                        burst.age as usize,
                        burst.position,
                        0.0,
                        0x4000,
                        0,
                        gray(128),
                    ),
                    burst.key,
                ));
                burst.position += burst.velocity;
            }
            burst.age += 1;
        }
        self.bursts.retain(|burst| burst.age < BURST_TICKS);
        if let Some(age) = self.overlay.filter(|age| *age < OVERLAY_TICKS) {
            let color = self.variant.tint * color::flat(self.channel);
            operations.push(overlay(OVERLAY, color));
            if age < 16 {
                self.channel += 15;
            }
            if age >= 35 {
                self.channel -= 15;
            }
            self.overlay = Some(age + 1);
        }
    }
}

impl EffectBehavior for ReDo {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut operations = Vec::new();
        if age == 0 {
            let points: Vec<IVec3> = context
                .recipient_points
                .iter()
                .flatten()
                .filter_map(|point| point.attachments.first().cloned().flatten())
                .map(native)
                .collect();
            let count = i32::try_from(points.len()).unwrap_or(i32::MAX).max(1);
            // The original sums the points and divides each axis with truncation.
            self.center = points.iter().fold(IVec3::ZERO, |sum, point| sum + *point) / count;
            operations.push(capture_world());
            operations.push(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(
                        StageRamp::q16(
                            0x1000,
                            FADE_TICKS,
                            FADE_BACK_AGE,
                            FADE_TICKS,
                            RampTop::Peak,
                        )
                        .weights(FADE_BACK_AGE + FADE_TICKS + 1),
                    ),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Mix,
            });
        }
        if age == self.variant.source_age {
            let source = context
                .source
                .as_ref()
                .and_then(|source| source.attachments.get(8).cloned().flatten())
                .map(native)
                .with_context(|| {
                    format!(
                        "{} requires the acting actor's attachment selector 8",
                        self.variant.name
                    )
                })?;
            let direction = self.center - source;
            // The original normalizes to Q12 and keeps 600 / 0x1000 of each axis.
            let unit = direction.as_vec3().normalize_or_zero();
            let step = Q12Vec3::from_vec3_trunc(unit).0 * 600 / 4096;
            self.shot = Some(Shot {
                source,
                step,
                rotation: direction_basis(direction.as_vec3())
                    .map(|basis| from_native_matrix(&basis) * euler_yxz(IVec3::new(-0x400, 0, 0))),
            });
            self.flash = Some(0);
            self.glow = Some(0);
            operations.push(EffectOperation::sound(SoundRecipe::at(
                0x174,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )));
        }
        if age == SHOT_AGE {
            if let Some(shot) = &self.shot {
                self.assembly = Some((shot.source, 0));
            }
            self.expansion = Some(0);
            self.overlay = Some(0);
            operations.push(EffectOperation::sound(SoundRecipe::at(
                self.variant.shot_sound,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )));
        }
        // The focus offset of age a reaches the view on tick a + 1.
        if age == SHOT_AGE + 2 {
            // The shake samples owner ages from `SHOT_AGE + 1`, which is odd, so the
            // focus moves up first.
            operations.push(EffectOperation::Camera(CameraRecipe::focus_alternating(
                (OWNER_TICKS - SHOT_AGE - 1) as u16,
                0.16,
            )));
        }
        let mut births = Vec::new();
        if (37..44).contains(&age) {
            for recipient in context.recipient_points.iter().flatten() {
                if let Some(point) = recipient.attachments.first().cloned().flatten() {
                    births.push(native(point));
                }
            }
        }
        for (order, point) in (0_u16..).zip(births) {
            let velocity = burst_velocity(context);
            let key = BURST_KEY + 8 * (age as u16).saturating_sub(37) + order;
            // Actor-pool children draw from the tick after their birth.
            self.bursts.push(Burst {
                position: point,
                velocity,
                age: -1,
                key,
            });
        }
        self.shot(context, &mut operations);
        self.debris(&mut operations);
        let mut root = context.branch(None, 0);
        root.start_all(operations)?;
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
            if let Some(sound) = self.variant.reveal_sound {
                context
                    .branch(None, 0)
                    .start(EffectOperation::sound(SoundRecipe::center(sound)))?;
            }
        }
        let done = age + 1 >= OWNER_TICKS
            && self.shells.is_empty()
            && self.fragments.is_empty()
            && self.rocks.is_empty()
            && self.bursts.is_empty();
        Ok(Flow::until(done))
    }
}
