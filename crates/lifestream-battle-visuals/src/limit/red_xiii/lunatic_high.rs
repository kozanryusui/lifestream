//! Defines Lunatic High's power columns, rising smoke and arena tint.
//!
//! [`LunaticHigh`] runs a branch for each result recipient, all starting
//! together, and an invocation-wide arena and sound timeline.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x182` at the recipients and modulates the arena by raw RGB `(72, 64, 0)`. |
//! | 1 | Starts the `POWER_1` and `POWER_2` columns on the ground below each recipient's attachment point. |
//! | 1..=19 | Births five `SMOKE_1` particles around each recipient on each frame. |
//! | 35 | Reveals every result. |
//! | 40 | Clears the arena tint and stops sound `0x182`, which repeats its loop region until then. |
//! | 41 | Ends the effect. |
//!
//! # Columns
//!
//! Both columns draw for 31 frames without rotation. Their brightness rises by
//! raw `16` per frame from zero to `128` over eight frames, holds and falls by
//! `16` per frame from age 22. The Q12 scales are
//! `(extent + 300) * 0x2000 / 750` and `(extent + 300) * 0x2000 / 350` for the
//! recipient's native extent. Odd ages draw the texture at U offset `0.5`; each
//! age is a one-frame clip, so the offset does not interpolate.
//!
//! # Smoke
//!
//! A particle starts on the ground at a random angle and radius
//! `2 * (extent + 300) / 3 + 0..=99` native units. It moves outward at `90..=179`
//! and upward at `20..=29` native units per frame. Each frame removes `1/8` of
//! its horizontal speed. It first draws on the frame after its birth and
//! shows the sixteen `SMOKE_1` groups once at Q12 scale
//! `(0xe00..=0x18ff) * 0xdc0 >> 12`.
//!
//! # Arena tint
//!
//! The stage fade rises by `0x100` per frame to `0x800`, holds from age 8 and
//! falls by `0x100` per frame from age 32. The arena multiplies by white mixed
//! toward the stage color by `(fade >> 4) / 0xff`.
//!
//! Native `(x, y, z)` converts to Bevy `(x, -y, -z) * 0.01`; native units per
//! battle frame convert to particle velocity by `0.01 * 30`.

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::recipe::StageRamp;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId,
        MeshRecipe, MeshSample, ParticleDistribution, ParticleIntegrator, ParticleRecipe,
        PointSelection, RadialBurst, SoundPlacement, SoundRecipe, SoundVoice, SpriteAssetId,
        SpriteChoice, SpriteRecipe, SpriteScale,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_battle::authoring::{color, BATTLE_RATE};
use lifestream_fixed::Q12;

use anyhow::Result;
use bevy::prelude::*;
use lifestream_types::SoundChannel;
use std::{borrow::Cow, sync::Arc};

/// Declares the smoke bank, both column meshes and the dispatch entry.
pub(crate) static LUNATIC_HIGH: EffectScript = EffectScript {
    name: "lunatic-high",
    assets: &[
        EffectAsset::Sprite(SpriteSource::new(
            0,
            "ff7/data/battle/limit2/lunatic/smoke_1.s",
            SpriteTextures::Single("ff7/data/battle/limit2/lunatic/smoke_1.tex"),
            SpriteFrames::Range { start: 0, end: 16 },
            EffectBlend::Additive,
        )),
        // The native descriptor multipliers 50 and 25 precede world-unit conversion.
        EffectAsset::Mesh(MeshSource {
            scale: 50.0,
            ..MeshSource::new(
                1,
                "ff7/data/battle/limit2/lunatic/power_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                2,
                "ff7/data/battle/power_2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&LUNATIC_HIGH_START),
};

/// Raises the columns and smoke at each recipient and tints the arena.
#[derive(Clone)]
struct LunaticHigh {
    /// Smoke bursts born on the current frame with their recipient branch, started on the next frame.
    smoke: Vec<(usize, EffectOperation)>,
}

/// Supplies the state cloned at each Lunatic High invocation.
static LUNATIC_HIGH_START: LunaticHigh = LunaticHigh { smoke: Vec::new() };

/// Starts every recipient branch on the same tick.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(0);

/// Defines the branch age that starts the columns and the smoke.
const COLUMN_AGE: u32 = 1;

/// Defines the column lifetime in battle frames.
const COLUMN_TICKS: u32 = 31;

/// Defines the number of smoke birth frames.
const SMOKE_TICKS: u32 = 19;

/// Defines the smoke births on each birth frame.
const SMOKE_COUNT: u16 = 5;

/// Defines the age that reveals every result.
const REVEAL_AGE: u32 = 35;

/// Defines the age that clears the arena tint.
const CLEAR_AGE: u32 = 40;

/// Defines the age that ends the effect.
const RETURN_AGE: u32 = 41;

/// Defines the stage color: raw RGB `(72, 64, 0)`.
const TINT: Vec3 = color::flat_rgb(IVec3::new(72, 64, 0));

/// Raises the tint to Q12 `0x800` in eight frames, holds and lowers it from age 32 by `0x100` per frame.
const TINT_RAMP: StageRamp = StageRamp {
    delay: 0,
    rise_step: 0x100 << 16,
    rise_frames: 8,
    hold: 0x800,
    fall_age: 32,
    fall_from: 0x800 << 16,
    fall_step: 0x100 << 16,
};

/// Returns the column sample at column age `age` for a Q12 `scale`.
///
/// Odd ages draw the texture at U offset `0.5` (UV byte `128 / 256`), even ages at zero.
fn column(scale: i32, age: u32) -> MeshSample {
    let brightness = match age {
        0..8 => age * 16,
        8..22 => 128,
        _ => 128 - (age - 22) * 16,
    };
    MeshSample {
        // Raw brightness 0x80 keeps the source colors; lower values mix toward black.
        display_mix: color::keep(color::modulation(brightness as i32)),
        texture_offset: Vec2::new((age & 1) as f32 * 0.5, 0.0),
        ..MeshSample::scaled(Q12(scale).to_f32())
    }
}

impl EffectBehavior for LunaticHigh {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            let mut effect = context.branch(None, 0);
            effect.start(EffectOperation::Sound {
                voice: SoundVoice::Loop,
                recipe: SoundRecipe {
                    sound: 0x182,
                    placement: SoundPlacement::Recipients,
                },
            })?;
            effect.start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned((0..=CLEAR_AGE).map(|age| TINT_RAMP.weight(age)).collect()),
                    color: TINT,
                },
                target: ArenaTarget::Modulate,
            })?;
        }
        // Native sizes are the recipients' world extents times 100.
        let extents: Vec<i32> = context
            .recipient_points
            .iter()
            .map(|point| {
                point
                    .as_ref()
                    .map_or(0, |point| (point.extent / BATTLE_SCALE).round() as i32)
            })
            .collect();
        // Smoke born on the previous frame draws from this frame on.
        for (recipient, operation) in self.smoke.drain(..) {
            context.branch(Some(recipient), 0).start(operation)?;
        }
        for (recipient, branch_age) in context.recipient_ages(&SPACING)? {
            let ground = EffectAnchor::recipient(PointSelection::Attachment(0)).ground();
            let mut branch = context.branch(Some(recipient), 0);
            // A one-frame clip per age keeps each age's U offset without interpolation.
            if let Some(local @ 0..COLUMN_TICKS) = branch_age.checked_sub(COLUMN_AGE) {
                // The captured size is the recipient's native extent plus 300; the Q12
                // scales are (size << 13) / 750 and (size << 13) / 350.
                let size = extents.get(recipient).cloned().unwrap_or(0) + 300;
                for (mesh, divisor) in [(1, 750), (2, 350)] {
                    branch.start(EffectOperation::Mesh(MeshRecipe {
                        mesh: MeshAssetId(mesh),
                        anchor: ground.clone(),
                        animation: MeshAnimation::Samples(Arc::from([column(
                            (size << 13) / divisor,
                            local,
                        )])),
                        ..MeshRecipe::DEFAULT
                    }))?;
                }
            }
            if (COLUMN_AGE..COLUMN_AGE + SMOKE_TICKS).contains(&branch_age) {
                self.smoke.push((
                    recipient,
                    EffectOperation::ParticleBurst(ParticleRecipe {
                        sprite: SpriteRecipe {
                            assets: SpriteChoice::Fixed(SpriteAssetId(0)),
                            anchor: ground,
                            // 0xe00 * 0xdc0 >> 12 = 0xc08 and 0x18ff * 0xdc0 >> 12 = 0x157b.
                            scale: SpriteScale::UniformRange {
                                min: Q12(0xc08).to_f32(),
                                max: Q12(0x157b).to_f32(),
                            },
                            ..SpriteRecipe::DEFAULT
                        },
                        count: SMOKE_COUNT,
                        // Radius 2 * (extent + 300) / 3 + 0..=99 is 200..=299 native units
                        // plus two thirds of the extent.
                        distribution: ParticleDistribution::Radial(RadialBurst {
                            radius: Vec2::new(200.0, 299.0) * BATTLE_SCALE,
                            height: Vec2::ZERO,
                            extent: 2.0 / 3.0,
                            speed: Vec2::new(90.0, 179.0) * BATTLE_SCALE * BATTLE_RATE,
                            // Native Y velocity -20..=-29 points upward.
                            vertical: Vec2::new(20.0, 29.0) * BATTLE_SCALE * BATTLE_RATE,
                        }),
                        // Each frame removes v >> 3 from the horizontal speed only.
                        velocity_scale: Vec3::new(7.0 / 8.0, 1.0, 7.0 / 8.0),
                        integrator: ParticleIntegrator::PositionFirst,
                        ..ParticleRecipe::DEFAULT
                    }),
                ));
            }
        }
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        // Sound zero on channel 1 stops the looping 0x182 when the owner clears the tint.
        if age == CLEAR_AGE {
            context
                .branch(None, 0)
                .start(EffectOperation::StopSound(SoundChannel::Channel1))?;
        }
        Ok(Flow::until(age >= RETURN_AGE))
    }
}
