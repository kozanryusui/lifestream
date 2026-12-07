//! Defines Flare.
//!
//! [`Flare`] plays the effect on the first result recipient. Its radius
//! `r = min(extent + 0x200, 0x76c)` native units sets the height of the center
//! above the ground point below the recipient's first attachment, and the
//! diameter `d = 2 r` sets the growth of the expansion burst. The moving
//! sprites follow paths computed at birth with the integer motion of the source.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Saves the ground point; plays sound `0x174`; starts the red arena tint. |
//! | 0..=17 | Starts an inward sprite on each age; it flies from 5200 native units toward the center for 8 frames. |
//! | 24 | Plays sound `0x175`. |
//! | 25..=36 | Starts two explosions on each age within 1300 native units of the center. |
//! | 44 | Starts the expansion burst: a ground sprite, two ground meshes, two upper meshes and an upper sprite. |
//! | 45 | Plays sound `0x176`. |
//! | 46..=56 | Starts four outward sprites on each age for 15 frames. |
//! | 58 | Reveals the result. |
//! | 71 | Returns after the last mesh and outward sprites draw on age 70; the tint clears. |
//!
//! # Packed color
//!
//! No worker of this effect sets a [packed color](crate#packed-color), so the
//! expansion meshes mix toward black.
//!
//! # Differences
//!
//! The inward sprites keep the last color that an outward sprite of an
//! earlier cast wrote. Lifestream draws them with neutral color.

use super::super::enemy_skill::{direction, ROTATIONS};
use crate::native::world_float;
use lifestream_battle::authoring::color;
use lifestream_fixed::Q12;

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{
        EffectAsset, MeshSource, QuadSource, SpriteFrames, SpriteSource, SpriteTextures,
        TextureSource,
    },
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorRadial, AnchorSlot, ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation,
        MeshAnimation, MeshAssetId, MeshRecipe, MeshSample, MeshTexture, ParticleDistribution,
        ParticleIntegrator, ParticleRecipe, PointSelection, RadialSample, SoundRecipe, SpriteAngle,
        SpriteAssetId, SpriteChoice, SpriteColor, SpriteRecipe, SpriteSample, SpriteScale,
        SpriteTrack, TextureAssetId, TrackPlane, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_render::model::ModelDepth;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use std::{borrow::Cow, sync::Arc};

/// Declares the `flea` sprite banks, the ground quad, the expansion meshes and the dispatch entry.
pub(crate) static FLARE: EffectScript = EffectScript {
    name: "flea",
    assets: &[
        EffectAsset::Sprite(SpriteSource::new(
            INWARD.0,
            "ff7/data/battle/magic/flea/exp_1.s",
            SpriteTextures::Single("ff7/data/battle/magic/flea/flea_4.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            EXPLOSION.0,
            "ff7/data/battle/magic/flea/exp_1.s",
            SpriteTextures::Single("ff7/data/battle/magic/flea/flea_4.tex"),
            SpriteFrames::Indices(&[7, 5, 3, 1, 0, 0, 1, 2, 3, 4, 6, 7]),
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            OUTWARD.0,
            "ff7/data/battle/magic/flea/exp_1.s",
            SpriteTextures::Single("ff7/data/battle/magic/flea/flea_4.tex"),
            // Outward sprites select group 7 - (age >> 1).
            SpriteFrames::Indices(&[7, 7, 6, 6, 5, 5, 4, 4, 3, 3, 2, 2, 1, 1, 0]),
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            LAYER.0,
            "ff7/data/battle/magic/flea/exp_2.s",
            SpriteTextures::Single("ff7/data/battle/magic/flea/flea_3.tex"),
            // Group 0 through age 5, then one group more per age up to group 15.
            SpriteFrames::Indices(&[
                0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 15, 15, 15, 15,
            ]),
            EffectBlend::Additive,
        )),
        // The ground sprite's native corners (±288, ±288, 0) give a 576-unit square.
        EffectAsset::Quad(QuadSource {
            asset: GROUND,
            size: Vec2::splat(576.0 * BATTLE_SCALE),
            uv: Rect {
                min: Vec2::ZERO,
                max: Vec2::ONE,
            },
            cells: UVec2::ONE,
            wave: None,
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
        }),
        EffectAsset::Texture(TextureSource {
            asset: TextureAssetId(0),
            texture: "ff7/data/battle/magic/flea/flea_5.tex",
            palette: 0,
        }),
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 75 precedes world-unit conversion.
            scale: 75.0,
            ..MeshSource::new(
                UPPER.0,
                "ff7/data/battle/magic/flea/flea_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 0x0019 precedes world-unit conversion.
            scale: 25.0,
            ..MeshSource::new(
                LOWER.0,
                "ff7/data/battle/magic/flea/flea_2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&Flare { radius: 0 }),
};

/// Plays the converging, exploding and expanding visuals at the first recipient, then reveals every result.
///
/// Action bindings must supply at least one result recipient with an attachment.
#[derive(Clone, Copy)]
struct Flare {
    /// Effect radius `r` in native units, captured on age 0.
    radius: i32,
}

/// Defines the inward sprite bank.
const INWARD: SpriteAssetId = SpriteAssetId(0);

/// Defines the explosion sprite bank.
const EXPLOSION: SpriteAssetId = SpriteAssetId(1);

/// Defines the outward sprite bank.
const OUTWARD: SpriteAssetId = SpriteAssetId(2);

/// Defines the expanding upper sprite bank.
const LAYER: SpriteAssetId = SpriteAssetId(3);

/// Defines the ground quad.
const GROUND: MeshAssetId = MeshAssetId(0);

/// Defines the upper `FLEA_1` mesh.
const UPPER: MeshAssetId = MeshAssetId(1);

/// Defines the ground `FLEA_2` mesh.
const LOWER: MeshAssetId = MeshAssetId(2);

/// Defines the recipient branch that owns the saved center.
const RECIPIENT: usize = 0;

/// Defines the slot of the ground point below the recipient's first attachment.
const CENTER: usize = 0;

/// Defines the last age that starts an inward sprite.
const LAST_INWARD: u32 = 17;

/// Defines the inward sprite display duration in battle frames: they draw ages 0..=7.
const INWARD_TICKS: usize = 8;

/// Defines the first and last ages that start two explosions.
const EXPLOSION_AGES: (u32, u32) = (25, 36);

/// Defines the age that starts the expansion burst.
const BURST_AGE: u32 = 44;

/// Defines the display duration of most burst parts in battle frames: they draw ages 0..=24.
const BURST_TICKS: usize = 25;

/// Defines the first and last ages that start four outward sprites.
const OUTWARD_AGES: (u32, u32) = (46, 56);

/// Defines the outward sprite display duration in battle frames: they draw ages 0..=14.
const OUTWARD_TICKS: usize = 15;

/// Defines the age that reveals the results.
const REVEAL_AGE: u32 = 58;

/// Defines the return age.
const RETURN_AGE: u32 = 71;

/// Returns the outward sprite colors: raw RGB 128 through age 8, then `128 - (age - 8) * 21`.
///
/// Sprite rendering doubles raw channels below 128, so 107..2 display as 214..4 of 255.
const fn outward_colors() -> [Vec4; OUTWARD_TICKS] {
    let mut colors = [Vec4::ONE; OUTWARD_TICKS];
    let mut age = 9;
    while age < OUTWARD_TICKS {
        let intensity = color::modulation(128 - (age as i32 - 8) * 21);
        colors[age] = Vec4::new(intensity, intensity, intensity, 1.0);
        age += 1;
    }
    colors
}

/// Lists the outward sprite colors in sprite age order.
static OUTWARD_COLORS: [Vec4; OUTWARD_TICKS] = outward_colors();

/// Returns the burst sprites' display intensity on `age`, in `0..=1`.
///
/// Raw RGB is 128 through age 15, then `128 - (age - 16) * 16`; channels below
/// 128 display doubled, so ages 16..=24 show 255, 224, ..., 0 of 255.
const fn burst_intensity(age: usize) -> f32 {
    let raw = if age < 16 {
        128
    } else {
        128 - (age as i32 - 16) * 16
    };
    color::modulation(raw)
}

/// Returns the burst sprite colors in sprite age order.
const fn burst_colors() -> [Vec4; BURST_TICKS] {
    let mut colors = [Vec4::ONE; BURST_TICKS];
    let mut age = 0;
    while age < BURST_TICKS {
        let intensity = burst_intensity(age);
        colors[age] = Vec4::new(intensity, intensity, intensity, 1.0);
        age += 1;
    }
    colors
}

/// Lists the upper burst sprite colors in sprite age order.
static BURST_COLORS: [Vec4; BURST_TICKS] = burst_colors();

/// Returns the red arena tint weight on `age`: Q12 `age * 0x166` before age 10,
/// `0xe00` through age 63, then falling by `0x255` per frame to zero.
fn tint(age: i32) -> f32 {
    let fade = match age {
        0..10 => age * 0x166,
        10..64 => 0xe00,
        _ => (0xe00 - (age - 64) * 0x255).max(0),
    };
    color::stage_weight(fade)
}

/// Describes a rotating expansion mesh.
struct Ring {
    /// Mesh asset.
    mesh: MeshAssetId,
    /// Reports whether the mesh sits at the center height instead of the ground.
    upper: bool,
    /// Divisor of `d << 12` that sets the Q12 scale growth per age.
    divisor: i32,
    /// Second divisor of the growth.
    slices: i32,
    /// Native Y angle at birth, in units of `0x1000` per turn.
    yaw: i32,
    /// Native Y angle change per age.
    step: i32,
    /// Age from which the control falls by 16 per age, starting at `0x80`.
    hold: i32,
    /// Display duration in battle frames.
    ticks: i32,
}

/// Lists the four expansion meshes.
const RINGS: [Ring; 4] = [
    Ring {
        mesh: LOWER,
        upper: false,
        divisor: 0x433,
        slices: 16,
        yaw: 0,
        step: -0x80,
        hold: 16,
        ticks: 25,
    },
    Ring {
        mesh: LOWER,
        upper: false,
        divisor: 0x5c3,
        slices: 16,
        yaw: 0,
        step: -0x40,
        hold: 18,
        ticks: 27,
    },
    Ring {
        mesh: UPPER,
        upper: true,
        divisor: 18000,
        slices: 1,
        yaw: 0,
        step: -0x80,
        hold: 16,
        ticks: 25,
    },
    Ring {
        mesh: UPPER,
        upper: true,
        divisor: 0x4b00,
        slices: 1,
        yaw: 0x200,
        step: -0x40,
        hold: 16,
        ticks: 25,
    },
];

impl Flare {
    /// Returns the world offset of the center above the saved ground point.
    fn height(&self) -> Vec3 {
        Vec3::new(0.0, self.radius as f32 * BATTLE_SCALE, 0.0)
    }

    /// Builds a sprite whose path starts at native offset `start` from the center and moves by `velocity` per frame.
    ///
    /// `ticks` sets the path length; scale samples multiply the birth scale.
    fn traveler(
        &self,
        sprite: SpriteRecipe,
        start: IVec3,
        velocity: IVec3,
        scales: impl Fn(usize) -> f32,
        ticks: usize,
    ) -> EffectOperation {
        let path: Vec<Vec3> = (0..ticks)
            .map(|age| self.height() + world_float(start + velocity * age as i32))
            .collect();
        let samples: Vec<SpriteSample> = (0..ticks)
            .map(|age| SpriteSample {
                offset: Vec2::ZERO,
                scale: Vec2::splat(scales(age)),
                roll: 0.0,
                radial: RadialSample::Offset { distance: 0.0 },
            })
            .collect();
        let origin = path.first().cloned().unwrap_or(self.height());
        EffectOperation::ParticleBurst(ParticleRecipe {
            sprite: SpriteRecipe {
                track: Some(Arc::new(SpriteTrack {
                    plane: TrackPlane::Camera,
                    samples: samples.into(),
                    orientation: SpriteAngle::Fixed { angle: 0.0 },
                })),
                ..sprite
            },
            distribution: ParticleDistribution::Independent {
                position: VectorSpread::Fixed { value: origin },
                velocity: VectorSpread::Fixed { value: Vec3::ZERO },
            },
            integrator: ParticleIntegrator::Path(path.into()),
            ..ParticleRecipe::DEFAULT
        })
    }

    /// Builds the inward sprite started on `index`, counted from zero.
    fn inward(&self, index: usize) -> EffectOperation {
        let angles = ROTATIONS.get(index).cloned().unwrap_or((0, 0));
        let start = direction(angles);
        // Native velocity is trunc((center - start) / 8).
        let velocity = -start / 8;
        let sprite = SpriteRecipe {
            assets: SpriteChoice::Fixed(INWARD),
            // The sprites sit r >> 2 native units toward the camera.
            anchor: EffectAnchor {
                radial: AnchorRadial::Fixed {
                    distance: -((self.radius >> 2) as f32) * BATTLE_SCALE,
                },
                ..EffectAnchor::saved(CENTER)
            },
            ..SpriteRecipe::DEFAULT
        };
        // The Q12 scale starts at 0x2000 and falls by 0x200 per frame.
        self.traveler(
            sprite,
            start,
            velocity,
            |age| Q12(0x2000 - age as i32 * 0x200).to_f32(),
            INWARD_TICKS,
        )
    }

    /// Builds the outward sprite started from table entry `index`.
    fn outward(&self, index: usize) -> EffectOperation {
        let angles = ROTATIONS.get(index).cloned().unwrap_or((0, 0));
        // Native velocity is trunc(rotated / 21).
        let velocity = direction(angles) / 21;
        let sprite = SpriteRecipe {
            assets: SpriteChoice::Fixed(OUTWARD),
            color: SpriteColor::Steps(&OUTWARD_COLORS),
            anchor: EffectAnchor::saved(CENTER).unshifted(),
            // The Q12 scale is random in 0x400..=0x1fff.
            scale: SpriteScale::UniformRange {
                min: Q12(1024).to_f32(),
                max: Q12(8191).to_f32(),
            },
            ..SpriteRecipe::DEFAULT
        };
        self.traveler(sprite, IVec3::ZERO, velocity, |_| 1.0, OUTWARD_TICKS)
    }

    /// Builds the two explosions started on an explosion age.
    fn explosions(&self) -> EffectOperation {
        // Each native axis adds random % 2600 - 1300 to the center.
        let height = self.radius as f32 * BATTLE_SCALE;
        let near = 1300.0 * BATTLE_SCALE;
        let far = 1299.0 * BATTLE_SCALE;
        EffectOperation::ParticleBurst(ParticleRecipe {
            sprite: SpriteRecipe {
                assets: SpriteChoice::Fixed(EXPLOSION),
                anchor: EffectAnchor::saved(CENTER).unshifted(),
                // The Q12 scale is 0x1800.
                scale: SpriteScale::uniform(1.5),
                ..SpriteRecipe::DEFAULT
            },
            count: 2,
            distribution: ParticleDistribution::Independent {
                // Native Y and Z negate in Bevy axes, so the bounds swap sides.
                position: VectorSpread::BoxRange {
                    min: Vec3::new(-near, height - far, -far),
                    max: Vec3::new(far, height + near, near),
                },
                velocity: VectorSpread::Fixed { value: Vec3::ZERO },
            },
            ..ParticleRecipe::DEFAULT
        })
    }

    /// Builds a rotating expansion mesh.
    ///
    /// The Q12 scale grows from zero by `trunc(trunc((d << 12) / divisor) / shift)`
    /// per age; the raw control holds `0x80` before age `hold` and then falls by
    /// 16 per age from `0x80` on that age, multiplying the mesh colors by `2 * control / 255`.
    fn ring(&self, ring: &Ring) -> EffectOperation {
        let diameter = self.radius * 2;
        let growth = Q12::ratio(diameter, ring.divisor).0 / ring.slices;
        let lift = if ring.upper {
            self.height()
        } else {
            Vec3::ZERO
        };
        let samples = (0..ring.ticks)
            .map(|age| {
                let control = if age < ring.hold {
                    0x80
                } else {
                    0x80 - (age - ring.hold) * 0x10
                };
                let scale = growth * age;
                let scale = if scale > i16::MAX as i32 {
                    0x7000
                } else {
                    scale
                };
                MeshSample {
                    transform: Transform {
                        translation: lift,
                        rotation: euler_yxz(IVec3::new(0, ring.yaw + ring.step * age, 0)),
                        scale: Vec3::splat(Q12(scale).to_f32()),
                    },
                    display_mix: color::keep(color::modulation(control)),
                    ..MeshSample::IDENTITY
                }
            })
            .collect::<Vec<_>>();
        EffectOperation::Mesh(MeshRecipe {
            mesh: ring.mesh,
            anchor: EffectAnchor::saved(CENTER),
            animation: MeshAnimation::Samples(samples.into()),
            ..MeshRecipe::DEFAULT
        })
    }

    /// Builds the expansion burst's ground quad, rotating meshes and upper sprite.
    fn burst(&self) -> Vec<EffectOperation> {
        let diameter = self.radius * 2;
        // The Q12 scale steps are trunc(d * 4096 / 0x1b00) for the ground sprite
        // and trunc(d * 4096 / 0x2400) for the upper sprite.
        let ground_step = Q12::ratio(diameter, 0x1b00).0;
        let upper_step = Q12::ratio(diameter, 0x2400).0;
        let samples = (0..BURST_TICKS)
            .map(|age| MeshSample {
                transform: Transform {
                    translation: Vec3::ZERO,
                    // Native X angle 0x400 lays the quad flat on the ground.
                    rotation: euler_yxz(IVec3::new(0x400, 0, 0)),
                    scale: Vec3::splat(Q12(ground_step * age as i32).to_f32()),
                },
                display_mix: color::keep(burst_intensity(age)),
                ..MeshSample::IDENTITY
            })
            .collect::<Vec<_>>();
        let mut operations = vec![EffectOperation::Mesh(MeshRecipe {
            mesh: GROUND,
            texture: MeshTexture::Image(TextureAssetId(0)),
            anchor: EffectAnchor::saved(CENTER),
            animation: MeshAnimation::Samples(samples.into()),
            ..MeshRecipe::DEFAULT
        })];
        operations.extend(RINGS.iter().map(|ring| self.ring(ring)));
        let sprite = SpriteRecipe {
            assets: SpriteChoice::Fixed(LAYER),
            color: SpriteColor::Steps(&BURST_COLORS),
            // The sprite sits d >> 3 native units toward the camera.
            anchor: EffectAnchor {
                radial: AnchorRadial::Fixed {
                    distance: -((diameter >> 3) as f32) * BATTLE_SCALE,
                },
                ..EffectAnchor::saved(CENTER)
            },
            ..SpriteRecipe::DEFAULT
        };
        operations.push(self.traveler(
            sprite,
            IVec3::ZERO,
            IVec3::ZERO,
            |age| Q12(upper_step * age as i32).to_f32(),
            BURST_TICKS,
        ));
        operations
    }
}

impl EffectBehavior for Flare {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut operations = Vec::new();
        if age == 0 {
            let recipient = context
                .recipient_points
                .get(RECIPIENT)
                .cloned()
                .flatten()
                .context("flare requires the recipient's attachment")?;
            // Native radius min(size + 0x200, 0x76c); the extent converts back from Bevy units.
            self.radius = ((recipient.extent / BATTLE_SCALE) as i32 + 0x200).min(0x76c);
            operations.push(EffectOperation::CaptureAnchor {
                slot: AnchorSlot(CENTER),
                anchor: EffectAnchor::recipient(PointSelection::Attachment(0)).ground(),
            });
            // The tint weight reaches zero on age 70.
            operations.push(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned((0..70).map(tint).collect()),
                    color: Vec3::new(color::flat(32), 0.0, 0.0),
                },
                target: ArenaTarget::Mix,
            });
        }
        let sound = match age {
            0 => Some(0x174),
            24 => Some(0x175),
            45 => Some(0x176),
            _ => None,
        };
        if let Some(sound) = sound {
            operations.push(EffectOperation::sound(SoundRecipe::at(
                sound,
                EffectAnchor::saved(CENTER),
            )));
        }
        if age <= LAST_INWARD {
            operations.push(self.inward(age as usize));
        }
        if (EXPLOSION_AGES.0..=EXPLOSION_AGES.1).contains(&age) {
            operations.push(self.explosions());
        }
        if age == BURST_AGE {
            operations.extend(self.burst());
        }
        if (OUTWARD_AGES.0..=OUTWARD_AGES.1).contains(&age) {
            // Four sprites follow table entries 0..=43 in order.
            let first = (age - OUTWARD_AGES.0) as usize * 4;
            for index in first..first + 4 {
                operations.push(self.outward(index));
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
