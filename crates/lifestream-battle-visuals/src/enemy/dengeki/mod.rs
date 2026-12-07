//! Defines DENGEKI, an electric flash at the acting enemy and a bolt trail that ends in flashes and rings at each recipient.
//!
//! Bolt Ball and Thunderball play [`DENGEKI`](crate::enemy::dengeki::DENGEKI) (enemy effect
//! `0x73`). [`Dengeki`] starts the source flash, then starts a branch for every result recipient at
//! once on age 15.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Starts the source `ELEC_4` flash at attacker selector 8 and plays sound `0x13f` there. |
//! | 15 | Starts every recipient branch. |
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x50` at attacker selector 8. |
//! | 0..=7 | Starts a `GRAV_2` sprite at trail point `n + 1` on branch age `n`. |
//! | 8 | Starts the flash quad, two rings and the target `ELEC_4` flash at the recipient's selector 0 point, plays sound `0x4b` there and reveals the result. |
//!
//! The trail starts at the attacker's selector 8 point and steps by the native
//! difference to the recipient's selector 0 point divided by 8, truncated per
//! axis. The source flash, the flash quad, the rings and the target flash keep
//! their birth points and move toward the camera by the actor's extent.
//!
//! # Parts
//!
//! Raw gray `g` of 128 draws at `min(2 * g, 255) / 255`.
//!
//! | Part | Ticks | Q12 scale | Raw gray at age `a` | Image |
//! | --- | --- | --- | --- | --- |
//! | Source `ELEC_4` | 20 | `0x1000` | `trunc(128 * a / 5)` on 0..=4, 128 on 5..=14, `128 - trunc(128 * (a - 15) / 5)` on 15..=19 | group `a % 12` |
//! | `GRAV_2` | 5 | `0xd00` | 128 | group `a` |
//! | Flash quad | 40 | `0x3000 + trunc(-0x3000 * a / 40)` | `trunc(128 * a / 20)` on 0..=19, then 128 | [`data::FLASH`] |
//! | Ring quads | 25 | `0x600` | `trunc(128 * a / 5)` on 0..=4, 128 on 5..=19, `128 - trunc(128 * (a - 20) / 5)` on 20..=24 | [`data::RING`] |
//! | Target `ELEC_4` | 45 | `0x2000` | `trunc(128 * a / 5)` on 0..=4, 128 on 5..=39, `128 - trunc(128 * (a - 40) / 5)` on 40..=44 | group `a % 12` |
//!
//! Each ring draws 16 quads at the native points `(sin(256 * k) * 500 >>
//! 12, cos(256 * k) * 500 >> 12, 0)` for `k` in `0..16`, turned by native
//! Euler angles that start at `(0, 0, 0)` or `(0, 0x400, 0)` and add `(0x50,
//! 0x40, 0x50)` after each draw.
//!
//! `ELEC_4` groups 0..=3, 4..=7 and 8..=11 read the `GRAVIR00`, `GRAVIR01` and
//! `GRAVIR02` pages. The other parts read `GRAVIR03`.
//!
//! | Image | Packed palette | Palette row |
//! | --- | --- | --- |
//! | `ELEC_4` | `0x7888 >> 6 = 482` | 2 |
//! | Flash quad | `0x78c8 >> 6 = 483` | 3 |
//! | `GRAV_2` | `0x7908 >> 6 = 484` | 4 |
//! | Ring quads | `0x7948 >> 6 = 485` | 5 |

mod data;

use crate::native::{native, world_float};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorSlot, EffectAnchor, EffectOperation, ParticleDistribution, ParticleIntegrator,
        ParticleRecipe, PointSelection, RadialSample, SoundRecipe, SpriteAngle, SpriteAssetId,
        SpriteChoice, SpriteColor, SpritePlayback, SpriteRecipe, SpriteSample, SpriteScale,
        SpriteTrack, TrackPlane, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::Result;
use bevy::prelude::*;
use std::sync::Arc;

const SOURCE_FLASH_SOUND: u16 = 0x13f;
const TARGET_FLASH_SOUND: u16 = 0x4b;

/// Declares DENGEKI's sprite banks and its dispatch entry.
pub(crate) static DENGEKI: EffectScript = EffectScript {
    name: "dengeki",
    assets: &[
        EffectAsset::Sprite(SpriteSource {
            palette: 4,
            ..SpriteSource::new(
                TRAIL.0,
                "ff7/data/battle/special/dengeki/grav_2.s",
                SpriteTextures::Single(GRAVIR03),
                SpriteFrames::Range { start: 0, end: 5 },
                EffectBlend::Additive,
            )
        }),
        electric(SOURCE_ELEC.0, &ELEC_FRAMES_SOURCE),
        electric(TARGET_ELEC.0, &ELEC_FRAMES_TARGET),
        EffectAsset::Sprite(SpriteSource {
            palette: 3,
            ..SpriteSource::table(
                FLASH.0,
                &data::FLASH,
                SpriteTextures::Single(GRAVIR03),
                SpriteFrames::Range { start: 0, end: 1 },
                EffectBlend::Additive,
            )
        }),
        EffectAsset::Sprite(SpriteSource {
            palette: 5,
            ..SpriteSource::table(
                RING.0,
                &data::RING,
                SpriteTextures::Single(GRAVIR03),
                SpriteFrames::Range { start: 0, end: 1 },
                EffectBlend::Additive,
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Declares an `ELEC_4` bank that draws groups `frames`, one per tick.
const fn electric(asset: usize, frames: &'static [usize]) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource {
        palette: 2,
        ..SpriteSource::new(
            asset,
            "ff7/data/battle/special/dengeki/elec_4.s",
            SpriteTextures::Pages(&[
                (0x2c, "ff7/data/battle/special/dengeki/gravir00.tex"),
                (0x2d, "ff7/data/battle/special/dengeki/gravir01.tex"),
                (0x2e, "ff7/data/battle/special/dengeki/gravir02.tex"),
            ]),
            SpriteFrames::Indices(frames),
            EffectBlend::Additive,
        )
    })
}

/// Returns the `ELEC_4` groups `age % 12` for ages `0..N`.
const fn electric_frames<const N: usize>() -> [usize; N] {
    let mut frames = [0; N];
    let mut age = 0;
    while age < N {
        frames[age] = age % 12;
        age += 1;
    }
    frames
}

/// Lists the source `ELEC_4` groups of ages 0..=19.
static ELEC_FRAMES_SOURCE: [usize; SOURCE_ELEC_TICKS] = electric_frames();
/// Lists the target `ELEC_4` groups of ages 0..=44.
static ELEC_FRAMES_TARGET: [usize; TARGET_ELEC_TICKS] = electric_frames();

/// Defines the VFS path of the `GRAVIR03` page.
const GRAVIR03: &str = "ff7/data/battle/special/dengeki/gravir03.tex";

/// Selects the `GRAV_2` trail bank.
const TRAIL: SpriteAssetId = SpriteAssetId(0);
/// Selects the source `ELEC_4` bank.
const SOURCE_ELEC: SpriteAssetId = SpriteAssetId(1);
/// Selects the target `ELEC_4` bank.
const TARGET_ELEC: SpriteAssetId = SpriteAssetId(2);
/// Selects the flash quad bank.
const FLASH: SpriteAssetId = SpriteAssetId(3);
/// Selects the ring quad bank.
const RING: SpriteAssetId = SpriteAssetId(4);

/// Defines the source flash lifetime in battle frames.
const SOURCE_ELEC_TICKS: usize = 20;
/// Defines the target flash lifetime in battle frames.
const TARGET_ELEC_TICKS: usize = 45;
/// Defines the flash quad lifetime in battle frames.
const FLASH_TICKS: i32 = 40;
/// Defines the ring lifetime in battle frames.
const RING_TICKS: i32 = 25;

/// Defines the age that starts the recipient branches.
const BRANCH_AGE: u32 = 15;
/// Defines the branch age that starts the recipient parts.
const IMPACT_AGE: u32 = 8;

/// Identifies the saved source flash point.
const SOURCE_POINT: usize = 0;
/// Identifies a branch's saved recipient point.
const TARGET_POINT: usize = 1;

/// Plays the source flash, the trails and the recipient flashes and rings.
#[derive(Clone)]
struct Dengeki {
    /// Native trail step of each recipient branch in Bevy world units, saved on branch age 0.
    steps: Vec<Option<Vec3>>,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Dengeki = Dengeki { steps: Vec::new() };

/// Converts a raw gray to an opaque display color through [`color::modulation`].
fn gray(raw: i32) -> Vec4 {
    let value = color::modulation(raw);
    Vec4::new(value, value, value, 1.0)
}

/// Returns the raw gray of an envelope that rises over 5 ticks, holds until `fade` and falls over 5 ticks.
fn envelope(age: i32, fade: i32) -> i32 {
    if age < 5 {
        age * 128 / 5
    } else if age < fade {
        128
    } else {
        128 + (age - fade) * -128 / 5
    }
}

/// Builds an `ELEC_4` flash of `asset` at `anchor` with `ticks` ages, Q12 scale `scale` and its envelope falling from `fade`.
fn electric_flash(
    anchor: EffectAnchor,
    asset: SpriteAssetId,
    ticks: usize,
    scale: f32,
    fade: i32,
) -> EffectOperation {
    let colors: Vec<Vec4> = (0..ticks as i32)
        .map(|age| gray(envelope(age, fade)))
        .collect();
    EffectOperation::Sprite(SpriteRecipe {
        anchor,
        assets: SpriteChoice::Fixed(asset),
        palettes: SpriteChoice::Fixed(2),
        scale: SpriteScale::uniform(scale),
        color: SpriteColor::Track(Arc::from(colors)),
        ..SpriteRecipe::DEFAULT
    })
}

/// Builds the flash quad at the saved recipient point.
fn flash() -> EffectOperation {
    let samples: Vec<SpriteSample> = (0..FLASH_TICKS)
        .map(|age| SpriteSample {
            offset: Vec2::ZERO,
            // Q12 scale 0x3000 + trunc(-0x3000 * age / 40), over 0x1000.
            scale: Vec2::splat(Q12(0x3000 + age * -0x3000 / FLASH_TICKS).to_f32()),
            roll: 0.0,
            radial: RadialSample::Offset { distance: 0.0 },
        })
        .collect();
    let colors: Vec<Vec4> = (0..FLASH_TICKS)
        .map(|age| gray(if age < 20 { age * 128 / 20 } else { 128 }))
        .collect();
    EffectOperation::Sprite(SpriteRecipe {
        anchor: EffectAnchor::saved(TARGET_POINT),
        assets: SpriteChoice::Fixed(FLASH),
        palettes: SpriteChoice::Fixed(3),
        playback: SpritePlayback::Hold {
            frame: SpriteChoice::Fixed(0),
            ticks: FLASH_TICKS as u16,
        },
        color: SpriteColor::Track(Arc::from(colors)),
        track: Some(Arc::new(SpriteTrack {
            plane: TrackPlane::Camera,
            samples: samples.into(),
            orientation: SpriteAngle::Fixed { angle: 0.0 },
        })),
        ..SpriteRecipe::DEFAULT
    })
}

/// Builds the 16 quads of a ring whose native Y angle starts at `yaw`.
///
/// Each quad follows its turned circle point from the saved recipient point,
/// in Bevy world axes.
fn ring(yaw: i32) -> Vec<EffectOperation> {
    let colors: Arc<[Vec4]> = (0..RING_TICKS).map(|age| gray(envelope(age, 20))).collect();
    (0..16)
        .map(|k| {
            let angle = 256 * k;
            let point = IVec3::new(
                Trig::F32Trunc.sin(Angle(angle)).mul(500),
                Trig::F32Trunc.cos(Angle(angle)).mul(500),
                0,
            );
            // Native (x, y, z) converts to Bevy (x, -y, -z) at 0.01.
            let local = Vec3::new(point.x as f32, -(point.y as f32), 0.0) * BATTLE_SCALE;
            let path: Vec<Vec3> = (0..RING_TICKS)
                .map(|age| euler_yxz(IVec3::new(0x50 * age, yaw + 0x40 * age, 0x50 * age)) * local)
                .collect();
            let start = path.first().cloned().unwrap_or(Vec3::ZERO);
            EffectOperation::ParticleBurst(ParticleRecipe {
                sprite: SpriteRecipe {
                    anchor: EffectAnchor::saved(TARGET_POINT),
                    assets: SpriteChoice::Fixed(RING),
                    palettes: SpriteChoice::Fixed(5),
                    playback: SpritePlayback::Hold {
                        frame: SpriteChoice::Fixed(0),
                        ticks: RING_TICKS as u16,
                    },
                    // Native Q12 scale 0x600 is 0.375.
                    scale: SpriteScale::uniform(0.375),
                    color: SpriteColor::Track(colors.clone()),
                    ..SpriteRecipe::DEFAULT
                },
                count: 1,
                distribution: ParticleDistribution::Independent {
                    position: VectorSpread::Fixed { value: start },
                    velocity: VectorSpread::Fixed { value: Vec3::ZERO },
                },
                integrator: ParticleIntegrator::Path(Arc::from(path)),
                ..ParticleRecipe::DEFAULT
            })
        })
        .collect()
}

/// Builds the `GRAV_2` trail sprite at Bevy offset `offset` from the source point.
fn trail(offset: Vec3) -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::source(PointSelection::Attachment(8)).unshifted(),
            assets: SpriteChoice::Fixed(TRAIL),
            palettes: SpriteChoice::Fixed(4),
            // Native Q12 scale 0xd00 is 0.8125.
            scale: SpriteScale::uniform(0.8125),
            ..SpriteRecipe::DEFAULT
        },
        count: 1,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: offset },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    })
}

impl EffectBehavior for Dengeki {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let now = context.age;
        if now == 0 {
            let source = EffectAnchor::source(PointSelection::Attachment(8));
            let mut root = context.branch(None, 0);
            root.start(EffectOperation::CaptureAnchor {
                slot: AnchorSlot(SOURCE_POINT),
                anchor: source.clone(),
            })?;
            // Native Q12 scale 0x1000 is 1.0.
            root.start(electric_flash(
                EffectAnchor::saved(SOURCE_POINT),
                SOURCE_ELEC,
                SOURCE_ELEC_TICKS,
                1.0,
                15,
            ))?;
            root.start(EffectOperation::sound(SoundRecipe::at(
                SOURCE_FLASH_SOUND,
                source,
            )))?;
        }
        let Some(age) = now.checked_sub(BRANCH_AGE) else {
            return Ok(Flow::Running);
        };
        if age == 0 {
            let source = context
                .source
                .as_ref()
                .and_then(|source| source.attachments.get(8).cloned().flatten());
            self.steps = (0..context.recipients)
                .map(|recipient| {
                    let target = context
                        .recipient_points
                        .get(recipient)
                        .and_then(|point| point.as_ref())
                        .map(|point| point.position);
                    source.zip(target).map(|(source, target)| {
                        let step = (native(target) - native(source)) / 8;
                        world_float(step)
                    })
                })
                .collect();
        }
        for recipient in 0..context.recipients {
            let step = self.steps.get(recipient).cloned().flatten();
            let mut branch = context.branch(Some(recipient), 0);
            if age == 0 {
                branch.start(EffectOperation::sound(SoundRecipe::at(
                    0x50,
                    EffectAnchor::source(PointSelection::Attachment(8)),
                )))?;
            }
            if age < IMPACT_AGE {
                if let Some(step) = step {
                    branch.start(trail(step * (age + 1) as f32))?;
                }
            }
            if age == IMPACT_AGE {
                let target = EffectAnchor::recipient(PointSelection::Attachment(0));
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(TARGET_POINT),
                    anchor: target.clone(),
                })?;
                branch.start(flash())?;
                branch.start_all(ring(0).into_iter().chain(ring(0x400)))?;
                // Native Q12 scale 0x2000 is 2.0.
                branch.start(electric_flash(
                    EffectAnchor::saved(TARGET_POINT),
                    TARGET_ELEC,
                    TARGET_ELEC_TICKS,
                    2.0,
                    40,
                ))?;
                branch.start(EffectOperation::sound(SoundRecipe::at(
                    TARGET_FLASH_SOUND,
                    target,
                )))?;
                branch.start(EffectOperation::RevealRecipient)?;
            }
        }
        Ok(Flow::until(
            age + 1 >= IMPACT_AGE + TARGET_ELEC_TICKS as u32,
        ))
    }
}
