//! Defines MISAIRU's missile from the acting enemy to each recipient.
//!
//! Rocket Launcher and Fire Roulette play this effect. [`Misairu`] runs a
//! branch for each result recipient, starting four ticks apart. Each branch
//! launches a missile with exhaust and smoke, which [`super::renmisa::missile`]
//! draws, and bursts explosions at the recipient.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Saves the source and recipient points; launches the missile. |
//! | 6..=19 | The missile leaves alternating smoke groups. |
//! | 20 | Reveals the recipient's result. |
//! | 21..=23 | Spawns two explosion sprites near the recipient each tick. |
//! | 40 | Ends the branch; the root returns after the last branch ends. |

use super::renmisa::{launcher, missile, spark_offsets, MissileBanks, MissileFlight};
use lifestream_battle::authoring::color;

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorSlot, EffectAnchor, EffectOperation, ParticleDistribution, ParticleRecipe,
        PointSelection, SpriteAssetId, SpriteChoice, SpriteColor, SpriteRecipe, SpriteScale,
        VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::Result;
use bevy::prelude::*;

/// Declares MISAIRU's missile mesh, sprite banks and its dispatch entry.
///
/// Palette rows are each table's packed palette `>> 6` minus the texture's
/// palette origin 480.
pub(crate) static MISAIRU: EffectScript = EffectScript {
    name: "misairu",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 25 precedes world-unit conversion.
            scale: 25.0,
            ..MeshSource::new(
                0,
                "ff7/data/battle/special/misairu/misairu.rsd",
                MeshBlend::Fixed(EffectBlend::Opaque),
            )
        }),
        // Packed palette rows 481 give row 1.
        EffectAsset::Sprite(SpriteSource {
            palette: BANKS.exhaust,
            ..SpriteSource::new(
                0,
                "ff7/data/battle/special/misairu/hunsya.s",
                SpriteTextures::Single("ff7/data/battle/missil00.tex"),
                SpriteFrames::Range { start: 0, end: 3 },
                EffectBlend::Additive,
            )
        }),
        // Packed palette rows 486 give row 6.
        EffectAsset::Sprite(SpriteSource {
            palette: BANKS.smoke,
            ..SpriteSource::new(
                1,
                "ff7/data/battle/special/misairu/kemu1.s",
                SpriteTextures::Single("ff7/data/battle/missil00.tex"),
                SpriteFrames::Range { start: 0, end: 6 },
                EffectBlend::Additive,
            )
        }),
        // Packed palette rows 489 give row 9.
        EffectAsset::Sprite(SpriteSource {
            palette: EXPLOSION_PALETTE,
            ..SpriteSource::new(
                EXPLOSION.0,
                "ff7/data/battle/special/misairu/baku1.s",
                SpriteTextures::Single("ff7/data/battle/missil02.tex"),
                SpriteFrames::Range { start: 0, end: 16 },
                EffectBlend::Additive,
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Plays recipient-spaced missiles, explosions and result reveals.
#[derive(Clone)]
struct Misairu {
    /// Missile paths of the started branches, keyed by recipient index.
    flights: Vec<(usize, MissileFlight)>,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Misairu = Misairu {
    flights: Vec::new(),
};

/// Selects the exhaust and smoke palette rows.
const BANKS: MissileBanks = MissileBanks {
    exhaust: 1,
    smoke: 6,
};

/// Identifies the recipient explosion bank.
const EXPLOSION: SpriteAssetId = SpriteAssetId(2);

/// Selects the recipient explosion palette row.
const EXPLOSION_PALETTE: u8 = 9;

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);

/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 40;

impl EffectBehavior for Misairu {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if age == 0 {
                let source = context
                    .source
                    .as_ref()
                    .and_then(|source| source.attachments.get(9).cloned().flatten());
                let target = context
                    .recipient_points
                    .get(recipient)
                    .and_then(|point| point.as_ref())
                    .map(|point| point.position);
                if let Some((source, target)) = source.zip(target) {
                    self.flights
                        .push((recipient, MissileFlight::new(source, target, 0)));
                }
            }
            let flight = self
                .flights
                .iter()
                .find(|(owner, _)| *owner == recipient)
                .map(|(_, flight)| flight.clone());
            let sparks = if age < 20 {
                spark_offsets(context)
            } else {
                Vec::new()
            };
            let mut branch = context.branch(Some(recipient), 0);
            if age == 0 {
                // The source uses the actor's tenth selector and the recipient its target selector.
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(0),
                    anchor: launcher(),
                })?;
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(1),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                })?;
            }
            if let Some(flight) = &flight {
                missile(&mut branch, age, &BANKS, 0, 0, flight, &sparks)?;
            }
            if age == 20 {
                branch.start(EffectOperation::RevealRecipient)?;
            }
            if (21..24).contains(&age) {
                branch.start(EffectOperation::ParticleBurst(ParticleRecipe {
                    sprite: SpriteRecipe {
                        anchor: EffectAnchor::saved(1).unshifted(),
                        // Native Q12 scale 0x2000 is 2.0.
                        scale: SpriteScale::uniform(2.0),
                        color: SpriteColor::gray(color::modulation(64)),
                        assets: SpriteChoice::Fixed(EXPLOSION),
                        palettes: SpriteChoice::Fixed(EXPLOSION_PALETTE),
                        ..SpriteRecipe::DEFAULT
                    },
                    count: 2,
                    distribution: ParticleDistribution::Independent {
                        // Native offsets [-500, 499] per axis become world units at 0.01, with Y and Z negated.
                        position: VectorSpread::BoxRange {
                            min: Vec3::new(-5.0, -4.99, -4.99),
                            max: Vec3::new(4.99, 5.0, 5.0),
                        },
                        velocity: VectorSpread::Fixed { value: Vec3::ZERO },
                    },
                    ..ParticleRecipe::DEFAULT
                }))?;
            }
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}
