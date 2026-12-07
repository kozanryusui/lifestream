//! Defines TYOKYU, a charged energy ball that the acting enemy fires at the recipients.
//!
//! Beam Cannon, Ultima Beam and Pale Horse play [`TYOKYU`](crate::enemy::tyokyu::TYOKYU).
//! [`Tyokyu`] is a mask-wide owner. At age 0 it saves the acting enemy's attachment selector 15 as
//! the source point and builds the native direction basis `D` from the source toward the mean of
//! the recipients' first attachments (columns: the horizontal X `(d.z, 0, -d.x)`, `Z x X` and the
//! direction Z). Every part stands at a native point that the owner computes from the source point;
//! no part follows a moving actor after its birth.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x18b` at the acting enemy, darkens the arena to black over 16 ticks, starts the `SENKOU1` and `HIKARI` flashes (20 ticks) and the source `KOU` sprite with the `UCHI1/2` shells (40 ticks). |
//! | 0..=15 | Starts four `KYU` sprites at the source. |
//! | 20 | Plays sound `0x176` at the acting enemy, starts the `HADO` pair (20 ticks), the moving core (20 ticks) and the blue screen overlay (50 ticks). |
//! | 22..=70 | Moves the camera focus by native Y `+0x10` and `-0x10` on alternate ticks. |
//! | 37..=43 | Starts a `BAKU1` sprite at each recipient. |
//! | 40 | Reveals every result and plays sound `0xfa` at the screen center. |
//! | 54 | Lightens the arena over 16 ticks. |
//! | 69 | Returns; the sprites, rocks and the overlay continue. |
//!
//! # Source parts
//!
//! The meshes that turn with `D` first turn by native Euler X `-0x400`.
//! Mesh color controls convert as follows: a Q12 fade control `f` keeps
//! `255 - (f >> 4)` of 255 of the colors and none from `f = 0x1000`; a plain
//! control `c` keeps `2c` of 255 below 128 and all from 128.
//!
//! | Part | Placement | Q12 scale at age `a` | Color |
//! | --- | --- | --- | --- |
//! | `SENKOU1` | `D`, X `-0x400` | `1500a` | fade `256a` |
//! | `HIKARI` | camera axes, X `-0x400` | `0x1000 + 800a` | fade `256a` |
//! | `UCHI1`, `UCHI2` | `D`, Z `+0x100a` and `-0x100a` | `0x1000 + 128q` | fade 128 |
//! | `KOU` | facing the camera, group `a % 2` | `0x1000 + 128q` | gray 128 |
//! | `HADO`, `HADO1` | `D`, X `-0x400` | `(0x4000 - 300a, 900a, 0x4000 - 300a)` | fade `0x1000 - 256h` |
//!
//! `q = sin(51a) * 128 >> 12` with the Q12 sine of `0x1000` units per turn.
//! The intensity `h` is 8 and falls by one after the draws of ages 13..=19.
//!
//! A `KYU` sprite starts at the native local point
//! `(cos t * 2000 >> 12, sin t * 2000 >> 12, 2000)` for a random heading `t`.
//! It draws at the source plus `D` times the local point, facing the camera at
//! Q12 scale `0x2000` with group `a % 2`, for 10 ticks. After each draw the
//! local X and Y each add `trunc(-v / 4)` and the local Z subtracts 200.
//!
//! # Moving core
//!
//! The core step is the native direction normalized to `0x1000`, times 600,
//! shifted right by 12. On core age `c` the core draws `TAMA1`, `TAMA2` and
//! `MOTO` at `source + c * step` (`D`, X `-0x400`, Q12 scale `0x3000`, plain
//! control `16h`) and a `KOU` sprite at Q12 scale `0x4000`, gray `20h` and
//! group `c % 2`. The intensity `h` follows the `HADO` rule. After the draw the
//! core moves to `p = source + (c + 1) * step` and starts:
//!
//! - the common actor visual `0x44` at `p` plus `D` times
//!   `(cos t * 1200 >> 12, sin t * 1200 >> 12, 0)` for a random heading `t`;
//! - a `SOTO` shell at `p` for even `c`. It draws ages 3..=19 with `D`,
//!   X `-0x400`, Q12 scale `0x4000 - 400a` and fade `200a`;
//! - when `p` lies above the ground (native Y below zero), a `HAHEN1` chip at
//!   `p` on the ground, and for `c % 3 == 0` also an `IWA1..4` rock.
//!
//! A chip holds a random group `0..=6` at Q12 scale `0x2000` for 20 ticks.
//! Its native velocity is `(cos t * 120 >> 12, -50 - r, sin t * 120 >> 12)`
//! with `r` in `0..300`. After each draw it moves; below the ground (native Y
//! above zero) it returns to the ground and reverses its Y velocity, then the
//! Y velocity adds 20 and the roll adds `0x200`. Its gray is 128 through age
//! 12, then `16 * (20 - a)`.
//!
//! A rock starts on the ground at independent native X and Z offsets in
//! `[-2000, 1999]` from `p`, at Q12 scale `0x800`, rolled about native Z. It
//! draws 20 ticks with plain control `128 - 6a`; after each draw it rises by
//! 200 native units and its roll adds `0x100`.
//!
//! # Recipients and screen
//!
//! A recipient `BAKU1` sprite starts at the recipient's first attachment with
//! the native velocity `(0, 100, 0)` turned by random native Euler X and Z
//! angles. It plays its 16 groups at Q12 scale `0x6000` and moves after each
//! draw.
//!
//! The overlay adds the blue `b` to every viewport pixel, also in windows
//! wider or taller than the 320 by 240 view:
//! `b = 15k` through overlay age 15, 240 through age 35, then
//! `240 - 15 (k - 35)`.
//!
//! The arena stage color is black; the stage fade rises to `0x1000` over 16
//! ticks and falls to zero over 16 ticks from age 54.
//!
//! The bundle also loads `KEMU11`, which no part draws.
//!
//! # Differences
//!
//! - The `HADO` and core intensities and the overlay blue are globals that no
//!   cast resets; each cast in the game starts from the values the previous
//!   cast left. Each cast here starts at 8, 8 and 0. Category: shared-buffer
//!   side effects between casts.
//! - The chip and rock rolls start from uninitialized callback memory; they
//!   start at zero here. Category: uninitialized values.
//! - An acting actor without attachment selector 15 starts at its first
//!   attachment; the game reads its point table with the negative selector.
//!   Category: memory corruption.

use crate::direction_basis;
use crate::native::{native_vec, world_vec};
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::recipe::{RampTop, StageRamp};
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{euler_yxz, from_native_matrix};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ActorVisual, ArenaFadeRecipe, ArenaTarget, CameraOffset, CameraRecipe, EffectAnchor,
        EffectOperation, FrameHeading, FrameRecipe, FrameSlot, MeshAnimation, MeshAssetId,
        MeshMotion, MeshRecipe, MeshSample, ParticleDistribution, ParticleIntegrator,
        ParticleRecipe, PointSelection, RadialSample, SoundRecipe, SpriteAngle, SpriteAssetId,
        SpriteChoice, SpriteColor, SpritePlayback, SpriteRecipe, SpriteSample, SpriteScale,
        SpriteTrack, TrackPlane, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, f32::consts::FRAC_PI_2, sync::Arc};

const REVEAL_SOUND: u16 = 0xfa;

/// Declares the meshes, the sprite banks and the dispatch entry.
///
/// The `ENERGY00` and `ENERGY03` textures hold 17 palette rows from origin
/// 480; a table's row is its packed palette `>> 6` minus 480.
pub(crate) static TYOKYU: EffectScript = EffectScript {
    name: "tyokyu",
    assets: &[
        // Native descriptor multipliers 25 (50 for MOTO) precede world-unit conversion.
        mesh(HADO, "ff7/data/battle/special/tyokyu/hado.rsd", 25.0, false),
        mesh(
            HADO1,
            "ff7/data/battle/special/tyokyu/hado1.rsd",
            25.0,
            false,
        ),
        mesh(
            TAMA1,
            "ff7/data/battle/special/tyokyu/tama1.rsd",
            25.0,
            false,
        ),
        mesh(
            TAMA2,
            "ff7/data/battle/special/tyokyu/tama2.rsd",
            25.0,
            false,
        ),
        mesh(MOTO, "ff7/data/battle/special/tyokyu/moto.rsd", 50.0, false),
        mesh(SOTO, "ff7/data/battle/special/tyokyu/soto.rsd", 25.0, false),
        mesh(
            SENKOU,
            "ff7/data/battle/special/tyokyu/senkou1.rsd",
            25.0,
            false,
        ),
        mesh(
            HIKARI,
            "ff7/data/battle/special/tyokyu/hikari.rsd",
            25.0,
            false,
        ),
        mesh(IWA, "ff7/data/battle/special/tyokyu/iwa1.rsd", 25.0, true),
        mesh(
            IWA + 1,
            "ff7/data/battle/special/tyokyu/iwa2.rsd",
            25.0,
            true,
        ),
        mesh(
            IWA + 2,
            "ff7/data/battle/special/tyokyu/iwa3.rsd",
            25.0,
            true,
        ),
        mesh(
            IWA + 3,
            "ff7/data/battle/special/tyokyu/iwa4.rsd",
            25.0,
            true,
        ),
        mesh(
            UCHI1,
            "ff7/data/battle/special/tyokyu/uchi1.rsd",
            25.0,
            true,
        ),
        mesh(
            UCHI2,
            "ff7/data/battle/special/tyokyu/uchi2.rsd",
            25.0,
            true,
        ),
        // Packed palette 0x7808 gives row 0.
        bank(KOU, "ff7/data/battle/special/tyokyu/kou.s", ENERGY00, 2, 0),
        // Packed palette 0x78c8 gives row 3.
        bank(
            HAHEN,
            "ff7/data/battle/special/tyokyu/hahen1.s",
            ENERGY00,
            7,
            3,
        ),
        // Packed palette 0x7988 gives row 6.
        bank(
            BAKU,
            "ff7/data/battle/special/tyokyu/baku1.s",
            ENERGY03,
            BAKU_TICKS,
            6,
        ),
        // The effect directory has no KYU table; packed palette 0x7c08 gives row 16.
        bank(KYU, "ff7/data/battle/kyu.s", ENERGY00, 2, 16),
    ],
    entries: &EffectScriptEntry::start(&Tyokyu { plan: None }),
};

/// Identifies the `HADO` mesh.
const HADO: usize = 0;
/// Identifies the `HADO1` mesh.
const HADO1: usize = 1;
/// Identifies the `TAMA1` mesh.
const TAMA1: usize = 2;
/// Identifies the `TAMA2` mesh.
const TAMA2: usize = 3;
/// Identifies the `MOTO` mesh.
const MOTO: usize = 4;
/// Identifies the `SOTO` mesh.
const SOTO: usize = 5;
/// Identifies the `SENKOU1` mesh.
const SENKOU: usize = 6;
/// Identifies the `HIKARI` mesh.
const HIKARI: usize = 7;
/// Identifies the first of the `IWA1..4` meshes.
const IWA: usize = 8;
/// Identifies the `UCHI1` mesh.
const UCHI1: usize = 12;
/// Identifies the `UCHI2` mesh.
const UCHI2: usize = 13;

/// Identifies the `KOU` bank.
const KOU: usize = 0;
/// Identifies the `HAHEN1` bank.
const HAHEN: usize = 1;
/// Identifies the `BAKU1` bank.
const BAKU: usize = 2;
/// Identifies the `KYU` bank.
const KYU: usize = 3;

/// Names the texture of the `KOU`, `HAHEN1` and `KYU` tables.
const ENERGY00: &str = "ff7/data/battle/special/tyokyu/energy00.tex";
/// Names the texture of the `BAKU1` table.
const ENERGY03: &str = "ff7/data/battle/special/tyokyu/energy03.tex";

/// Selects the frame captured at the source point with world axes.
const SOURCE: usize = 0;

/// Defines the lifetime of the flashes, the `HADO` pair, the core, chips and rocks in battle frames.
const SHORT_TICKS: u16 = 20;
/// Defines the lifetime of the source `KOU` sprite and the shells in battle frames.
const SHELL_TICKS: u16 = 40;
/// Defines the lifetime of a `KYU` sprite in battle frames.
const KYU_TICKS: u16 = 10;
/// Defines the group count and lifetime of a recipient `BAKU1` sprite in battle frames.
const BAKU_TICKS: u16 = 16;
/// Defines the lifetime of the blue overlay in battle frames.
const OVERLAY_TICKS: u16 = 50;
/// Defines the age that starts the `HADO` pair, the core and the overlay.
const CORE_AGE: u32 = 20;
/// Defines the age that reveals every result.
const REVEAL_AGE: u32 = 40;
/// Defines the age that lightens the arena.
const LIGHTEN_AGE: u32 = 54;
/// Defines the age on which the root returns.
const RETURN_AGE: u32 = 69;
/// Defines the core age delay before a `SOTO` shell draws.
const SOTO_DELAY: u32 = 3;

/// Declares a mesh at a native descriptor multiplier.
const fn mesh(asset: usize, descriptor: &'static str, scale: f32, cull: bool) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale,
        cull,
        ..MeshSource::new(asset, descriptor, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Declares a sprite bank of `groups` groups on `texture` with palette row `palette`.
const fn bank(
    asset: usize,
    table: &'static str,
    texture: &'static str,
    groups: u16,
    palette: u8,
) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource {
        palette,
        ..SpriteSource::new(
            asset,
            table,
            SpriteTextures::Single(texture),
            SpriteFrames::Range {
                start: 0,
                end: groups as usize,
            },
            EffectBlend::Additive,
        )
    })
}

/// Plays the source flashes, the moving core, the recipient bursts and the screen and camera changes.
#[derive(Clone)]
struct Tyokyu {
    /// Placement saved at age 0; absent before the first tick.
    plan: Option<Plan>,
}

/// Holds the native placement that the owner saves at age 0.
#[derive(Clone)]
struct Plan {
    /// Native source point, rounded to whole units.
    source: Vec3,
    /// Native direction basis; absent when the direction is vertical or zero.
    basis: Option<Mat3>,
    /// Native core step per battle frame.
    step: Vec3,
    /// Source attachment selector that the source frame samples.
    selector: usize,
}

impl Plan {
    /// Saves the source point, the direction basis and the core step.
    fn new(context: &EffectContext) -> Result<Self> {
        let source = context
            .source
            .as_ref()
            .context("tyokyu needs an acting actor")?;
        // Selector 15 is the source point; an actor without it uses its first attachment.
        let (point, selector) = match source.attachments.get(15).cloned().flatten() {
            Some(point) => (point, 15),
            None => (source.position, 0),
        };
        let source = native_vec(point).round();
        let points: Vec<Vec3> = context
            .recipient_points
            .iter()
            .flatten()
            .map(|recipient| native_vec(recipient.position).round())
            .collect();
        // The mean of whole native units truncates toward zero.
        let center = if points.is_empty() {
            native_vec(context.origin).round()
        } else {
            (points.iter().sum::<Vec3>() / points.len() as f32).trunc()
        };
        let direction = center - source;
        // The Q12 unit direction times 600, shifted right by 12, rounds toward negative infinity.
        let unit = (direction.normalize_or_zero() * 4096.0).trunc();
        let step = (unit * 600.0 / 4096.0).floor();
        Ok(Self {
            source,
            basis: direction_basis(direction),
            step,
            selector,
        })
    }

    /// Returns `D` times a native local point, with the Q12 products rounded toward negative infinity.
    fn turn(&self, local: Vec3) -> Vec3 {
        self.basis
            .as_ref()
            .map_or(Vec3::ZERO, |basis| (*basis * local).floor())
    }

    /// Returns `D` turned by native Euler X `-0x400`, in Bevy world axes.
    ///
    /// The Euler X turn keeps its sign in Bevy axes because the axis conversion
    /// commutes with turns about X.
    fn upright(&self) -> Option<Quat> {
        self.basis
            .as_ref()
            .map(|basis| from_native_matrix(basis) * Quat::from_rotation_x(-FRAC_PI_2))
    }

    /// Returns an anchor at a native point, relative to the source frame.
    fn at(&self, point: Vec3) -> EffectAnchor {
        EffectAnchor::frame(SOURCE, world_vec(point - self.source)).unshifted()
    }

    /// Returns the core point after `ticks` steps.
    fn core(&self, ticks: u32) -> Vec3 {
        self.source + self.step * ticks as f32
    }
}

/// Returns the `HADO` and core intensity drawn at age `age`: 8, then one less after each draw of ages 13..=19.
fn intensity(age: i32) -> i32 {
    8 - (age - 13).max(0)
}

/// Returns the `KOU` and shell scale factor `q` of age `age`.
fn pulse(age: i32) -> i32 {
    Trig::F32Round.sin(Angle(age * 51)).mul(0x80)
}

/// Builds a mesh sample with a Bevy translation, rotation, Q12 axis scales and a black mix weight.
fn sample(translation: Vec3, rotation: Quat, scale: Vec3, mix: f32) -> MeshSample {
    MeshSample {
        transform: Transform {
            translation,
            rotation,
            scale: scale / 4096.0,
        },
        display_mix: Vec4::new(0.0, 0.0, 0.0, mix),
        ..MeshSample::IDENTITY
    }
}

/// Builds a mesh clip of asset `asset` at `anchor`.
fn clip(
    anchor: EffectAnchor,
    asset: usize,
    samples: Vec<MeshSample>,
    motion: Option<MeshMotion>,
) -> EffectOperation {
    EffectOperation::Mesh(MeshRecipe {
        anchor,
        motion,
        mesh: MeshAssetId(asset),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Describes a sprite that follows a precomputed path.
struct Flight {
    /// Bank of the sprite.
    asset: usize,
    /// Palette row of the bank's texture.
    palette: u8,
    /// Frame selection and display duration.
    playback: SpritePlayback,
    /// Q12 scale over `0x1000`.
    scale: f32,
    /// Bevy offsets from the anchor for each battle frame.
    path: Vec<Vec3>,
    /// Display colors for each battle frame; absent keeps the texture color.
    colors: Option<Vec<Vec4>>,
    /// Scale ratio and roll for each battle frame; absent keeps the birth scale.
    track: Option<Vec<SpriteSample>>,
}

impl Flight {
    /// Builds the sprite at `anchor`.
    fn start(self, anchor: EffectAnchor) -> EffectOperation {
        let first = self.path.first().cloned().unwrap_or(Vec3::ZERO);
        EffectOperation::ParticleBurst(ParticleRecipe {
            sprite: SpriteRecipe {
                anchor,
                assets: SpriteChoice::Fixed(SpriteAssetId(self.asset)),
                palettes: SpriteChoice::Fixed(self.palette),
                playback: self.playback,
                scale: SpriteScale::uniform(self.scale),
                color: match self.colors {
                    Some(colors) => SpriteColor::Track(colors.into()),
                    None => SpriteRecipe::DEFAULT.color,
                },
                track: self.track.map(|samples| {
                    Arc::new(SpriteTrack {
                        plane: TrackPlane::Camera,
                        samples: samples.into(),
                        orientation: SpriteAngle::Fixed { angle: 0.0 },
                    })
                }),
                ..SpriteRecipe::DEFAULT
            },
            count: 1,
            distribution: ParticleDistribution::Independent {
                position: VectorSpread::Fixed { value: first },
                velocity: VectorSpread::Fixed { value: Vec3::ZERO },
            },
            integrator: ParticleIntegrator::Path(self.path.into()),
            ..ParticleRecipe::DEFAULT
        })
    }
}

/// Returns a track sample with a scale ratio and a native roll in units of `0x1000` per turn.
fn track(scale: f32, roll: i32) -> SpriteSample {
    SpriteSample {
        offset: Vec2::ZERO,
        scale: Vec2::splat(scale),
        // A native roll about Z turns the opposite way about Bevy Z.
        roll: -Angle(roll).radians(),
        radial: RadialSample::Offset { distance: 0.0 },
    }
}

/// Builds the blue screen overlay for its 50 ticks.
///
/// The overlay adds its blue to every viewport pixel, so it covers windows
/// wider or taller than the 320 by 240 view.
fn overlay() -> EffectOperation {
    let colors: Vec<Vec3> = (0..i32::from(OVERLAY_TICKS))
        .map(|age| {
            let blue = match age {
                0..=15 => 15 * age,
                16..=35 => 240,
                _ => 240 - 15 * (age - 35),
            };
            Vec3::new(0.0, 0.0, color::flat(blue))
        })
        .collect();
    EffectOperation::ScreenColors(colors.into())
}

/// Returns the camera focus offsets of ages 21..=69, applied from age 22.
///
/// Age `a` moves the published focus by native Y `+0x10` (even `a`) or
/// `-0x10` (odd `a`) after its draw, so the view shows it from the next
/// frame. Native +Y is Bevy -Y at 0.01.
fn focus() -> EffectOperation {
    let samples: Vec<CameraOffset> = (21..70)
        .map(|age| CameraOffset {
            eye: Vec3::ZERO,
            focus: Vec3::new(0.0, if age % 2 == 0 { -0.16 } else { 0.16 }, 0.0),
            turn: Quat::IDENTITY,
        })
        .collect();
    EffectOperation::Camera(CameraRecipe {
        ticks: samples.len() as u16,
        samples: Cow::Owned(samples),
    })
}

impl Tyokyu {
    /// Builds the source flashes, the source `KOU` sprite and the shells of age 0.
    fn source_parts(plan: &Plan, operations: &mut Vec<EffectOperation>) {
        let at = plan.at(plan.source);
        if let Some(upright) = plan.upright() {
            let senkou = (0..i32::from(SHORT_TICKS))
                .map(|age| {
                    sample(
                        Vec3::ZERO,
                        upright,
                        Vec3::splat(1500.0 * age as f32),
                        color::control_mix(256 * age).w,
                    )
                })
                .collect();
            operations.push(clip(at.clone(), SENKOU, senkou, None));
        }
        let hikari = (0..i32::from(SHORT_TICKS))
            .map(|age| {
                sample(
                    Vec3::ZERO,
                    // Native Euler X -0x400 in camera axes.
                    Quat::from_rotation_x(-FRAC_PI_2),
                    Vec3::splat(4096.0 + 800.0 * age as f32),
                    color::control_mix(256 * age).w,
                )
            })
            .collect();
        operations.push(clip(at.clone(), HIKARI, hikari, Some(MeshMotion::Camera)));
        operations.push(
            Flight {
                asset: KOU,
                palette: 0,
                playback: SpritePlayback::Cycle { ticks: SHELL_TICKS },
                scale: 1.0,
                path: vec![Vec3::ZERO; usize::from(SHELL_TICKS)],
                colors: None,
                track: Some(
                    (0..i32::from(SHELL_TICKS))
                        .map(|age| track(Q12(4096 + 128 * pulse(age)).to_f32(), 0))
                        .collect(),
                ),
            }
            .start(at.clone()),
        );
        if let Some(basis) = plan.basis.as_ref() {
            let rotation = from_native_matrix(basis);
            for (asset, sign) in [(UCHI1, 1), (UCHI2, -1)] {
                let samples = (0..i32::from(SHELL_TICKS))
                    .map(|age| {
                        sample(
                            Vec3::ZERO,
                            rotation * euler_yxz(IVec3::new(0, 0, sign * 0x100 * age)),
                            Vec3::splat((4096 + 128 * pulse(age)) as f32),
                            color::control_mix(128).w,
                        )
                    })
                    .collect();
                operations.push(clip(at.clone(), asset, samples, None));
            }
        }
    }

    /// Builds a `KYU` sprite with a random heading.
    fn kyu(plan: &Plan, context: &mut EffectContext) -> EffectOperation {
        let heading = context.random.random_range(0..4096);
        let mut local = IVec3::new(
            Trig::F32RoundShifted.cos(Angle(heading)).mul(2000),
            Trig::F32Round.sin(Angle(heading)).mul(2000),
            2000,
        );
        let mut path = Vec::with_capacity(usize::from(KYU_TICKS));
        for _ in 0..KYU_TICKS {
            path.push(world_vec(plan.turn(local.as_vec3())));
            // Integer division truncates toward zero.
            local.x += -local.x / 4;
            local.y += -local.y / 4;
            local.z -= 200;
        }
        Flight {
            asset: KYU,
            palette: 16,
            playback: SpritePlayback::Cycle { ticks: KYU_TICKS },
            scale: 2.0,
            path,
            colors: None,
            track: None,
        }
        .start(plan.at(plan.source))
    }

    /// Builds the `HADO` pair, the core meshes and the core `KOU` sprite of age 20.
    fn core_parts(plan: &Plan, operations: &mut Vec<EffectOperation>) {
        let at = plan.at(plan.source);
        if let Some(upright) = plan.upright() {
            for asset in [HADO, HADO1] {
                let samples = (0..i32::from(SHORT_TICKS))
                    .map(|age| {
                        let flat = (16384 - 300 * age) as f32;
                        sample(
                            Vec3::ZERO,
                            upright,
                            Vec3::new(flat, 900.0 * age as f32, flat),
                            color::control_mix(4096 - 256 * intensity(age)).w,
                        )
                    })
                    .collect();
                operations.push(clip(at.clone(), asset, samples, None));
            }
            for asset in [TAMA1, TAMA2, MOTO] {
                let samples = (0..u32::from(SHORT_TICKS))
                    .map(|age| {
                        sample(
                            world_vec(plan.core(age) - plan.source),
                            upright,
                            Vec3::splat(12288.0),
                            1.0 - color::modulation(16 * intensity(age as i32)),
                        )
                    })
                    .collect();
                operations.push(clip(at.clone(), asset, samples, None));
            }
        }
        operations.push(
            Flight {
                asset: KOU,
                palette: 0,
                playback: SpritePlayback::Cycle { ticks: SHORT_TICKS },
                scale: 4.0,
                path: (0..u32::from(SHORT_TICKS))
                    .map(|age| world_vec(plan.core(age) - plan.source))
                    .collect(),
                colors: Some(
                    (0..i32::from(SHORT_TICKS))
                        .map(|age| Vec3::splat(color::modulation(20 * intensity(age))).extend(1.0))
                        .collect(),
                ),
                track: None,
            }
            .start(at),
        );
    }

    /// Builds the births that follow the core's step on core age `core`.
    fn core_births(
        plan: &Plan,
        core: u32,
        context: &mut EffectContext,
        operations: &mut Vec<EffectOperation>,
    ) {
        let point = plan.core(core + 1);
        let heading = context.random.random_range(0..4096);
        let local = Vec3::new(
            Trig::F32RoundShifted.cos(Angle(heading)).mul(1200) as f32,
            Trig::F32Round.sin(Angle(heading)).mul(1200) as f32,
            0.0,
        );
        operations.push(EffectOperation::ActorVisual(ActorVisual::Impact {
            visual: 0x44,
            scale: 1.0,
            anchor: plan.at(point + plan.turn(local)),
            mirror: false,
        }));
        // Native Y below zero lies above the ground.
        if point.y >= 0.0 {
            return;
        }
        let ground = Vec3::new(point.x, 0.0, point.z);
        let heading = context.random.random_range(0..4096);
        let mut velocity = IVec3::new(
            Trig::F32RoundShifted.cos(Angle(heading)).mul(120),
            -context.random.random_range(0..300) - 50,
            Trig::F32Round.sin(Angle(heading)).mul(120),
        );
        let group = context.random.random_range(0..7_usize);
        let mut position = IVec3::ZERO;
        let mut path = Vec::with_capacity(usize::from(SHORT_TICKS));
        let mut samples = Vec::with_capacity(usize::from(SHORT_TICKS));
        let mut colors = Vec::with_capacity(usize::from(SHORT_TICKS));
        for age in 0..i32::from(SHORT_TICKS) {
            path.push(world_vec(position.as_vec3()));
            samples.push(track(1.0, 0x200 * age));
            colors.push(
                Vec3::splat(color::modulation(if age <= 12 {
                    128
                } else {
                    16 * (20 - age)
                }))
                .extend(1.0),
            );
            position += velocity;
            if position.y > 0 {
                position.y = 0;
                velocity.y = -velocity.y;
            }
            velocity.y += 20;
        }
        operations.push(
            Flight {
                asset: HAHEN,
                palette: 3,
                playback: SpritePlayback::Hold {
                    frame: SpriteChoice::Fixed(group),
                    ticks: SHORT_TICKS,
                },
                scale: 2.0,
                path,
                colors: Some(colors),
                track: Some(samples),
            }
            .start(plan.at(ground)),
        );
        if core.is_multiple_of(3) {
            let x = context.random.random_range(0..4000) - 2000;
            let z = context.random.random_range(0..4000) - 2000;
            let variant = context.random.random_range(0..4_usize);
            let samples = (0..i32::from(SHORT_TICKS))
                .map(|age| {
                    sample(
                        world_vec(Vec3::new(0.0, -200.0 * age as f32, 0.0)),
                        euler_yxz(IVec3::new(0, 0, 0x100 * age)),
                        Vec3::splat(2048.0),
                        1.0 - color::modulation(128 - 6 * age),
                    )
                })
                .collect();
            operations.push(clip(
                plan.at(ground + Vec3::new(x as f32, 0.0, z as f32)),
                IWA + variant,
                samples,
                None,
            ));
        }
    }

    /// Builds the `SOTO` shell born on core age `core`, from its first drawn age.
    fn soto(plan: &Plan, core: u32) -> Option<EffectOperation> {
        let upright = plan.upright()?;
        let samples = (SOTO_DELAY as i32..i32::from(SHORT_TICKS))
            .map(|age| {
                sample(
                    Vec3::ZERO,
                    upright,
                    Vec3::splat((16384 - 400 * age) as f32),
                    color::control_mix(200 * age).w,
                )
            })
            .collect();
        Some(clip(plan.at(plan.core(core + 1)), SOTO, samples, None))
    }

    /// Builds a recipient `BAKU1` sprite moving along a random direction.
    ///
    /// The sprite runs in the actor callback pool, so it does not hold the action.
    fn baku(context: &mut EffectContext) -> EffectOperation {
        let angles = IVec3::new(
            context.random.random_range(0..4096),
            0,
            context.random.random_range(0..4096),
        );
        // Native (0, 100, 0) converts to Bevy (0, -100, 0) * 0.01 before the turn.
        let velocity = euler_yxz(angles) * Vec3::new(0.0, -100.0 * BATTLE_SCALE, 0.0);
        EffectOperation::detached(
            Flight {
                asset: BAKU,
                palette: 6,
                playback: SpritePlayback::Bank,
                scale: 6.0,
                path: (0..BAKU_TICKS)
                    .map(|age| velocity * f32::from(age))
                    .collect(),
                colors: None,
                track: None,
            }
            .start(EffectAnchor::recipient(PointSelection::Attachment(0)).unshifted()),
        )
    }
}

impl EffectBehavior for Tyokyu {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            self.plan = Some(Plan::new(context)?);
        }
        let plan = self.plan.clone().context("tyokyu plan is unresolved")?;
        let mut operations = Vec::new();
        if age == 0 {
            // Later operations of this tick sample the frame.
            operations.push(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(SOURCE),
                origin: EffectAnchor::source(PointSelection::Attachment(plan.selector)).unshifted(),
                axes: Vec3::ONE,
                heading: FrameHeading::Direction(Vec3::Z),
                offset: Vec3::ZERO,
                reach: None,
                floor: false,
            }));
            operations.push(EffectOperation::sound(SoundRecipe::at(
                0x18b,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )));
            operations.push(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(
                        StageRamp::q16(0x1000, 16, LIGHTEN_AGE, 16, RampTop::Peak)
                            .weights(LIGHTEN_AGE + 17),
                    ),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Modulate,
            });
            Self::source_parts(&plan, &mut operations);
        }
        if age < 16 {
            for _ in 0..4 {
                operations.push(Self::kyu(&plan, context));
            }
        }
        if age == CORE_AGE {
            operations.push(EffectOperation::sound(SoundRecipe::at(
                0x176,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )));
            Self::core_parts(&plan, &mut operations);
            operations.push(overlay());
        }
        if let Some(core) = age
            .checked_sub(CORE_AGE)
            .filter(|core| *core < u32::from(SHORT_TICKS))
        {
            Self::core_births(&plan, core, context, &mut operations);
        }
        if let Some(core) = age
            .checked_sub(CORE_AGE + SOTO_DELAY)
            .filter(|core| *core < u32::from(SHORT_TICKS) && core % 2 == 0)
        {
            operations.extend(Self::soto(&plan, core));
        }
        if age == CORE_AGE + 2 {
            operations.push(focus());
        }
        if age == REVEAL_AGE {
            operations.push(EffectOperation::sound(SoundRecipe::center(REVEAL_SOUND)));
        }
        let mut root = context.branch(None, 0);
        root.start_all(operations)?;
        if (37..=43).contains(&age) {
            for recipient in 0..context.recipients {
                let operation = Self::baku(context);
                context.branch(Some(recipient), 0).start(operation)?;
            }
        }
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= RETURN_AGE))
    }
}
