//! Defines DAIONPA, sound waves to the target-mask center, a camera-local swirl and recipient flashes.
//!
//! Voice of Ages and Big Sound play [`DAIONPA`](crate::enemy::daionpa::DAIONPA) (enemy effect
//! `0x84`). [`Daionpa`] is a mask-wide owner: the waves fly toward the center of every recipient,
//! and the late flashes and sprites start at each recipient.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Saves the acting enemy's attachment selector 8 and plays sound `0x118` at the acting enemy. |
//! | 0..=19 | Sends two `ONPA` waves from the saved point. |
//! | 30 | Starts the `NIZI` arch for 30 ticks, tints the arena blue and plays sound `0xf6` at the center. |
//! | 54 | Flashes a `HIKARI` disc at each recipient and plays sound `0x189` at the center. |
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
//! `0x1000 - 0x100 * c`: the counter `c` rises by one after the draws of ages
//! 0..=7 and falls by one after the draws of ages 23..=29. A control `f`
//! keeps `255 - (f >> 4)` of 255 of the colors, and none at `f = 0x1000`. The
//! disc stands at the recipient's first attachment in camera axes, turned by
//! native Euler X `-0x400`, at Q12 scale `0x800 + 600 * age` for 15 ticks; its
//! control `age * 0x100` keeps `255 - 16 * age` of 255 of the colors.
//!
//! # Late sprites
//!
//! A late sprite starts at independent native offsets in `[-600, 599]` from
//! the recipient's first attachment and plays a random table of `HIKARI1..3`
//! and `BAKU1..3` at Q12 scale `0x1800`. Its native velocity is
//! `(cos a * 60 >> 12, sin a * 60 >> 12, 0)` turned about native Y by a random
//! angle; it draws, then moves. The original also draws a random scale of
//! `0x1000`, `0x1800` or `0x2000` that the sprite does not read.
//!
//! # Arena tint
//!
//! The stage color is `(0, 0, 0x20)`. The stage fade rises to `0x1000` over
//! ten ticks from age 30 and falls to zero over ten ticks from age 69.
//!
//! # Differences
//!
//! - The arch counter is a global that no cast resets and that each cast
//!   leaves one higher. Lifestream starts every cast at zero (shared-state
//!   side effect between casts).

use crate::native::{native, world_float};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{angular_rate, euler_xyz};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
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

const ARCH_SOUND: u16 = 0xf6;
const FLASH_SOUND: u16 = 0x189;

/// Declares the disc and arch meshes, the wave and late sprite banks and the dispatch entry.
///
/// A table's palette row is its packed palette `>> 6` minus the palette
/// origin 480.
pub(crate) static DAIONPA: EffectScript = EffectScript {
    name: "daionpa",
    assets: &[
        // Native descriptor multipliers 25 precede world-unit conversion.
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                DISC.0,
                "ff7/data/battle/special/daionpa/hikari.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        // The arch textures `A1..A8` lie in the battle directory.
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            texture_directory: Some("ff7/data/battle"),
            cull: false,
            ..MeshSource::new(
                ARCH.0,
                "ff7/data/battle/special/daionpa/nizi.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        // ONPA1..7 use packed palettes 0x7808..0x7988: rows 0..=6.
        bank(
            0,
            "ff7/data/battle/special/daionpa/onpa1.s",
            PAGE_LIGHTS,
            1,
            0,
        ),
        bank(
            1,
            "ff7/data/battle/special/daionpa/onpa2.s",
            PAGE_LIGHTS,
            1,
            1,
        ),
        bank(
            2,
            "ff7/data/battle/special/daionpa/onpa3.s",
            PAGE_LIGHTS,
            1,
            2,
        ),
        bank(
            3,
            "ff7/data/battle/special/daionpa/onpa4.s",
            PAGE_LIGHTS,
            1,
            3,
        ),
        bank(
            4,
            "ff7/data/battle/special/daionpa/onpa5.s",
            PAGE_LIGHTS,
            1,
            4,
        ),
        bank(
            5,
            "ff7/data/battle/special/daionpa/onpa6.s",
            PAGE_LIGHTS,
            1,
            5,
        ),
        bank(
            6,
            "ff7/data/battle/special/daionpa/onpa7.s",
            PAGE_LIGHTS,
            1,
            6,
        ),
        // HIKARI1..3 use packed palettes 0x7a88..0x7b08: rows 10..=12.
        bank(
            7,
            "ff7/data/battle/special/daionpa/hikari1.s",
            PAGE_LIGHTS,
            6,
            10,
        ),
        bank(
            8,
            "ff7/data/battle/special/daionpa/hikari2.s",
            PAGE_LIGHTS,
            6,
            11,
        ),
        bank(
            9,
            "ff7/data/battle/special/daionpa/hikari3.s",
            PAGE_LIGHTS,
            6,
            12,
        ),
        // BAKU1..3 use packed palettes 0x79c8..0x7a48: rows 7..=9.
        bank(
            10,
            "ff7/data/battle/special/daionpa/baku1.s",
            PAGE_BURSTS,
            16,
            7,
        ),
        bank(
            11,
            "ff7/data/battle/special/daionpa/baku2.s",
            PAGE_BURSTS,
            16,
            8,
        ),
        bank(
            12,
            "ff7/data/battle/special/daionpa/baku3.s",
            PAGE_BURSTS,
            16,
            9,
        ),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Defines the `ONPA` and `HIKARI` sprite texture page; the effect directory has no textures.
const PAGE_LIGHTS: &str = "ff7/data/battle/jam00.tex";
/// Defines the `BAKU` sprite texture page.
const PAGE_BURSTS: &str = "ff7/data/battle/jam01.tex";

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

/// Returns the palette row of sprite bank `bank`, as declared in [`DAIONPA`].
fn palette(bank: usize) -> u8 {
    match bank {
        0..=6 => bank as u8,
        7..=9 => bank as u8 + 3,
        _ => bank as u8 - 3,
    }
}

/// Returns the group count of sprite bank `bank`, as declared in [`DAIONPA`].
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

/// Identifies the first late sprite bank; banks `7..13` are `HIKARI1..3` and `BAKU1..3`.
const LATE_BANKS: usize = 7;

/// Identifies the saved source slot.
const SOURCE: usize = 0;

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
/// Action bindings must supply the acting actor's attachment selector 8.
#[derive(Clone)]
struct Daionpa {
    /// Native source point and wave base velocity, captured on age 0.
    flight: Option<(IVec3, IVec3)>,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Daionpa = Daionpa { flight: None };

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

/// Builds a wave that leaves the saved source point with native `velocity` in bank `bank`.
fn wave(velocity: IVec3, bank: usize) -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::saved(SOURCE).unshifted(),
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
                from: Vec4::ONE,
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

/// Builds the disc at the branch recipient's first attachment.
fn disc() -> EffectOperation {
    let samples: Arc<[MeshSample]> = (0..DISC_TICKS)
        .map(|age| MeshSample {
            transform: Transform {
                // Native Euler X -0x400 turns the flat disc to face the camera.
                rotation: Quat::from_rotation_x(-TAU / 4.0),
                // Native Q12 scale 0x800 + 600 * age.
                scale: Vec3::splat((2048.0 + 600.0 * f32::from(age)) / 4096.0),
                ..Transform::IDENTITY
            },
            display_mix: color::keep(color::inverse_level(i32::from(age) * 0x100)),
            ..MeshSample::IDENTITY
        })
        .collect();
    EffectOperation::Mesh(MeshRecipe {
        anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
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
            // Control 0x1000 - 0x100 * c keeps (255 - (control >> 4)) & 255 of 255, or none at 0x1000.
            let control = 0x1000 - 0x100 * counter;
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
                display_mix: color::keep(kept as f32 / 255.0),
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
/// tick to `0x1000`, then falls by `(0x1000 << 16) / 10` per tick. Stage fade
/// `f` weighs `min(f >> 4, 255) / 255`.
fn tint() -> Vec<f32> {
    // The fall starts 39 ticks after the rise: owner age 69 minus 30.
    let guard = 39;
    (0..=guard + FADE_TICKS)
        .map(|age| {
            let fade = if age < guard {
                (age.min(FADE_TICKS) * (0x1000_0000 / FADE_TICKS)) >> 16
            } else {
                (0x1000_0000 - (age - guard) * (0x1000_0000 / FADE_TICKS)) >> 16
            };
            // The fade stays in 0..=0x1000, so the narrowing keeps it.
            color::stage_weight(fade as i32)
        })
        .collect()
}

impl EffectBehavior for Daionpa {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            let source = context
                .source
                .as_ref()
                .and_then(|source| source.attachments.get(8).cloned().flatten())
                .context("DAIONPA requires the acting actor's attachment selector 8")?;
            let source = native(source);
            // The invocation placement is the target-mask center.
            let center = native(context.origin);
            // The original divides 16-bit words and truncates toward zero.
            self.flight = Some((source, (center - source) / 15));
            let mut root = context.branch(None, 0);
            root.start(EffectOperation::sound(SoundRecipe::at(
                0x118,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )))?;
            root.start(EffectOperation::CaptureAnchor {
                slot: AnchorSlot(SOURCE),
                anchor: EffectAnchor::source(PointSelection::Attachment(8)),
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
                    operations.push(wave(base + turn(x, y, heading), bank));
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
                    color: color::flat_rgb(IVec3::new(0, 0, 0x20)),
                },
                target: ArenaTarget::Modulate,
            })?;
            root.start(EffectOperation::sound(SoundRecipe::center(ARCH_SOUND)))?;
        }
        if age == 54 {
            for recipient in 0..context.recipients {
                context.branch(Some(recipient), 0).start(disc())?;
            }
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe::center(FLASH_SOUND)))?;
        }
        if (57..64).contains(&age) {
            for recipient in 0..context.recipients {
                let mut operations = Vec::with_capacity(2);
                for _ in 0..2 {
                    let offset = IVec3::new(
                        context.random.random_range(-600..600),
                        context.random.random_range(-600..600),
                        context.random.random_range(-600..600),
                    );
                    let bank = LATE_BANKS + context.random.random_range(0..6);
                    let (x, y) = planar(context, 60);
                    let heading = context.random.random_range(0..4096);
                    operations.push(late(offset, turn(x, y, heading), bank));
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
