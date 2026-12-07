//! Defines JAMMER and JAMMER2, sound waves toward the recipients and recipient flashes; JAMMER2 adds a rainbow arch.
//!
//! Magic Extinguish plays [`JAMMER`](crate::enemy::jammer2::JAMMER); Materia-jammer and Aurora
//! Fence play [`JAMMER2`](crate::enemy::jammer2::JAMMER2). [`Jammer`] starts a recipient branch
//! every four ticks; the waves of a branch fly toward its recipient. [`Jammer2`] is a mask-wide
//! owner: the waves fly toward the center of every recipient, and the late flashes and sprites
//! start at each recipient.
//!
//! # JAMMER timeline
//!
//! Ages are branch ages; branch `n` starts on invocation age `4 * n`.
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Saves the acting enemy's attachment selector 9 and the recipient's attachment selector 0; plays sound `0x11e` at the recipient. |
//! | 0..=19 | Sends a `ONPA` wave from the saved source point. |
//! | 24 | Flashes a `HIKARI` disc at the saved recipient point and plays sound `0x189` at the recipient. |
//! | 25..=35 | Starts two `HIKARI` sprites near the recipient. |
//! | 30 | Reveals the recipient's result. |
//! | 50 | Ends the branch; the late sprites continue. |
//!
//! A JAMMER wave has velocity `trunc((recipient - source) / 15)` plus a
//! random vector of radius 60, turned about native Y by the source-to-recipient
//! heading. Its late sprites play a random table of `HIKARI1..3`. Waves, discs
//! and late sprites otherwise match JAMMER2's.
//!
//! # JAMMER2 timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Saves the acting enemy's attachment selector 9 and plays sound `0x11e` at the acting enemy. |
//! | 0..=19 | Sends two `ONPA` waves from the saved point. |
//! | 30 | Starts the `NIZI` arch for 30 ticks and tints the arena green. |
//! | 54 | Flashes a `HIKARI` disc at each recipient and plays sound `0x189`. |
//! | 57..=63 | Starts two `HIKARI` or `BAKU` sprites near each recipient. |
//! | 60 | Reveals every result. |
//! | 69 | Starts the arena tint's ten-tick fade back. |
//! | 70 | Returns; the late sprites and the tint fade continue. |
//!
//! # Waves
//!
//! A wave starts at the saved point with native velocity
//! `trunc((center - source) / 15)` plus a random vector
//! `(cos a * 100 >> 12, sin a * 100 >> 12, 0)` turned about native Y by the
//! source-to-center heading. It draws, then moves, for 20 ticks. It draws the
//! single group of a random `ONPA1..7` table facing the camera at Q12 scale
//! `0x1400`, rolled by `age * 0x100`, at gray 128 through age 12 and
//! `(20 - age) * 16` after.
//!
//! # Arch and discs
//!
//! The arch is camera-local at native `(0, -400, 8000)`, turned by native
//! Euler `(0x420, age * 32, 0)` (X after Y after Z), with Q12 axes
//! `(0x1800, 0x2000 + 300 * age, 0x1800)`. Its fade control is
//! `0x1000 - 0x200 * c`: the counter `c` rises by one after the draws of ages
//! 0..=7 and falls by one after the draws of ages 23..=29. A control `f`
//! keeps `255 - (f >> 4)` of 255 of the colors, and none at `f = 0x1000`. The
//! disc stands at the recipient's first attachment in camera axes, turned by
//! native Euler X `-0x400`, at Q12 scale `0x800 + 600 * age` for 15 ticks; its
//! control `age * 0x100` darkens it by `age / 16`.
//!
//! # Late sprites
//!
//! A late sprite starts at independent native offsets in `[-600, 599]` from
//! the recipient's first attachment and plays a random table of `HIKARI1..3`
//! and `BAKU1..7` at Q12 scale `0x1800`. Its native velocity is
//! `(cos a * 60 >> 12, sin a * 60 >> 12, 0)` turned about native Y by a random
//! angle; it draws, then moves.
//!
//! # Arena tint
//!
//! The stage color is `(0, 0x20, 0)`. The stage fade rises to `0xfff` over ten
//! ticks from age 30 and falls to zero over ten ticks from age 69.
//!
//! # Differences
//!
//! - JAMMER2 only: the arch counter is a global that no cast resets and that each cast
//!   leaves one higher. Lifestream starts every cast at zero (shared-state
//!   side effect between casts).

use crate::native::{native, world_float};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{angular_rate, euler_xyz};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorSlot, ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, MeshAnimation,
        MeshAssetId, MeshMotion, MeshRecipe, MeshSample, ParticleDistribution, ParticleIntegrator,
        ParticleRecipe, PointSelection, SoundRecipe, SpriteAngle, SpriteAssetId, SpriteChoice,
        SpriteColor, SpritePlayback, SpriteRecipe, SpriteRotation, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, f32::consts::TAU, sync::Arc};

const FLASH_SOUND: u16 = 0x189;

/// Declares the disc and arch meshes, the wave and late sprite banks and the dispatch entry.
///
/// Each texture holds 17 palette rows from origin 480; a table's row is its
/// packed palette `>> 6` minus 480.
pub(crate) static JAMMER2: EffectScript = EffectScript {
    name: "jammer2",
    assets: &[
        // Native descriptor multipliers 25 precede world-unit conversion.
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                DISC.0,
                "ff7/data/battle/special/jammer2/hikari.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            cull: false,
            ..MeshSource::new(
                ARCH.0,
                "ff7/data/battle/special/jammer2/nizi.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        // ONPA1..7 use packed palettes 0x7808..0x7988: rows 0..=6.
        bank(
            0,
            "ff7/data/battle/special/jammer2/onpa1.s",
            PAGE_WAVES,
            1,
            0,
        ),
        bank(
            1,
            "ff7/data/battle/special/jammer2/onpa2.s",
            PAGE_WAVES,
            1,
            1,
        ),
        bank(
            2,
            "ff7/data/battle/special/jammer2/onpa3.s",
            PAGE_WAVES,
            1,
            2,
        ),
        bank(
            3,
            "ff7/data/battle/special/jammer2/onpa4.s",
            PAGE_WAVES,
            1,
            3,
        ),
        bank(
            4,
            "ff7/data/battle/special/jammer2/onpa5.s",
            PAGE_WAVES,
            1,
            4,
        ),
        bank(
            5,
            "ff7/data/battle/special/jammer2/onpa6.s",
            PAGE_WAVES,
            1,
            5,
        ),
        bank(
            6,
            "ff7/data/battle/special/jammer2/onpa7.s",
            PAGE_WAVES,
            1,
            6,
        ),
        // HIKARI1..3 use packed palettes 0x7b88..0x7c08: rows 14..=16.
        bank(
            7,
            "ff7/data/battle/special/jammer2/hikari1.s",
            PAGE_LIGHTS,
            6,
            14,
        ),
        bank(
            8,
            "ff7/data/battle/special/jammer2/hikari2.s",
            PAGE_LIGHTS,
            6,
            15,
        ),
        bank(
            9,
            "ff7/data/battle/special/jammer2/hikari3.s",
            PAGE_LIGHTS,
            6,
            16,
        ),
        // BAKU1..7 use packed palettes 0x79c8..0x7b48: rows 7..=13. The
        // effect directory has no BAKU4..7 tables and no JAMMA03 texture, so
        // they load from the battle directory.
        bank(
            10,
            "ff7/data/battle/special/jammer2/baku1.s",
            PAGE_BURSTS,
            16,
            7,
        ),
        bank(
            11,
            "ff7/data/battle/special/jammer2/baku2.s",
            PAGE_BURSTS,
            16,
            8,
        ),
        bank(
            12,
            "ff7/data/battle/special/jammer2/baku3.s",
            PAGE_BURSTS,
            16,
            9,
        ),
        bank(13, "ff7/data/battle/baku4.s", PAGE_BURSTS, 16, 10),
        bank(14, "ff7/data/battle/baku5.s", PAGE_BURSTS, 16, 11),
        bank(15, "ff7/data/battle/baku6.s", PAGE_BURSTS, 16, 12),
        bank(16, "ff7/data/battle/baku7.s", PAGE_BURSTS, 16, 13),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Declares the disc mesh, the wave and late sprite banks and the dispatch entry of Magic Extinguish.
///
/// The banks match the first ten banks of [`JAMMER2`], with the same palette rows.
pub(crate) static JAMMER: EffectScript = EffectScript {
    name: "jammer",
    assets: &[
        // The native descriptor multiplier 25 precedes world-unit conversion.
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                DISC.0,
                "ff7/data/battle/special/jammer/hikari.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        bank(
            0,
            "ff7/data/battle/special/jammer/onpa1.s",
            JAMMER_WAVES,
            1,
            0,
        ),
        bank(
            1,
            "ff7/data/battle/special/jammer/onpa2.s",
            JAMMER_WAVES,
            1,
            1,
        ),
        bank(
            2,
            "ff7/data/battle/special/jammer/onpa3.s",
            JAMMER_WAVES,
            1,
            2,
        ),
        bank(
            3,
            "ff7/data/battle/special/jammer/onpa4.s",
            JAMMER_WAVES,
            1,
            3,
        ),
        bank(
            4,
            "ff7/data/battle/special/jammer/onpa5.s",
            JAMMER_WAVES,
            1,
            4,
        ),
        bank(
            5,
            "ff7/data/battle/special/jammer/onpa6.s",
            JAMMER_WAVES,
            1,
            5,
        ),
        bank(
            6,
            "ff7/data/battle/special/jammer/onpa7.s",
            JAMMER_WAVES,
            1,
            6,
        ),
        bank(
            7,
            "ff7/data/battle/special/jammer/hikari1.s",
            JAMMER_LIGHTS,
            6,
            14,
        ),
        bank(
            8,
            "ff7/data/battle/special/jammer/hikari2.s",
            JAMMER_LIGHTS,
            6,
            15,
        ),
        bank(
            9,
            "ff7/data/battle/special/jammer/hikari3.s",
            JAMMER_LIGHTS,
            6,
            16,
        ),
    ],
    entries: &EffectScriptEntry::start(&JAMMER_TEMPLATE),
};

/// Defines JAMMER's wave texture page.
const JAMMER_WAVES: &str = "ff7/data/battle/special/jammer/jamma00.tex";
/// Defines JAMMER's `HIKARI` sprite texture page.
const JAMMER_LIGHTS: &str = "ff7/data/battle/special/jammer/jamma01.tex";

/// Defines the wave texture page.
const PAGE_WAVES: &str = "ff7/data/battle/special/jammer2/jamma00.tex";
/// Defines the `HIKARI` sprite texture page.
const PAGE_LIGHTS: &str = "ff7/data/battle/special/jammer2/jamma01.tex";
/// Defines the `BAKU` sprite texture page.
const PAGE_BURSTS: &str = "ff7/data/battle/jamma03.tex";

/// Declares sprite bank `asset` from table `table`, playing its first `groups` groups under palette row `palette`.
const fn bank(
    asset: usize,
    table: &'static str,
    texture: &'static str,
    groups: usize,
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
                end: groups,
            },
            EffectBlend::Additive,
        )
    })
}

/// Returns the palette row of sprite bank `bank`, as declared in [`JAMMER2`].
fn palette(bank: usize) -> u8 {
    match bank {
        0..=6 => bank as u8,
        7..=9 => bank as u8 + 7,
        _ => bank as u8 - 3,
    }
}

/// Returns the group count of sprite bank `bank`, as declared in [`JAMMER2`].
fn groups(bank: usize) -> usize {
    match bank {
        0..=6 => 1,
        7..=9 => 6,
        _ => 16,
    }
}

/// Identifies the `HIKARI` disc mesh.
const DISC: MeshAssetId = MeshAssetId(0);
/// Identifies the `NIZI` arch mesh.
const ARCH: MeshAssetId = MeshAssetId(1);

/// Identifies the first late sprite bank; banks `7..17` are `HIKARI1..3` and `BAKU1..7`.
const LATE_BANKS: usize = 7;

/// Identifies the saved source slot.
const SOURCE: usize = 0;

/// Defines JAMMER's recipient branch spacing.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);

/// Defines a JAMMER branch's duration in battle frames.
const BRANCH_TICKS: u32 = 50;

/// Defines the number of draws of a wave.
const WAVE_TICKS: usize = 20;

/// Defines the number of draws of a disc.
const DISC_TICKS: u16 = 15;

/// Defines the number of draws of the arch.
const ARCH_TICKS: u32 = 30;

/// Defines the stage fade ramp duration in battle frames.
const FADE_TICKS: i64 = 10;

/// Plays the waves, the arch, the recipient flashes and sprites and the result reveal.
///
/// Action bindings must supply the acting actor's attachment selector 9.
#[derive(Clone)]
struct Jammer2 {
    /// Native source point and wave base velocity, captured on age 0.
    flight: Option<(IVec3, IVec3)>,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Jammer2 = Jammer2 { flight: None };

/// Plays JAMMER's recipient branches: waves, the disc, the late sprites and the result reveals.
///
/// Action bindings must supply the acting actor's attachment selector 9 and
/// each recipient's attachment selector 0. Branch `n` saves its source point
/// in slot `2 * n + 1` and its recipient point in slot `2 * n + 2`.
#[derive(Clone)]
struct Jammer {
    /// Native wave base velocity and heading of each branch, captured on its age 0.
    flights: Vec<Option<(IVec3, i32)>>,
}

/// Supplies the empty JAMMER state cloned at each start.
static JAMMER_TEMPLATE: Jammer = Jammer {
    flights: Vec::new(),
};

/// Turns the native X/Y vector `(x, y, 0)` about native Y by `heading`.
///
/// The right-handed turn maps `(x, y, 0)` to `(cos * x >> 12, y, -sin * x >> 12)`.
fn turn(x: i32, y: i32, heading: i32) -> IVec3 {
    let (sin, cos) = Trig::F32Trunc.sin_cos(Angle(heading));
    IVec3::new(cos.mul(x), y, (-sin).mul(x))
}

/// Samples a random vector of native `radius` in the native X/Y plane: `(cos a * r >> 12, sin a * r >> 12)`.
fn planar(context: &mut EffectContext, radius: i32) -> (i32, i32) {
    let (sin, cos) = Trig::F32Trunc.sin_cos(Angle(context.random.random_range(0..4096)));
    (cos.mul(radius), sin.mul(radius))
}

/// Returns the native path of a sprite that draws, then moves by `velocity`, for `ticks` draws.
fn path(velocity: IVec3, ticks: usize) -> Arc<[Vec3]> {
    (0..ticks as i32)
        .map(|age| world_float(velocity * age))
        .collect()
}

/// Builds a wave that leaves the source point saved in `slot` with native `velocity` in bank `bank`.
fn wave(slot: usize, velocity: IVec3, bank: usize) -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::saved(slot).unshifted(),
            assets: SpriteChoice::Fixed(SpriteAssetId(bank)),
            palettes: SpriteChoice::Fixed(palette(bank)),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(0),
                ticks: WAVE_TICKS as u16,
            },
            // Native Q12 scale 0x1400 is 1.25.
            scale: SpriteScale::uniform(1.25),
            rotation: SpriteRotation {
                phase: SpriteAngle::Fixed { angle: 0.0 },
                // Native view roll 0x100 per tick reverses in Bevy axes.
                speed: -angular_rate(0x100 as f32),
            },
            // Native RGB 128 through age 12, then (20 - age) * 16 to 16 at age 19.
            color: SpriteColor::Fade {
                from: Vec3::splat(color::modulation(128)).extend(1.0),
                to: Vec3::splat(color::modulation(16)).extend(1.0),
                start: 12,
                end: 19,
            },
            ..SpriteRecipe::DEFAULT
        },
        count: 1,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: Vec3::ZERO },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::Path(path(velocity, WAVE_TICKS)),
        ..ParticleRecipe::DEFAULT
    })
}

/// Builds a late sprite of bank `bank` at native `offset` from the recipient's first attachment.
fn late(offset: IVec3, velocity: IVec3, bank: usize) -> EffectOperation {
    let ticks = groups(bank);
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::recipient(PointSelection::Attachment(0)).unshifted(),
            assets: SpriteChoice::Fixed(SpriteAssetId(bank)),
            palettes: SpriteChoice::Fixed(palette(bank)),
            // Native Q12 scale 0x1800 is 1.5.
            scale: SpriteScale::uniform(1.5),
            ..SpriteRecipe::DEFAULT
        },
        count: 1,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed {
                value: world_float(offset),
            },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::Path(path(velocity, ticks)),
        ..ParticleRecipe::DEFAULT
    })
}

/// Samples a late sprite near the recipient from the first `tables` late banks.
fn scatter(context: &mut EffectContext, tables: usize) -> EffectOperation {
    let offset = IVec3::new(
        context.random.random_range(-600..600),
        context.random.random_range(-600..600),
        context.random.random_range(-600..600),
    );
    let bank = LATE_BANKS + context.random.random_range(0..tables);
    let (x, y) = planar(context, 60);
    let heading = context.random.random_range(0..4096);
    late(offset, turn(x, y, heading), bank)
}

/// Builds the disc at `anchor`.
fn disc(anchor: EffectAnchor) -> EffectOperation {
    let samples: Arc<[MeshSample]> = (0..DISC_TICKS)
        .map(|age| MeshSample {
            transform: Transform {
                // Native Euler X -0x400 turns the flat disc to face the camera.
                rotation: Quat::from_rotation_x(-TAU / 4.0),
                // Native Q12 scale 0x800 + 600 * age.
                scale: Vec3::splat((2048.0 + 600.0 * f32::from(age)) / 4096.0),
                ..Transform::IDENTITY
            },
            // Control age * 0x100 keeps 255 - age * 16 of the colors.
            display_mix: color::keep(color::inverse_level(i32::from(age) * 0x100)),
            ..MeshSample::IDENTITY
        })
        .collect();
    EffectOperation::Mesh(MeshRecipe {
        anchor,
        motion: Some(MeshMotion::Camera),
        mesh: DISC,
        animation: MeshAnimation::Samples(samples),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds the camera-local arch.
fn arch() -> EffectOperation {
    let mut counter = 0_i32;
    let samples: Arc<[MeshSample]> = (0..ARCH_TICKS as i32)
        .map(|age| {
            // Control 0x1000 - 0x200 * c keeps (255 - (control >> 4)) & 255 of 255, or none at 0x1000.
            let control = 0x1000 - 0x200 * counter;
            let fade = control >> 4;
            let kept = if fade < 256 { (255 - fade) & 255 } else { 0 };
            if age < 8 {
                counter += 1;
            }
            if age > 22 {
                counter -= 1;
            }
            MeshSample {
                transform: Transform {
                    // Native camera-local (0, -400, 8000) becomes Bevy camera-local (0, 4, -80).
                    translation: Vec3::new(0.0, 4.0, -80.0),
                    rotation: euler_xyz(IVec3::new(0x420, age * 32, 0)),
                    // Native Q12 axes (0x1800, 0x2000 + 300 * age, 0x1800).
                    scale: Vec3::new(1.5, (8192.0 + 300.0 * age as f32) / 4096.0, 1.5),
                },
                display_mix: Vec4::new(0.0, 0.0, 0.0, 1.0 - kept as f32 / 255.0),
                ..MeshSample::IDENTITY
            }
        })
        .collect();
    EffectOperation::Mesh(MeshRecipe {
        motion: Some(MeshMotion::Eye),
        mesh: ARCH,
        animation: MeshAnimation::Samples(samples),
        ..MeshRecipe::DEFAULT
    })
}

/// Returns the arena tint weights from age 30: a rise over ten ticks and a fall from age 69.
///
/// The stage fade is a Q16 accumulator that rises by `0x1000_0000 / 10` per
/// tick to `0xfff`, then falls by `(0xfff << 16) / 10` per tick. Stage fade
/// `f` weighs [`color::stage_weight`].
fn tint() -> Vec<f32> {
    // The fall starts 39 ticks after the rise: owner age 69 minus 30.
    let guard = 39;
    (0..=guard + FADE_TICKS)
        .map(|age| {
            let fade = if age < guard {
                (age.min(FADE_TICKS) * (0x1000_0000 / FADE_TICKS)) >> 16
            } else {
                (0x0fff_0000 - (age - guard) * (0x0fff_0000 / FADE_TICKS)) >> 16
            };
            // Clamping to 0..=0x1000 keeps the cast lossless and does not change the weight.
            color::stage_weight(fade.clamp(0, 0x1000) as i32)
        })
        .collect()
}

impl EffectBehavior for Jammer2 {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            let source = context
                .source
                .as_ref()
                .and_then(|source| source.attachments.get(9).cloned().flatten())
                .context("jammer2 requires the acting actor's attachment selector 9")?;
            let source = native(source);
            // The invocation placement is the target-mask center.
            let center = native(context.origin);
            // The original divides 16-bit words and truncates toward zero.
            self.flight = Some((source, (center - source) / 15));
            let mut root = context.branch(None, 0);
            root.start(EffectOperation::sound(SoundRecipe::at(
                0x11e,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )))?;
            root.start(EffectOperation::CaptureAnchor {
                slot: AnchorSlot(SOURCE),
                anchor: EffectAnchor::source(PointSelection::Attachment(9)),
            })?;
        }
        if age < WAVE_TICKS as u32 {
            if let Some((source, base)) = self.flight {
                let difference = native(context.origin) - source;
                // The heading turns native +Z toward the center: atan2(dx, dz) in 0x1000 units per turn.
                let heading =
                    Angle::units_from_radians((difference.x as f32).atan2(difference.z as f32))
                        .round() as i32;
                let mut operations = Vec::with_capacity(2);
                for _ in 0..2 {
                    let (x, y) = planar(context, 100);
                    let bank = context.random.random_range(0..7);
                    operations.push(wave(SOURCE, base + turn(x, y, heading), bank));
                }
                let mut root = context.branch(None, 0);
                root.start_all(operations)?;
            }
        }
        if age == 30 {
            let mut root = context.branch(None, 0);
            root.start(arch())?;
            root.start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(tint()),
                    // Stage color bytes (0, 0x20, 0).
                    color: color::flat_rgb(IVec3::new(0, 0x20, 0)),
                },
                target: ArenaTarget::Modulate,
            })?;
        }
        if age == 54 {
            for recipient in 0..context.recipients {
                context
                    .branch(Some(recipient), 0)
                    .start(disc(EffectAnchor::recipient(PointSelection::Attachment(0))))?;
            }
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe::center(FLASH_SOUND)))?;
        }
        if (57..64).contains(&age) {
            for recipient in 0..context.recipients {
                let mut operations = Vec::with_capacity(2);
                for _ in 0..2 {
                    operations.push(scatter(context, 10));
                }
                let mut branch = context.branch(Some(recipient), 0);
                branch.start_all(operations)?;
            }
        }
        if age == 60 {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= 70))
    }
}

impl EffectBehavior for Jammer {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            self.flights = vec![None; context.recipients];
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let source_slot = 2 * recipient + 1;
            let target_slot = source_slot + 1;
            let mut operations = Vec::new();
            if age == 0 {
                let source = context
                    .source
                    .as_ref()
                    .and_then(|source| source.attachments.get(9).cloned().flatten())
                    .context("jammer requires the acting actor's attachment selector 9")?;
                let target = context
                    .recipient_points
                    .get(recipient)
                    .and_then(|point| point.as_ref())
                    .and_then(|point| point.attachments.first().cloned().flatten())
                    .context("jammer requires the recipient's attachment selector 0")?;
                let difference = native(target) - native(source);
                // The heading turns native +Z toward the recipient: atan2(dx, dz) in 0x1000 units per turn.
                let heading =
                    Angle::units_from_radians((difference.x as f32).atan2(difference.z as f32))
                        .round() as i32;
                // The original divides 16-bit words and truncates toward zero.
                if let Some(slot) = self.flights.get_mut(recipient) {
                    *slot = Some((difference / 15, heading));
                }
                operations.push(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(source_slot),
                    anchor: EffectAnchor::source(PointSelection::Attachment(9)),
                });
                operations.push(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(target_slot),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                });
                operations.push(EffectOperation::sound(SoundRecipe::at(
                    0x11e,
                    EffectAnchor::recipient(PointSelection::Attachment(0)),
                )));
            }
            if age < WAVE_TICKS as u32 {
                if let Some((base, heading)) = self.flights.get(recipient).cloned().flatten() {
                    let (x, y) = planar(context, 60);
                    let bank = context.random.random_range(0..7);
                    operations.push(wave(source_slot, base + turn(x, y, heading), bank));
                }
            }
            if age == 24 {
                operations.push(disc(EffectAnchor::saved(target_slot)));
                operations.push(EffectOperation::sound(SoundRecipe::at(
                    0x189,
                    EffectAnchor::recipient(PointSelection::Attachment(0)),
                )));
            }
            if (25..36).contains(&age) {
                for _ in 0..2 {
                    operations.push(scatter(context, 3));
                }
            }
            if age == 30 {
                operations.push(EffectOperation::RevealRecipient);
            }
            let mut branch = context.branch(Some(recipient), 0);
            branch.start_all(operations)?;
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}
