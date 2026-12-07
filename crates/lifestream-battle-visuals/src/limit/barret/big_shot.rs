//! Defines Big Shot's muzzle charge, inward sparks and impact burst.
//!
//! [`BigShot`] runs a branch for each result recipient, all starting together.
//! The charge and the inward sparks come from [`super::charged_shot`] and follow the
//! acting actor's weapon. The burst starts at the recipient's first attachment
//! point.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x28` at the acting actor. |
//! | 0..=21 | Draws two spinning `HS` charge meshes at native `(0, 0, -180)` in the weapon frame. |
//! | 0..=13 | Births two sparks that converge on native `(-180, -180, -180)` in the weapon frame. |
//! | 21 | Raises the white screen overlay in one frame. |
//! | 22 | Fades the overlay over two frames, reveals the result and births 50 fragments tumbling in camera axes and 30 sparks at the recipient. |
//! | 44 | Ends the branch. |

use super::charged_shot::{self, native_path, CHARGE_TICKS, INWARD_TICKS};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};

use lifestream_battle::authoring::{
    asset::{AtlasSource, AtlasVariant, EffectAsset, MeshSource},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorRadial, EffectAnchor, EffectOperation, OverlayRamp, ParticleIntegrator,
        ParticleRecipe, ParticleResponse, PointSelection, SoundRecipe, SpriteAssetId, SpriteBasis,
        SpriteChoice, SpriteColor, SpriteOrientation, SpritePlayback, SpriteRecipe, SpriteScale,
        VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};
use lifestream_render::model::ModelDepth;

use crate::sprite_euler;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::{f32::consts::TAU, num::NonZeroU8};

/// Declares the opaque and additive charge meshes, the spark atlas and the dispatch entry.
pub(crate) static BIG_SHOT: EffectScript = EffectScript {
    name: "big_shot",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 25 precedes world-unit conversion.
            scale: 25.0,
            // The descriptor draws the mesh opaque.
            ..MeshSource::new(
                0,
                "ff7/data/battle/hs.rsd",
                MeshBlend::Fixed(EffectBlend::Opaque),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                1,
                "ff7/data/battle/hs.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Atlas(AtlasSource {
            texture: "ff7/data/battle/hvshot.tex",
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
            // Native corner (-16, -16) and size 32 multiply by 8 * 0.01.
            origin: Vec2::new(-1.28, 1.28),
            size: Vec2::splat(2.56),
            uv_size: Vec2::splat(31.0),
            variants: &[
                AtlasVariant {
                    asset: SpriteAssetId(0),
                    frames: &[[128, 0]],
                },
                AtlasVariant {
                    asset: SpriteAssetId(3),
                    frames: &[[160, 0]],
                },
            ],
            palettes: &[0, 1],
        }),
        EffectAsset::Atlas(AtlasSource {
            texture: "ff7/data/battle/hvshot.tex",
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
            // Native corner (-12, -12) and size 24 multiply by 8 * 0.01.
            origin: Vec2::new(-0.96, 0.96),
            size: Vec2::splat(1.92),
            uv_size: Vec2::splat(23.0),
            variants: &[
                AtlasVariant {
                    asset: SpriteAssetId(1),
                    frames: &[[128, 32]],
                },
                AtlasVariant {
                    asset: SpriteAssetId(4),
                    frames: &[[152, 32]],
                },
            ],
            palettes: &[0, 1],
        }),
        EffectAsset::Atlas(AtlasSource {
            texture: "ff7/data/battle/hvshot.tex",
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
            // Native corner (-8, -8) and size 16 multiply by 8 * 0.01.
            origin: Vec2::new(-0.64, 0.64),
            size: Vec2::splat(1.28),
            uv_size: Vec2::splat(15.0),
            variants: &[
                AtlasVariant {
                    asset: SpriteAssetId(2),
                    frames: &[[128, 56]],
                },
                AtlasVariant {
                    asset: SpriteAssetId(5),
                    frames: &[[144, 56]],
                },
            ],
            palettes: &[0, 1],
        }),
    ],
    entries: &EffectScriptEntry::start(&BigShot),
};

/// Plays the charge and the inward sparks at the weapon and the burst at each recipient.
///
/// Action bindings must supply at least one result recipient. The acting actor
/// must have weapon geometry.
#[derive(Clone, Copy)]
struct BigShot;

/// Starts every recipient branch on the same tick.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(0);

/// Defines the age that raises the screen overlay.
const FLASH_AGE: u32 = 21;

/// Defines the age that reveals the result and births the burst.
const IMPACT_AGE: u32 = 22;

/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 44;

/// Defines the overlay fade duration in battle frames.
const OVERLAY_FADE: NonZeroU8 = match NonZeroU8::new(2) {
    Some(updates) => updates,
    None => NonZeroU8::MIN,
};

/// Defines a burst part's display lifetime in battle frames.
const BURST_DRAWS: usize = 22;

/// Defines the inward spark: a random template drawn for eight ticks toward the camera.
const INWARD: SpriteRecipe = SpriteRecipe {
    assets: SpriteChoice::Random(&SPARKS),
    playback: SpritePlayback::Hold {
        frame: SpriteChoice::Fixed(0),
        ticks: 8,
    },
    // Native RGB 0, 32, 64, 96, then 128 doubles to full intensity at age 4.
    color: SpriteColor::Fade {
        from: Vec4::new(0.0, 0.0, 0.0, 1.0),
        to: Vec4::ONE,
        start: 0,
        end: 4,
    },
    anchor: EffectAnchor {
        // Native view-ray offset -2000 moves the spark 20 units toward the camera.
        radial: AnchorRadial::Fixed { distance: -20.0 },
        ..EffectAnchor::INVOCATION
    },
    ..SpriteRecipe::DEFAULT
};

/// Lists the inward and outer spark banks in template order.
const SPARKS: [SpriteAssetId; 3] = [SpriteAssetId(0), SpriteAssetId(1), SpriteAssetId(2)];

/// Lists the fragment banks in template order.
const FRAGMENTS: [SpriteAssetId; 3] = [SpriteAssetId(3), SpriteAssetId(4), SpriteAssetId(5)];

impl EffectBehavior for BigShot {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if age == 0 {
                context
                    .branch(Some(recipient), 0)
                    .start(EffectOperation::sound(SoundRecipe::at(
                        0x28,
                        EffectAnchor::source(PointSelection::Index(0)),
                    )))?;
            }
            if age < CHARGE_TICKS {
                // Native Q12 scale is 0x200 + age * 0xe00 / 22 with integer division.
                let scale = Q12((0x200 + age * 0xe00 / 22) as i32).to_f32();
                charged_shot::charge(&mut context.branch(Some(recipient), 0), age, scale)?;
            }
            if age < INWARD_TICKS {
                for _ in 0..2 {
                    charged_shot::inward(context, recipient, INWARD.clone())?;
                }
            }
            match age {
                FLASH_AGE => {
                    context
                        .branch(Some(recipient), 0)
                        .start(EffectOperation::ScreenOverlay(OverlayRamp::Rise {
                            updates: NonZeroU8::MIN,
                        }))?
                }
                IMPACT_AGE => {
                    let mut branch = context.branch(Some(recipient), 0);
                    branch.start(EffectOperation::ScreenOverlay(OverlayRamp::Reverse {
                        updates: OVERLAY_FADE,
                    }))?;
                    branch.start(EffectOperation::RevealRecipient)?;
                    let facing = context
                        .source
                        .as_ref()
                        .context("Big Shot source pose is absent")?
                        .rotation;
                    for _ in 0..50 {
                        self.burst(context, recipient, &facing, true)?;
                    }
                    for _ in 0..30 {
                        self.burst(context, recipient, &facing, false)?;
                    }
                }
                _ => {}
            }
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}

impl BigShot {
    /// Births a fragment or an outer spark at the recipient.
    ///
    /// Velocity is native `(0, 0, -speed)` turned by a pitch of up to a quarter
    /// turn and a yaw within a quarter turn of the direction opposite the acting
    /// actor's facing, so the burst sprays back toward the acting actor.
    fn burst(
        &self,
        context: &mut EffectContext,
        recipient: usize,
        facing: &Quat,
        fragment: bool,
    ) -> Result<()> {
        let speed = if fragment {
            context.random.random_range(100..300)
        } else {
            context.random.random_range(500..800)
        } as f32;
        let pitch = context.random.random_range(-1024..1024) as f32 * Angle::RADIANS_PER_UNIT;
        let yaw = Angle(0x400 + context.random.random_range(0..0x800)).radians();
        let template = context.random.random_range(0..3usize);
        // Native local -Z is the actor's forward. The native yaw adds to the actor's
        // yaw and converts to a Bevy turn in the opposite direction.
        // The path uses native units per frame; fragments gain native gravity 10 per frame.
        let velocity = *facing
            * Quat::from_rotation_y(-yaw)
            * Quat::from_rotation_x(pitch)
            * Vec3::new(0.0, 0.0, speed);
        let path = native_path(velocity, BURST_DRAWS, 0x1000, if fragment { 10 } else { 0 });
        let (assets, palette) = if fragment {
            (&FRAGMENTS, 1)
        } else {
            (&SPARKS, 0)
        };
        let asset = assets
            .get(template)
            .context("Big Shot burst template is absent")?;
        context
            .branch(Some(recipient), 0)
            .start(EffectOperation::ParticleBurst(ParticleRecipe {
                sprite: SpriteRecipe {
                    assets: SpriteChoice::Fixed(*asset),
                    palettes: SpriteChoice::Fixed(palette),
                    playback: SpritePlayback::Hold {
                        frame: SpriteChoice::Fixed(0),
                        ticks: BURST_DRAWS as u16,
                    },
                    // Native RGB 128 holds for 14 ticks, then falls by 16 per tick to 16 at age 21.
                    color: SpriteColor::Fade {
                        from: Vec4::ONE,
                        to: Vec3::splat(color::modulation(16)).extend(1.0),
                        start: 14,
                        end: 21,
                    },
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)).unshifted(),
                    // Native Q12 scale 0x800..=0x1fff is 0.5 through 2.0.
                    scale: SpriteScale::UniformRange { min: 0.5, max: 2.0 },
                    // Fragments tumble in camera axes: random native Euler angles at birth,
                    // each growing by 50..=199 native units per frame.
                    orientation: if fragment {
                        SpriteOrientation::Euler {
                            basis: SpriteBasis::View,
                            angles: VectorSpread::BoxRange {
                                min: Vec3::ZERO,
                                max: Vec3::splat(TAU),
                            },
                            rates: VectorSpread::BoxRange {
                                min: sprite_euler(Vec3::new(50.0, 199.0, 199.0)),
                                max: sprite_euler(Vec3::new(199.0, 50.0, 50.0)),
                            },
                        }
                    } else {
                        SpriteOrientation::Camera
                    },
                    ..SpriteRecipe::DEFAULT
                },
                // Parts retire once their motion takes them below native Y zero.
                response: ParticleResponse::Retire { height: 0.0 },
                integrator: ParticleIntegrator::Path(path),
                ..ParticleRecipe::DEFAULT
            }))
    }
}
