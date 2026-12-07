//! Defines Goblin Punch (`blue/goblinp`), flashes and bursts of streaks at the recipient.
//!
//! [`GoblinPunch`] plays on the first recipient around its first attachment,
//! captured on age 0. `r = min(extent + 224, 1266)` native units and
//! `H = -(y >> 1)`, where `y` is the captured native height.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x9e` at the recipients. |
//! | 1..=7 | Starts a `GOBLINP2` preflash. The preflashes of ages 2 and 5 raise the screen overlay over 1 frame and lower it over 1 frame on the next frame. |
//! | 8..=10 | Starts 18 streaks. |
//! | 9 | Raises the screen overlay over 1 frame; starts the `GOBLINP1` flash; reveals every result. |
//! | 10 | Lowers the screen overlay over 4 frames. |
//! | 25 | Returns. |
//!
//! # Parts
//!
//! - A preflash lies at native offset `(random % 2r - r, H - random % 3H,
//!   random % 2r - r)` from the center. It draws group 0 at the Q12 scale
//!   `trunc(r * 0x1000 / 400) * ((random & 0xfff) + 0x800) >> 12` and at half
//!   that scale on the next frame.
//! - Each streak group draws three shared offsets `g` in `[-r, r - 1]`. A
//!   streak adds its own offsets in the same range and normalizes the sum to
//!   the Q12 vector `d`; `s = d.x + d.y + d.z`. The segment is
//!   `d * (trunc(r / 10) + 140 + (s & 31)) >> 12` and the velocity is
//!   `d * (trunc(r / 8) + 55 + (d.x & 15) + (s & 15) + b) >> 12`, with `b`
//!   half of `trunc(r / 8) + 55` when `s` is negative and 0 otherwise. The
//!   streak starts at the center plus `(segment.y, velocity.z, segment.x)`:
//!   the components cross over in the original. It draws from its position
//!   to its position plus the segment for 9 frames, then moves by the velocity.
//!   The endpoint colors are raw `(80, 20, 28)` and `(240, 80, 96)` times
//!   `(0x1000 - age * 0x200) / 0x1000`. Streaks draw additive.
//! - The flash draws groups 0..=11 at the Q12 scale `trunc(r * 0x1000 / 350)`,
//!   moved native `scale >> 2` units toward the camera.

use crate::native::{world_float, wrap};
use lifestream_battle::authoring::color;
use lifestream_fixed::vector::normalize_exact;
use lifestream_fixed::{Q12Vec3, Q12};

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorRadial, AnchorSlot, EffectAnchor, EffectOperation, LinePath, LineRecipe, LineSegment,
        LineVertex, OverlayRamp, ParticleDistribution, ParticleIntegrator, ParticleRecipe,
        PointSelection, RadialSample, SoundPlacement, SoundRecipe, SpriteAngle, SpriteAssetId,
        SpriteChoice, SpritePlayback, SpriteRecipe, SpriteSample, SpriteScale, SpriteTrack,
        TrackPlane, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::{num::NonZeroU8, sync::Arc};

/// Declares the flash and preflash banks and the dispatch entry.
pub(crate) static GOBLIN_PUNCH: EffectScript = EffectScript {
    name: "goblin-punch",
    assets: &[
        EffectAsset::Sprite(SpriteSource::new(
            FLASH.0,
            "ff7/data/battle/goblinp1.s",
            SpriteTextures::Single("ff7/data/battle/goblin_1.tex"),
            SpriteFrames::Range {
                start: 0,
                end: FLASH_TICKS,
            },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            PREFLASH.0,
            "ff7/data/battle/goblinp2.s",
            SpriteTextures::Single("ff7/data/battle/goblin_2.tex"),
            SpriteFrames::Range { start: 0, end: 1 },
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&GoblinPunch {
        radius: 0,
        height: 0,
    }),
};

/// Plays the preflashes, streaks, flash and overlay flashes and reveals every result on age 9.
///
/// Action bindings must supply the first recipient's first attachment above the ground.
#[derive(Clone, Copy)]
struct GoblinPunch {
    /// Native radius `r`, captured on age 0.
    radius: i32,
    /// Native height parameter `H`, captured on age 0.
    height: i32,
}

/// Identifies the flash bank (`GOBLINP1`, descriptor 0).
const FLASH: SpriteAssetId = SpriteAssetId(0);

/// Identifies the preflash bank (`GOBLINP2`, descriptor 1).
const PREFLASH: SpriteAssetId = SpriteAssetId(1);

/// Identifies the saved center.
const CENTER: usize = 0;

/// Defines the flash display duration in battle frames: groups 0..=11.
const FLASH_TICKS: usize = 12;

/// Defines the streak display duration in battle frames: ages 0..=8.
const STREAK_TICKS: i32 = 9;

/// Defines the streaks of each group.
const STREAKS: usize = 18;

/// Defines the age that starts the flash and reveals the results.
const HIT_AGE: u32 = 9;

/// Defines the age on which the root returns.
const RETURN_AGE: u32 = 25;

/// Returns a normalized display color for raw RGB `rgb` mixed toward black by Q12 `factor`.
fn faded(rgb: [i32; 3], factor: i32) -> Vec3 {
    let keep = (0x1000 - factor).max(0);
    color::flat_rgb(Q12Vec3(IVec3::from_array(rgb)).scale(keep))
}

impl GoblinPunch {
    /// Draws a value in `[-r, r - 1]`.
    fn offset(&self, context: &mut EffectContext) -> i32 {
        context.random.random_range(0..2 * self.radius) - self.radius
    }

    /// Builds a preflash sprite around the center.
    fn preflash(&self, context: &mut EffectContext) -> EffectOperation {
        let x = self.offset(context);
        let y = self.height - context.random.random_range(0..3 * self.height);
        let z = self.offset(context);
        let scale =
            Q12::ratio(self.radius, 400).mul(context.random.random_range(0..0x1000) + 0x800);
        let position = world_float(IVec3::new(x, y, z));
        let sample = |scale: i32| SpriteSample {
            offset: Vec2::ZERO,
            scale: Vec2::splat(Q12(scale).to_f32()),
            roll: 0.0,
            radial: RadialSample::Offset { distance: 0.0 },
        };
        EffectOperation::ParticleBurst(ParticleRecipe {
            sprite: SpriteRecipe {
                assets: SpriteChoice::Fixed(PREFLASH),
                playback: SpritePlayback::Hold {
                    frame: SpriteChoice::Fixed(0),
                    ticks: 2,
                },
                anchor: EffectAnchor::saved(CENTER).unshifted(),
                // The second frame draws at half scale.
                track: Some(Arc::new(SpriteTrack {
                    plane: TrackPlane::Camera,
                    samples: vec![sample(scale), sample(scale >> 1)].into(),
                    orientation: SpriteAngle::Fixed { angle: 0.0 },
                })),
                ..SpriteRecipe::DEFAULT
            },
            distribution: ParticleDistribution::Independent {
                position: VectorSpread::Fixed { value: position },
                velocity: VectorSpread::Fixed { value: Vec3::ZERO },
            },
            integrator: ParticleIntegrator::Path(vec![position; 2].into()),
            ..ParticleRecipe::DEFAULT
        })
    }

    /// Builds a group of streaks around the center.
    fn streaks(&self, context: &mut EffectContext) -> EffectOperation {
        let group = IVec3::new(
            self.offset(context),
            self.offset(context),
            self.offset(context),
        );
        let length = self.radius / 10 + 0x8c;
        let speed = self.radius / 8 + 0x37;
        let segments: Vec<LineSegment> = (0..STREAKS)
            .map(|_| {
                let own = IVec3::new(
                    self.offset(context),
                    self.offset(context),
                    self.offset(context),
                );
                let direction = normalize_exact(own + group).0;
                let sum = direction.x + direction.y + direction.z;
                let segment = Q12Vec3(direction).scale(length + (sum & 31));
                let bonus = if sum < 0 { speed >> 1 } else { 0 };
                let velocity =
                    Q12Vec3(direction).scale((direction.x & 15) + bonus + speed + (sum & 15));
                // The original adds segment Y to X, velocity Z to Y and segment X to Z.
                let mut position = IVec3::new(segment.y, velocity.z, segment.x);
                let frames: Vec<[LineVertex; 2]> = (0..STREAK_TICKS)
                    .map(|age| {
                        let factor = age << 9;
                        let pair = [
                            LineVertex {
                                position: world_float(position),
                                color: faded([0x50, 0x14, 0x1c], factor),
                            },
                            LineVertex {
                                position: world_float(position + segment),
                                color: faded([0xf0, 0x50, 0x60], factor),
                            },
                        ];
                        position = wrap(position + velocity);
                        pair
                    })
                    .collect();
                LineSegment {
                    delay: 0,
                    path: LinePath::Samples(frames.into()),
                }
            })
            .collect();
        EffectOperation::Lines(LineRecipe::new(
            EffectAnchor::saved(CENTER),
            segments.into(),
        ))
    }

    /// Builds the flash at the center.
    fn flash(&self) -> EffectOperation {
        let scale = Q12::ratio(self.radius, 350).0;
        EffectOperation::ParticleBurst(ParticleRecipe {
            sprite: SpriteRecipe {
                assets: SpriteChoice::Fixed(FLASH),
                playback: SpritePlayback::Bank,
                anchor: EffectAnchor {
                    // The flash moves native `scale >> 2` units toward the camera along its view ray.
                    radial: AnchorRadial::Fixed {
                        distance: -((scale >> 2) as f32) * BATTLE_SCALE,
                    },
                    ..EffectAnchor::saved(CENTER)
                },
                scale: SpriteScale::uniform(Q12(scale).to_f32()),
                ..SpriteRecipe::DEFAULT
            },
            distribution: ParticleDistribution::Independent {
                position: VectorSpread::Fixed { value: Vec3::ZERO },
                velocity: VectorSpread::Fixed { value: Vec3::ZERO },
            },
            ..ParticleRecipe::DEFAULT
        })
    }
}

impl EffectBehavior for GoblinPunch {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut operations = Vec::new();
        if age == 0 {
            let point = context
                .recipient_points
                .first()
                .cloned()
                .flatten()
                .context("goblin punch requires the first recipient's attachment")?;
            // Native radius min(size + 224, 1266); the extent converts back from Bevy units.
            self.radius = ((point.extent / BATTLE_SCALE) as i32 + 224).clamp(1, 1266);
            // Native Y is the negated Bevy Y at the battle scale.
            let native_y = (-point.position.y / BATTLE_SCALE).round() as i32;
            self.height = -(native_y >> 1);
            ensure!(
                self.height > 0,
                "goblin punch requires the recipient's attachment above the ground"
            );
            operations.push(EffectOperation::sound(SoundRecipe {
                sound: 0x9e,
                placement: SoundPlacement::Recipients,
            }));
            operations.push(EffectOperation::CaptureAnchor {
                slot: AnchorSlot(CENTER),
                anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
            });
        }
        if (1..=7).contains(&age) {
            operations.push(self.preflash(context));
        }
        // The preflashes of ages 2 and 5 flash the screen.
        if age == 2 || age == 5 || age == HIT_AGE {
            operations.push(EffectOperation::ScreenOverlay(OverlayRamp::Rise {
                updates: NonZeroU8::MIN,
            }));
        }
        if age == 3 || age == 6 {
            operations.push(EffectOperation::ScreenOverlay(OverlayRamp::Reverse {
                updates: NonZeroU8::MIN,
            }));
        }
        if age == 10 {
            operations.push(EffectOperation::ScreenOverlay(OverlayRamp::Reverse {
                updates: NonZeroU8::new(4).context("overlay duration is zero")?,
            }));
        }
        if (8..=10).contains(&age) {
            operations.push(self.streaks(context));
        }
        if age == HIT_AGE {
            operations.push(self.flash());
        }
        let mut branch = context.branch(Some(0), 0);
        branch.start_all(operations)?;
        if age == HIT_AGE {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= RETURN_AGE))
    }
}
