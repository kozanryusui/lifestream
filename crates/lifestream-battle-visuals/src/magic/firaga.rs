//! Defines Firaga.
//!
//! [`Firaga`] plays a flash, rising flame particles and three rotating flame
//! meshes at a center. With one recipient the center is the recipient's first
//! attachment and the radius is `R = min(extent + 0x100, 0x76c)` native units.
//! With more recipients the center lies `0x500` native units above the
//! recipients' ground center and `R = 0x600`.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x8e` at the recipients; saves the center; starts the flash and the red arena tint. |
//! | 2, 6 | Raises the white screen overlay over one frame. |
//! | 3, 7 | Lowers the overlay over two and four frames. |
//! | 3..=36 | Starts three flame particles within `1.5 R` native units of the center on each age. |
//! | 8 | Starts the three rotating meshes for 30, 36 and 37 frames. |
//! | 29 | Reveals every result. |
//! | 46 | Returns; the arena tint clears. |
//!
//! # Packed color
//!
//! No worker of this effect sets a [packed color](crate#packed-color), so the
//! meshes mix toward black.
//!
//! # Status
//!
//! A cast with more than one result row ([`EffectContext::recipients`] above
//! one) plays the separate [`super::FAIGA3`] tree (item effect `0x1f`) instead
//! of this tree.

use crate::native::world_float;
use lifestream_battle::authoring::color;
use lifestream_fixed::Q12;

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorRadial, AnchorSlot, ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation,
        MeshAnimation, MeshAssetId, MeshRecipe, MeshSample, OverlayRamp, ParticleDistribution,
        ParticleRecipe, PointSelection, RadialSample, SoundPlacement, SoundRecipe, SpriteAngle,
        SpriteAssetId, SpriteChoice, SpriteRecipe, SpriteSample, SpriteScale, SpriteTrack,
        TrackPlane, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, num::NonZeroU8, sync::Arc};

/// Declares the flash and particle sprite banks, the two flame meshes and the dispatch entry.
pub(crate) static FIRAGA: EffectScript = EffectScript {
    name: "faiga",
    assets: &[
        EffectAsset::Sprite(SpriteSource::new(
            FLASH.0,
            "ff7/data/battle/faiga_3.s",
            SpriteTextures::Single("ff7/data/battle/faiga_3.tex"),
            // The flash draws its only group on every age.
            SpriteFrames::Indices(&[0; FLASH_TICKS]),
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            PARTICLE.0,
            "ff7/data/battle/faiga_1.s",
            SpriteTextures::Single("ff7/data/battle/faiga_4.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )),
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 75 precedes world-unit conversion.
            scale: 75.0,
            geometry_directory: Some("ff7/data/battle"),
            texture_directory: Some("ff7/data/battle"),
            ..MeshSource::new(
                0,
                "ff7/data/battle/magic/faiga/faiga_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 75.0,
            ..MeshSource::new(
                1,
                "ff7/data/battle/faiga_2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&Firaga {
        radius: 0,
        height: 0,
    }),
};

/// Plays the flash, particles and meshes at the center and reveals every result on age 29.
///
/// Action bindings must supply at least one result recipient; a single recipient needs an attachment.
#[derive(Clone, Copy)]
struct Firaga {
    /// Effect radius `R` in native units, set on age 0.
    radius: i32,
    /// Native height of the center above the saved point, set on age 0.
    height: i32,
}

/// Defines the flash sprite bank.
const FLASH: SpriteAssetId = SpriteAssetId(0);

/// Defines the particle sprite bank.
const PARTICLE: SpriteAssetId = SpriteAssetId(1);

/// Defines the recipient branch that owns the saved center.
const RECIPIENT: usize = 0;

/// Defines the slot of the saved center point.
const CENTER: usize = 0;

/// Defines the flash display duration in battle frames: it draws ages 0..=12.
const FLASH_TICKS: usize = 13;

/// Defines the first and last ages that start three particles.
const PARTICLE_AGES: (u32, u32) = (3, 36);

/// Defines the age that starts the meshes.
const MESH_AGE: u32 = 8;

/// Defines the age that reveals the results.
const REVEAL_AGE: u32 = 29;

/// Defines the return age.
const RETURN_AGE: u32 = 46;

/// Returns the red arena tint weight on `age`: Q12 `age * 0x1c0` before age 8,
/// `0xe00` through age 37, then falling by `0x255` per frame to zero.
fn tint(age: i32) -> f32 {
    let fade = match age {
        0..8 => age * 0x1c0,
        8..38 => 0xe00,
        _ => (0xe00 - (age - 38) * 0x255).max(0),
    };
    color::stage_weight(fade)
}

/// Describes a rotating flame mesh.
struct Flame {
    /// Mesh asset.
    mesh: MeshAssetId,
    /// Display duration in battle frames.
    ticks: i32,
    /// Last age that holds full intensity.
    hold: i32,
    /// Raw control decrease per age after the hold.
    fall: i32,
    /// Divisor of `R * 4096` that sets the Q12 scale.
    divisor: i32,
    /// Native Y angle at birth, in units of `0x1000` per turn.
    yaw: i32,
    /// Native Y angle change per age.
    step: i32,
}

/// Lists the three meshes in birth order.
const FLAMES: [Flame; 3] = [
    Flame {
        mesh: MeshAssetId(0),
        ticks: 30,
        hold: 20,
        fall: 14,
        divisor: 750,
        yaw: 0,
        step: -20,
    },
    Flame {
        mesh: MeshAssetId(1),
        ticks: 36,
        hold: 22,
        fall: 9,
        divisor: 620,
        yaw: -0x400,
        step: -34,
    },
    Flame {
        mesh: MeshAssetId(1),
        ticks: 37,
        hold: 23,
        fall: 9,
        divisor: 600,
        yaw: -0x400,
        step: -26,
    },
];

impl Firaga {
    /// Returns the center's world offset from the saved point.
    fn lift(&self) -> Vec3 {
        world_float(IVec3::new(0, -self.height, 0))
    }

    /// Builds the flash at the center, `R / 2` native units toward the camera.
    fn flash(&self) -> EffectOperation {
        // The Q12 scale starts at 0x5555 and falls by 0xaaa after each age;
        // after age 4 draws it resets to 0x5555.
        let samples = (0..FLASH_TICKS as i32)
            .map(|age| {
                let drops = if age <= 4 { age } else { age - 5 };
                SpriteSample {
                    offset: Vec2::ZERO,
                    scale: Vec2::splat(Q12(0x5555 - drops * 0xaaa).to_f32()),
                    roll: 0.0,
                    radial: RadialSample::Offset { distance: 0.0 },
                }
            })
            .collect::<Vec<_>>();
        EffectOperation::ParticleBurst(ParticleRecipe {
            sprite: SpriteRecipe {
                assets: SpriteChoice::Fixed(FLASH),
                anchor: EffectAnchor {
                    radial: AnchorRadial::Fixed {
                        distance: -((self.radius / 2) as f32) * BATTLE_SCALE,
                    },
                    ..EffectAnchor::saved(CENTER)
                },
                track: Some(Arc::new(SpriteTrack {
                    plane: TrackPlane::Camera,
                    samples: samples.into(),
                    orientation: SpriteAngle::Fixed { angle: 0.0 },
                })),
                ..SpriteRecipe::DEFAULT
            },
            distribution: ParticleDistribution::Independent {
                position: VectorSpread::Fixed { value: self.lift() },
                velocity: VectorSpread::Fixed { value: Vec3::ZERO },
            },
            ..ParticleRecipe::DEFAULT
        })
    }

    /// Builds a flame particle with size seed `seed` near the center.
    ///
    /// Each native axis adds `random % (2 w) - w` with `w = R + R / 2`. The Q12
    /// scale is `((seed + 0x800 + (random & 0xfff)) * trunc(R * 4096 / 650)) >> 12`;
    /// the sprite sits a quarter of that value, in native units, toward the camera.
    fn particle(&self, context: &mut EffectContext, seed: i32) -> EffectOperation {
        let random = &mut context.random;
        let reach = self.radius + self.radius / 2;
        let offset = IVec3::new(
            random.random_range(-reach..reach),
            random.random_range(-reach..reach),
            random.random_range(-reach..reach),
        );
        let factor = Q12::ratio(self.radius, 650).0;
        let size = Q12(factor).mul(seed + 0x800 + random.random_range(0..0x1000));
        EffectOperation::ParticleBurst(ParticleRecipe {
            sprite: SpriteRecipe {
                assets: SpriteChoice::Fixed(PARTICLE),
                anchor: EffectAnchor {
                    radial: AnchorRadial::Fixed {
                        distance: -((size >> 2) as f32) * BATTLE_SCALE,
                    },
                    ..EffectAnchor::saved(CENTER)
                },
                scale: SpriteScale::uniform(Q12(size).to_f32()),
                ..SpriteRecipe::DEFAULT
            },
            distribution: ParticleDistribution::Independent {
                position: VectorSpread::Fixed {
                    value: self.lift() + world_float(offset),
                },
                velocity: VectorSpread::Fixed { value: Vec3::ZERO },
            },
            ..ParticleRecipe::DEFAULT
        })
    }

    /// Builds a rotating flame mesh at the center.
    ///
    /// With `q = trunc(R * 4096 / divisor)`, the Q12 scale starts at `q >> 1` and
    /// grows by `q >> 5` per age; a negative signed 16-bit result becomes `0x7000`.
    /// The raw control is `0x80 - 9 * (13 - age)` below age 13, `0x80` through
    /// the hold and then falls per age. Controls below `0x80` multiply the mesh
    /// colors by `2 * control / 255`.
    fn flame(&self, flame: &Flame) -> EffectOperation {
        let q = Q12::ratio(self.radius, flame.divisor).0;
        let samples = (0..flame.ticks)
            .map(|age| {
                let scale = (q >> 1) + age * (q >> 5);
                let scale = if scale > i16::MAX as i32 {
                    0x7000
                } else {
                    scale
                };
                let control = if age < 13 {
                    0x80 - 9 * (13 - age)
                } else if age <= flame.hold {
                    0x80
                } else {
                    0x80 - flame.fall * (age - flame.hold)
                };
                MeshSample {
                    transform: Transform {
                        translation: self.lift(),
                        rotation: euler_yxz(IVec3::new(0, flame.yaw + flame.step * age, 0)),
                        scale: Vec3::splat(Q12(scale).to_f32()),
                    },
                    display_mix: color::keep(color::modulation(control)),
                    ..MeshSample::IDENTITY
                }
            })
            .collect::<Vec<_>>();
        EffectOperation::Mesh(MeshRecipe {
            mesh: flame.mesh,
            anchor: EffectAnchor::saved(CENTER),
            animation: MeshAnimation::Samples(samples.into()),
            ..MeshRecipe::DEFAULT
        })
    }
}

impl EffectBehavior for Firaga {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut operations = Vec::new();
        if age == 0 {
            operations.push(EffectOperation::sound(SoundRecipe {
                sound: 0x8e,
                placement: SoundPlacement::Recipients,
            }));
            if context.recipients == 1 {
                let recipient = context
                    .recipient_points
                    .get(RECIPIENT)
                    .cloned()
                    .flatten()
                    .context("firaga requires the recipient's attachment")?;
                // The extent converts back from Bevy units to native units.
                self.radius = ((recipient.extent / BATTLE_SCALE) as i32 + 0x100).min(0x76c);
                self.height = 0;
                operations.push(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(CENTER),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                });
            } else {
                self.radius = 0x600;
                self.height = 0x500;
                operations.push(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(CENTER),
                    anchor: EffectAnchor::INVOCATION.ground(),
                });
            }
            operations.push(self.flash());
            // The tint weight is zero from age 45 and clears on age 46.
            operations.push(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned((0..RETURN_AGE as i32).map(tint).collect()),
                    color: Vec3::new(color::flat(32), 0.0, 0.0),
                },
                target: ArenaTarget::Mix,
            });
        }
        match age {
            2 | 6 => operations.push(EffectOperation::ScreenOverlay(OverlayRamp::Rise {
                updates: NonZeroU8::MIN,
            })),
            3 => operations.push(EffectOperation::ScreenOverlay(OverlayRamp::Reverse {
                updates: NonZeroU8::new(2).context("overlay duration is zero")?,
            })),
            7 => operations.push(EffectOperation::ScreenOverlay(OverlayRamp::Reverse {
                updates: NonZeroU8::new(4).context("overlay duration is zero")?,
            })),
            _ => {}
        }
        if (PARTICLE_AGES.0..=PARTICLE_AGES.1).contains(&age) {
            // The size seed rises by 0x80 after each emission age.
            let seed = (age - PARTICLE_AGES.0) as i32 * 0x80;
            for _ in 0..3 {
                operations.push(self.particle(context, seed));
            }
        }
        if age == MESH_AGE {
            for flame in &FLAMES {
                operations.push(self.flame(flame));
            }
        }
        let mut branch = context.branch(Some(RECIPIENT), 0);
        branch.start_all(operations)?;
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= RETURN_AGE))
    }
}
