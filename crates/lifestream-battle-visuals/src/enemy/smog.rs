//! Defines SMOG's smoke shot: travelling smoke puffs, waving smoke strips and electric hits.
//!
//! Smoke Bullet plays [`SMOG`](crate::enemy::smog::SMOG). [`Smog`] runs a branch for each result
//! recipient, starting four ticks apart.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Starts six `SMOKE` puffs that travel toward the recipient for eight ticks. |
//! | 8 | Starts a `HIT1` sprite, four `BAKU1` sprites and twelve smoke strips for 20 ticks at the recipient. |
//! | 9..=27 | Starts a `JO_C01` spark and a random `ELEHIT1..4` sprite each tick near the recipient. |
//! | 25 | Reveals the recipient's result. |
//! | 30 | Ends the branch; the root returns after the last branch ends. |
//!
//! The root plays sound `0x8a` at the acting actor on age 0.
//!
//! # Puffs
//!
//! With `S` the acting actor's attachment 9 and `T` the recipient's
//! attachment 0, both saved on branch age 0, puff `i` in `0..6` starts at
//! `S + (6 - i) * D`, where `D` is native `(0, 0, 300)` in the direction
//! basis of `T - S`. It draws `SMOKE` group 0, then moves by `trunc((T - S) / 14)`, for eight ticks. Its Q12
//! scale is `raw * 6 >> 2` for `raw` in
//! `0x1000, 0x1800, 0x1400, 0x1100, 0x980, 0x600`; its raw gray is
//! `128 - 4 a`.
//!
//! # Strips
//!
//! A strip starts at `T` with native velocity `(0, 0, 200)` turned by random
//! X and Y angles. It draws, then moves by its velocity, and the velocity
//! loses `trunc(v / 8)` per axis. The strip faces the camera at Q12 scale
//! `0x1800`. It is a textured band of eight quads, 1024 native units square,
//! over the whole `KEMU1` page. Row boundary `r` (0 at the top) shifts along
//! X by `8 * ((sin(phase + 800 * r) * 8) >> 12)` native units with Q12 angles;
//! the phase starts at 0 and rises by `0x100` per tick. The raw gray
//! `120 - 6 a` doubles below 128, so it displays as `(240 - 12 a) / 255`.
//!
//! # Hit sprites
//!
//! | Sprite | Q12 scale | Native offset per axis |
//! | --- | --- | --- |
//! | `HIT1` | `0x2000` | `[-300, 299]` |
//! | `BAKU1` | `0x1000` | `[-600, 599]` |
//! | `JO_C01`, `ELEHIT1..4` | `0x2000` | `[-500, 499]` |
//!
//! Each starts at `T` plus independent offsets in its range and plays its
//! groups once. `JO_C01` has no texture of its own and samples
//! the stage page `seffect3`.
//!
//! # Palettes
//!
//! The packed palette rows of `BAKU1` (`0x7888`), `HIT1` (`0x78c8`),
//! `ELEHIT` (`0x7848`) and the strip (`0x78c8`) lie past the palettes of
//! their textures, which selects row 0.

use crate::native::{native, world, wrap};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::{palette_row, EffectBlend};

use lifestream_battle::authoring::{
    asset::{
        EffectAsset, QuadSource, QuadWave, SpriteFrames, SpriteSource, SpriteTextures,
        TextureSource,
    },
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorSlot, AnchorSource, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId,
        MeshMotion, MeshRecipe, MeshSample, MeshTexture, ParticleDistribution, ParticleIntegrator,
        ParticleRecipe, PointSelection, SoundRecipe, SpriteAssetId, SpriteChoice, SpriteColor,
        SpritePlayback, SpriteRecipe, SpriteScale, TextureAssetId, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    wave::StripWave,
    BATTLE_SCALE,
};
use lifestream_render::model::ModelDepth;

use super::super::direction_basis;
use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;

/// Declares SMOG's sprite banks, strip quad and texture, and its dispatch entry.
pub(crate) static SMOG: EffectScript = EffectScript {
    name: "smog",
    assets: &[
        bank(
            PUFF,
            "ff7/data/battle/special/smog/smoke.s",
            "ff7/data/battle/special/smog/smoke.tex",
            0,
            1,
        ),
        bank(
            BAKU,
            "ff7/data/battle/special/smog/baku1.s",
            "ff7/data/battle/special/smog/baku1.tex",
            0,
            16,
        ),
        // The bundle names `SMOG03` and `ELEHIT`, which only the battle root holds.
        bank(
            HIT,
            "ff7/data/battle/special/smog/hit1.s",
            "ff7/data/battle/smog03.tex",
            0,
            5,
        ),
        bank(
            SpriteAssetId(ELEHIT[0]),
            "ff7/data/battle/special/smog/elehit1.s",
            ELEHIT_TEXTURE,
            0,
            12,
        ),
        bank(
            SpriteAssetId(ELEHIT[1]),
            "ff7/data/battle/special/smog/elehit2.s",
            ELEHIT_TEXTURE,
            0,
            12,
        ),
        bank(
            SpriteAssetId(ELEHIT[2]),
            "ff7/data/battle/special/smog/elehit3.s",
            ELEHIT_TEXTURE,
            0,
            12,
        ),
        bank(
            SpriteAssetId(ELEHIT[3]),
            "ff7/data/battle/special/smog/elehit4.s",
            ELEHIT_TEXTURE,
            0,
            12,
        ),
        bank(
            SPARK,
            "ff7/data/battle/special/smog/jo_c01.s",
            "ff7/data/battle/seffect3.tex",
            SPARK_PALETTE,
            8,
        ),
        // The band spans 1024 native units in X and Y, in mesh-local Bevy units at the battle scale.
        EffectAsset::Quad(QuadSource {
            asset: STRIP,
            size: Vec2::splat(1024.0 * BATTLE_SCALE),
            uv: Rect {
                min: Vec2::ZERO,
                max: Vec2::ONE,
            },
            cells: UVec2::new(1, 8),
            // Weight one shifts a boundary by up to 64 native units in steps of 8;
            // the phase rises by 800 Q12 turns per boundary.
            wave: Some(QuadWave::Strip(StripWave {
                amplitude: 64.0 * BATTLE_SCALE,
                step: 800.0 * Angle::RADIANS_PER_UNIT,
                quantum: 8.0 * BATTLE_SCALE,
                bias: 0.0,
            })),
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
        }),
        EffectAsset::Texture(TextureSource {
            asset: STRIP_TEXTURE,
            texture: "ff7/data/battle/special/smog/kemu1.tex",
            palette: 0,
        }),
    ],
    entries: &EffectScriptEntry::start(&Smog),
};

/// Declares a sprite bank with its palette row and group count.
const fn bank(
    asset: SpriteAssetId,
    table: &'static str,
    texture: &'static str,
    palette: u8,
    frames: usize,
) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource {
        palette,
        ..SpriteSource::new(
            asset.0,
            table,
            SpriteTextures::Single(texture),
            SpriteFrames::Range {
                start: 0,
                end: frames,
            },
            EffectBlend::Additive,
        )
    })
}

/// Identifies the `SMOKE` puff bank.
const PUFF: SpriteAssetId = SpriteAssetId(0);
/// Identifies the `BAKU1` bank.
const BAKU: SpriteAssetId = SpriteAssetId(1);
/// Identifies the `HIT1` bank.
const HIT: SpriteAssetId = SpriteAssetId(2);
/// Lists the bank identities of `ELEHIT1..4`.
const ELEHIT: [usize; 4] = [3, 4, 5, 6];
/// Names the `ELEHIT` page.
const ELEHIT_TEXTURE: &str = "ff7/data/battle/elehit.tex";
/// Identifies the `JO_C01` spark bank.
const SPARK: SpriteAssetId = SpriteAssetId(7);
/// Selects the spark palette row of the stage page.
const SPARK_PALETTE: u8 = palette_row(0x7e07);
/// Identifies the strip quad.
const STRIP: MeshAssetId = MeshAssetId(0);
/// Identifies the strip texture.
const STRIP_TEXTURE: TextureAssetId = TextureAssetId(0);

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);

/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 30;

/// Lists the raw puff scales; the drawn Q12 scale is `raw * 6 >> 2`.
const PUFF_SCALES: [i32; 6] = [0x1000, 0x1800, 0x1400, 0x1100, 0x980, 0x600];

/// Defines the puff duration in battle frames.
const PUFF_TICKS: i32 = 8;

/// Defines the strip duration in battle frames.
const STRIP_TICKS: i32 = 20;

/// Defines the number of strips of a branch.
const STRIPS: usize = 12;

/// Identifies the recipient point that a branch saves on its age 0; strip paths use slots `0..12`.
const TARGET_SLOT: AnchorSlot = AnchorSlot(12);

/// Plays recipient-spaced smoke shots.
///
/// Action bindings must supply the acting actor's attachment 9 and each
/// recipient's attachment 0.
#[derive(Clone, Copy)]
struct Smog;

impl EffectBehavior for Smog {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe::at(
                    0x8a,
                    EffectAnchor::source(PointSelection::Placement),
                )))?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let mut operations = Vec::new();
            match age {
                0 => {
                    // Later hits and strips use the recipient point of this tick.
                    operations.push(EffectOperation::CaptureAnchor {
                        slot: TARGET_SLOT,
                        anchor: EffectAnchor::recipient(PointSelection::Attachment(0)).unshifted(),
                    });
                    operations.extend(puffs(context, recipient)?);
                }
                8 => {
                    operations.push(hit(HIT, 0, 2.0, 300.0, 1));
                    operations.push(hit(BAKU, 0, 1.0, 600.0, 4));
                    for strip in 0..STRIPS {
                        operations.extend(smoke_strip(context, strip));
                    }
                }
                9..=27 => {
                    operations.push(hit(SPARK, SPARK_PALETTE, 2.0, 500.0, 1));
                    let choice = context.random.random_range(0..ELEHIT.len());
                    operations.push(hit(SpriteAssetId(ELEHIT[choice]), 0, 2.0, 500.0, 1));
                }
                _ => {}
            }
            if age == 25 {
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

/// Builds the six travelling puffs of a branch.
fn puffs(context: &EffectContext, recipient: usize) -> Result<Vec<EffectOperation>> {
    let source = native(
        context
            .source
            .as_ref()
            .and_then(|source| source.attachments[9])
            .context("smog requires the acting actor's attachment 9")?,
    );
    let target = native(
        context
            .recipient_points
            .get(recipient)
            .cloned()
            .flatten()
            .and_then(|target| target.attachments[0])
            .context("smog requires the recipient's attachment 0")?,
    );
    let difference = target - source;
    let basis = direction_basis(difference.as_vec3())
        .context("smog requires a non-vertical source-to-recipient direction")?;
    // The basis Z column is the unit direction; native (0, 0, 300) turns onto it.
    let offset = (basis.z_axis * 300.0).trunc().as_ivec3();
    let step = difference / 14;
    Ok(PUFF_SCALES
        .iter()
        .zip(0..)
        .map(|(raw, index): (&i32, i32)| {
            let start = wrap(source + offset * (6 - index));
            let colors: Vec<Vec4> = (0..PUFF_TICKS)
                .map(|age| {
                    let gray = color::modulation(128 - 4 * age);
                    Vec4::new(gray, gray, gray, 1.0)
                })
                .collect();
            EffectOperation::ParticleBurst(ParticleRecipe {
                sprite: SpriteRecipe {
                    anchor: EffectAnchor::source(PointSelection::Attachment(9)).unshifted(),
                    assets: SpriteChoice::Fixed(PUFF),
                    playback: SpritePlayback::Hold {
                        frame: SpriteChoice::Fixed(0),
                        ticks: PUFF_TICKS as u16,
                    },
                    color: SpriteColor::Track(colors.into()),
                    scale: SpriteScale::uniform(Q12((raw * 6) >> 2).to_f32()),
                    ..SpriteRecipe::DEFAULT
                },
                distribution: ParticleDistribution::Independent {
                    position: VectorSpread::Fixed {
                        value: world(start - source),
                    },
                    velocity: VectorSpread::Fixed { value: Vec3::ZERO },
                },
                integrator: ParticleIntegrator::AnchorPath(
                    (0..PUFF_TICKS).map(|age| world(step * age)).collect(),
                ),
                ..ParticleRecipe::DEFAULT
            })
        })
        .collect())
}

/// Builds the path capture and the mesh of strip `index` at the recipient.
fn smoke_strip(context: &mut EffectContext, index: usize) -> [EffectOperation; 2] {
    let pitch = context.random.random_range(0..0x1000) as f32 * Angle::RADIANS_PER_UNIT;
    let yaw = context.random.random_range(0..0x1000) as f32 * Angle::RADIANS_PER_UNIT;
    // Native (0, 0, 200) turned by Euler X then Y.
    let mut velocity = IVec3::new(
        (200.0 * pitch.cos() * yaw.sin()) as i32,
        (-200.0 * pitch.sin()) as i32,
        (200.0 * pitch.cos() * yaw.cos()) as i32,
    );
    let mut position = IVec3::ZERO;
    let mut offsets = Vec::with_capacity(STRIP_TICKS as usize);
    for _ in 0..STRIP_TICKS {
        offsets.push(world(position));
        position = wrap(position + velocity);
        velocity = wrap(velocity - velocity / 8);
    }
    let slot = AnchorSlot(index);
    let samples: Vec<MeshSample> = (0..STRIP_TICKS)
        .map(|age| MeshSample {
            transform: Transform {
                // Native Q12 scale 0x1800 is 1.5.
                scale: Vec3::splat(1.5),
                ..Transform::IDENTITY
            },
            display_mix: color::keep(color::modulation(120 - 6 * age)),
            shape: 1.0,
            phase: Angle(0x100 * age).radians(),
            ..MeshSample::IDENTITY
        })
        .collect();
    [
        EffectOperation::CapturePath {
            slot,
            origin: EffectAnchor::saved(TARGET_SLOT.0),
            offsets: offsets.into(),
        },
        EffectOperation::Mesh(MeshRecipe {
            mesh: STRIP,
            texture: MeshTexture::Image(STRIP_TEXTURE),
            anchor: EffectAnchor {
                source: AnchorSource::Path(slot),
                ..EffectAnchor::default()
            },
            motion: Some(MeshMotion::Camera),
            animation: MeshAnimation::Samples(samples.into()),
            ..MeshRecipe::DEFAULT
        }),
    ]
}

/// Builds `count` sprites of `asset` near the recipient within `[-spread, spread)` native units per axis.
fn hit(asset: SpriteAssetId, palette: u8, scale: f32, spread: f32, count: u16) -> EffectOperation {
    // Native offsets become world units at 0.01, with Y and Z negated.
    let reach = spread * BATTLE_SCALE;
    let near = (spread - 1.0) * BATTLE_SCALE;
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::saved(TARGET_SLOT.0),
            assets: SpriteChoice::Fixed(asset),
            palettes: SpriteChoice::Fixed(palette),
            scale: SpriteScale::uniform(scale),
            ..SpriteRecipe::DEFAULT
        },
        count,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::BoxRange {
                min: Vec3::new(-reach, -near, -near),
                max: Vec3::new(near, reach, reach),
            },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    })
}
