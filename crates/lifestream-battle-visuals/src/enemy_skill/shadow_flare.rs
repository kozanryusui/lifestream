//! Defines Shadow Flare's dark sprites that converge on the recipient and burst outward.
//!
//! [`ShadowFlare`] plays the effect on the first result recipient. Its radius
//! `r = min(extent + 512, 1900)` native units sets the height of the center
//! above the ground and the size of the expanding layers. All `EXP_1` sprites
//! use paths computed at birth with the integer motion of the source. Ages
//! below are effect ages; the inner emitter starts on age 8.
//!
//! The stage fades through black while a backdrop replaces it: the backdrop
//! rises from black to white, holds white and falls toward black again. Every
//! actor darkens toward black in front of it, and the actor shadows fade with
//! the actors. On ages 8..=84 the effect leaves the actor fade, so a pulsing
//! status changes the darkness of its actor by `0x80` per frame. The backdrop
//! covers logical viewport rows 0..180 behind every model. Those rows reach
//! past the bottom of the original scene viewport, so the backdrop extends to
//! the bottom of the view.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Starts the stage fade and the actor fade toward black; hides the selection pointer of every actor through age 92. |
//! | 0..=7 | The stage and the actors darken by Q12 `0x200` per frame. |
//! | 8 | Saves the ground point below the recipient's first attachment; plays sound `0x174`. |
//! | 8..=25 | Starts an inward sprite on each age; it flies from 5200 native units toward the center for 8 frames. |
//! | 9 | Hides the stage behind the backdrop, which rises to white through age 19. |
//! | 32 | Plays sound `0x175`. |
//! | 33..=44 | Starts two explosions on each age within 1300 native units of the center. |
//! | 52 | Starts the expanding ground quad and the expanding `EXP_2` sprite for 31 frames. |
//! | 53 | Plays sound `0x176`. |
//! | 54..=64 | Starts eight outward sprites on each age for 15 frames. |
//! | 73 | Reveals every result. |
//! | 80..=85 | The backdrop falls toward black. |
//! | 85..=92 | The actors turn black, then brighten by Q12 `0x200` per frame; the stage shows again from age 86 and brightens. |
//! | 93 | Returns; the stage and the actors show their ordinary colors. |
//!
//! # Differences
//!
//! - The inward sprites use the sprite color that the last outward sprite of
//!   an earlier cast left, nearly black after the first cast. Lifestream draws
//!   them with neutral color, as on the first cast (state left by other casts).

use crate::native::world_float;
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::recipe::StageRamp;
use lifestream_fixed::Q12;

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::rotation::{euler_xyz, euler_yxz};
use lifestream_battle::authoring::{
    asset::{EffectAsset, QuadSource, SpriteFrames, SpriteSource, SpriteTextures, TextureSource},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ActorFadeRecipe, ActorGroup, ActorLease, ActorLeaseKind, AnchorRadial, AnchorSlot,
        ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, FadeActors, FadeWrite,
        MeshAnimation, MeshAssetId, MeshRecipe, MeshSample, MeshTexture, ParticleDistribution,
        ParticleIntegrator, ParticleRecipe, PointSelection, RadialSample, SoundRecipe, SpriteAngle,
        SpriteAssetId, SpriteChoice, SpriteColor, SpriteRecipe, SpriteSample, SpriteScale,
        SpriteTrack, StageCoincident, StageSelection, TextureAssetId, TrackPlane, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_render::model::ModelDepth;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, sync::Arc};

/// Declares the `sflea` sprite banks, the ground quad and the dispatch entry.
pub(crate) static SHADOW_FLARE: EffectScript = EffectScript {
    name: "shadow-flare",
    // Descriptor flags 0x2a38 and 0x3838 draw half transparent.
    assets: &[
        EffectAsset::Sprite(SpriteSource::new(
            INWARD.0,
            "ff7/data/battle/blue/sflea/exp_1.s",
            SpriteTextures::Single("ff7/data/battle/blue/sflea/flea_4.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Half,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            EXPLOSION.0,
            "ff7/data/battle/blue/sflea/exp_1.s",
            SpriteTextures::Single("ff7/data/battle/blue/sflea/flea_4.tex"),
            SpriteFrames::Indices(&[7, 5, 3, 1, 0, 0, 1, 2, 3, 4, 6, 7]),
            EffectBlend::Half,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            OUTWARD.0,
            "ff7/data/battle/blue/sflea/exp_1.s",
            SpriteTextures::Single("ff7/data/battle/blue/sflea/flea_4.tex"),
            // Outward sprites select group 7 - (age >> 1).
            SpriteFrames::Indices(&[7, 7, 6, 6, 5, 5, 4, 4, 3, 3, 2, 2, 1, 1, 0]),
            EffectBlend::Half,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            LAYER.0,
            "ff7/data/battle/blue/sflea/exp_2.s",
            SpriteTextures::Single("ff7/data/battle/blue/sflea/flea_3.tex"),
            // Group 0 through age 5, then one group more per age up to group 15.
            SpriteFrames::Indices(&[
                0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 15, 15, 15,
                15, 15, 15, 15, 15, 15, 15,
            ]),
            EffectBlend::Half,
        )),
        // Native corners (±288, ±288, 0) give a 576-unit square, 5.76 world units at scale 1.
        EffectAsset::Quad(QuadSource {
            asset: MeshAssetId(0),
            size: Vec2::splat(576.0 * BATTLE_SCALE),
            uv: Rect {
                min: Vec2::ZERO,
                max: Vec2::ONE,
            },
            cells: UVec2::ONE,
            wave: None,
            blend: EffectBlend::Half,
            depth: ModelDepth::Automatic,
        }),
        EffectAsset::Texture(TextureSource {
            asset: TextureAssetId(0),
            texture: "ff7/data/battle/blue/sflea/flea_5.tex",
            palette: 0,
        }),
    ],
    entries: &EffectScriptEntry::start(&ShadowFlare { radius: 0 }),
};

/// Plays the converging, exploding and outward sprites at the first recipient, then reveals every result.
///
/// Action bindings must supply at least one result recipient with an attachment.
#[derive(Clone, Copy)]
struct ShadowFlare {
    /// Effect radius `r` in native units, captured on age 8.
    radius: i32,
}

/// Defines the inward sprite bank.
const INWARD: SpriteAssetId = SpriteAssetId(0);

/// Defines the explosion sprite bank.
const EXPLOSION: SpriteAssetId = SpriteAssetId(1);

/// Defines the outward sprite bank.
const OUTWARD: SpriteAssetId = SpriteAssetId(2);

/// Defines the expanding `EXP_2` sprite bank.
const LAYER: SpriteAssetId = SpriteAssetId(3);

/// Defines the recipient branch that owns the saved center.
const RECIPIENT: usize = 0;

/// Defines the slot of the ground point below the recipient's first attachment.
const CENTER: usize = 0;

/// Defines the age on which the inner emitter starts.
const EMITTER_AGE: u32 = 8;

/// Defines the first and last ages that start an inward sprite.
const INWARD_AGES: (u32, u32) = (8, 25);

/// Defines the inward sprite display duration in battle frames: they draw ages 0..=7.
const INWARD_TICKS: usize = 8;

/// Defines the first and last ages that start two explosions.
const EXPLOSION_AGES: (u32, u32) = (33, 44);

/// Defines the age that starts the expanding layers.
const LAYER_AGE: u32 = 52;

/// Defines the expanding layer display duration in battle frames: they draw ages 0..=30.
const LAYER_TICKS: usize = 31;

/// Defines the first and last ages that start eight outward sprites.
const OUTWARD_AGES: (u32, u32) = (54, 64);

/// Defines the outward sprite display duration in battle frames: they draw ages 0..=14.
const OUTWARD_TICKS: usize = 15;

/// Defines the age that reveals the results.
const REVEAL_AGE: u32 = 73;

/// Defines the return age, on which the stage and actor fades end.
const RETURN_AGE: u32 = 93;

/// Defines the age on which the backdrop replaces the stage.
const BACKDROP_AGE: u32 = 9;

/// Defines the backdrop duration in battle frames: it shows on ages 9..=85.
const BACKDROP_TICKS: i32 = 77;

/// Darkens the stage to Q12 `0x1000` in eight frames, holds and lightens it from age 85 by `0x200` per frame.
const DARKNESS: StageRamp = StageRamp {
    delay: 0,
    rise_step: 0x200 << 16,
    rise_frames: 8,
    hold: 0x1000,
    fall_age: 85,
    fall_from: 0x1000 << 16,
    fall_step: 0x200 << 16,
};

/// Returns the actor fade word write on `age`.
///
/// The Q12 word rises by `0x200` per frame before age 8 and stays at
/// `7 * 0x200 = 0xe00` through age 84, where a pulsing status steps it. From
/// age 85 it restarts at `0x1000` and loses `0x200` per frame.
fn actor_fade(age: i32) -> FadeWrite {
    match age {
        0..8 => FadeWrite::Set((age * 0x200) as i16),
        8..85 => FadeWrite::Hold,
        _ => FadeWrite::Set((0x1000 - (age - 85) * 0x200).max(0) as i16),
    }
}

/// Returns the backdrop white level on backdrop frame `frame`, in `0..=1`.
///
/// The Q12 level rises by 409 per frame before frame 10, holds `0x1000` through
/// frame 70 and then falls by 682 per frame.
fn backdrop(frame: i32) -> f32 {
    let level = match frame {
        0..10 => frame * 409,
        10..71 => 0x1000,
        _ => (0x1000 - (frame - 71) * 682).max(0),
    };
    Q12(level).to_f32()
}

/// Defines the native length of the rotated sprite vector `(5200, 0, 0)`.
const REACH: f32 = 5200.0;

/// Lists the X and Y angles, in units of `0x1000` per turn, that direct the inward and outward sprites.
pub(crate) const ROTATIONS: [(i32, i32); 48] = [
    (0, 0),
    (-800, 1500),
    (-420, 3000),
    (200, 500),
    (-550, 1000),
    (310, 1900),
    (540, 4000),
    (-190, 3300),
    (-650, 3100),
    (40, 1300),
    (-140, 440),
    (230, 2100),
    (-240, 2810),
    (350, 600),
    (-430, 100),
    (630, 2300),
    (-210, 2700),
    (-720, 230),
    (190, 2000),
    (450, 1200),
    (-310, 3800),
    (620, 800),
    (-390, 2500),
    (230, 150),
    (-260, 300),
    (520, 1100),
    (-610, 3130),
    (390, 2600),
    (-730, 900),
    (510, 1450),
    (-490, 1650),
    (360, 2400),
    (40, 1650),
    (125, 390),
    (-225, 3250),
    (325, 2150),
    (-455, 880),
    (-825, 2950),
    (15, 1300),
    (300, 20),
    (-515, 1950),
    (-325, 2360),
    (85, 3950),
    (-675, 550),
    (410, 1850),
    (-755, 3550),
    (-495, 2730),
    (175, 850),
];

/// Returns the outward sprite colors: native RGB 128 through age 7, then `128 - (age - 8) * 21`.
///
/// Sprite rendering doubles native channels below 128, so 107..2 display as 214..4 of 255.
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

/// Returns the expanding `EXP_2` sprite colors in sprite age order.
///
/// Native RGB is 128 through age 22, then `128 - (age - 22) * 16`, which
/// reaches 0 on age 30.
const fn layer_colors() -> [Vec4; LAYER_TICKS] {
    let mut colors = [Vec4::ONE; LAYER_TICKS];
    let mut age = 0;
    while age < LAYER_TICKS {
        // Raw values above 128 on ages before 22 also saturate to the texture color.
        let intensity = color::modulation(128 - (age as i32 - 22) * 16);
        colors[age] = Vec4::new(intensity, intensity, intensity, 1.0);
        age += 1;
    }
    colors
}

/// Lists the expanding `EXP_2` sprite colors in sprite age order.
static LAYER_COLORS: [Vec4; LAYER_TICKS] = layer_colors();

/// Returns the expanding layer scales for a Q12 `step`, one per layer age.
///
/// Each age draws before the scale grows. The scale is a signed 16-bit Q12
/// value: a sum above `0x7fff` wraps negative, and a negative scale becomes
/// `0x7000`. Large radii therefore reach `0x7000` again and again late in the layer.
fn layer_scales(step: i32) -> [f32; LAYER_TICKS] {
    let step = i16::try_from(step).unwrap_or(i16::MAX);
    let mut scales = [0.0; LAYER_TICKS];
    let mut scale: i16 = 0;
    for sample in &mut scales {
        *sample = Q12(i32::from(scale)).to_f32();
        scale = scale.wrapping_add(step);
        if scale < 0 {
            scale = 0x7000;
        }
    }
    scales
}

/// Returns the native offset of the vector `(5200, 0, 0)` rotated by native X and Y angles.
///
/// The rotation runs in Bevy axes and converts back with `(x, -y, -z)`; native
/// integer math truncates the result toward zero.
pub(crate) fn direction(angles: (i32, i32)) -> IVec3 {
    let rotated = euler_xyz(IVec3::new(angles.0, angles.1, 0)) * Vec3::new(REACH, 0.0, 0.0);
    Vec3::new(rotated.x, -rotated.y, -rotated.z).as_ivec3()
}

impl ShadowFlare {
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
        // The center lies r native units above the ground point.
        let height = Vec3::new(0.0, self.radius as f32 * BATTLE_SCALE, 0.0);
        let path: Vec<Vec3> = (0..ticks)
            .map(|age| height + world_float(start + velocity * age as i32))
            .collect();
        let samples: Vec<SpriteSample> = (0..ticks)
            .map(|age| SpriteSample {
                offset: Vec2::ZERO,
                scale: Vec2::splat(scales(age)),
                roll: 0.0,
                radial: RadialSample::Offset { distance: 0.0 },
            })
            .collect();
        let origin = path.first().cloned().unwrap_or(height);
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
        // The Q12 scale starts at 8192 and falls by 512 per frame.
        self.traveler(
            sprite,
            start,
            velocity,
            |age| Q12(8192 - age as i32 * 512).to_f32(),
            INWARD_TICKS,
        )
    }

    /// Builds an outward sprite directed by native X and Y angles.
    fn outward(&self, angles: (i32, i32)) -> EffectOperation {
        // Native velocity is trunc(rotated / 21).
        let velocity = direction(angles) / 21;
        let sprite = SpriteRecipe {
            assets: SpriteChoice::Fixed(OUTWARD),
            color: SpriteColor::Steps(&OUTWARD_COLORS),
            anchor: EffectAnchor::saved(CENTER).unshifted(),
            // The Q12 scale is 1024 + random % 7168.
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
                // The Q12 scale is 6144.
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

    /// Builds the expanding ground quad and the expanding `EXP_2` sprite.
    fn layers(&self) -> [EffectOperation; 2] {
        let diameter = self.radius * 2;
        // The Q12 scale steps are trunc(2r * 4096 / 6912) for the quad and
        // trunc(2r * 4096 / 9216) for the sprite.
        let quad_scales = layer_scales(Q12::ratio(diameter, 6912).0);
        let sprite_scales = layer_scales(Q12::ratio(diameter, 9216).0);
        let samples = quad_scales
            .iter()
            .enumerate()
            .map(|(age, scale)| MeshSample {
                transform: Transform {
                    translation: Vec3::ZERO,
                    // Native X angle 0x400 lays the quad flat on the ground.
                    rotation: euler_yxz(IVec3::new(0x400, 0, 0)),
                    scale: Vec3::splat(*scale),
                },
                // Native RGB follows the expanding sprite colors.
                display_mix: color::keep(color::modulation(128 - (age as i32 - 22) * 16)),
                ..MeshSample::IDENTITY
            })
            .collect::<Vec<_>>();
        let quad = EffectOperation::Mesh(MeshRecipe {
            mesh: MeshAssetId(0),
            texture: MeshTexture::Image(TextureAssetId(0)),
            anchor: EffectAnchor::saved(CENTER),
            animation: MeshAnimation::Samples(samples.into()),
            ..MeshRecipe::DEFAULT
        });
        let sprite = SpriteRecipe {
            assets: SpriteChoice::Fixed(LAYER),
            color: SpriteColor::Steps(&LAYER_COLORS),
            // The sprite sits (2r >> 3) native units toward the camera.
            anchor: EffectAnchor {
                radial: AnchorRadial::Fixed {
                    distance: -((diameter >> 3) as f32) * BATTLE_SCALE,
                },
                ..EffectAnchor::saved(CENTER)
            },
            ..SpriteRecipe::DEFAULT
        };
        let sprite = self.traveler(
            sprite,
            IVec3::ZERO,
            IVec3::ZERO,
            |age| sprite_scales.get(age).cloned().unwrap_or(0.0),
            LAYER_TICKS,
        );
        [quad, sprite]
    }
}

impl EffectBehavior for ShadowFlare {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut operations = Vec::new();
        if age == EMITTER_AGE {
            let recipient = context
                .recipient_points
                .get(RECIPIENT)
                .cloned()
                .flatten()
                .context("shadow flare requires the recipient's attachment")?;
            // Native radius min(size + 512, 1900); the extent converts back from Bevy units.
            self.radius = ((recipient.extent / BATTLE_SCALE) as i32 + 512).min(1900);
            operations.push(EffectOperation::CaptureAnchor {
                slot: AnchorSlot(CENTER),
                anchor: EffectAnchor::recipient(PointSelection::Attachment(0)).ground(),
            });
        }
        if age == 0 {
            operations.push(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(DARKNESS.weights(RETURN_AGE)),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Mix,
            });
            operations.push(EffectOperation::ActorFade {
                actors: FadeActors::All,
                fade: ActorFadeRecipe {
                    writes: Cow::Owned((0..RETURN_AGE as i32).map(actor_fade).collect()),
                    color: Vec3::ZERO,
                },
            });
            // The fade fields stay held until the return age restores them.
            operations.push(EffectOperation::LeaseActors {
                kind: ActorLeaseKind::HidePointer,
                lease: ActorLease {
                    selection: StageSelection::Group(ActorGroup::All),
                    coincident: StageCoincident::Exclude,
                    ticks: RETURN_AGE as u16,
                },
            });
        }
        if age == BACKDROP_AGE {
            // The thirty six-row strips cover logical columns 0..319 and rows 0..180.
            operations.push(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned((0..BACKDROP_TICKS).map(backdrop).collect()),
                    color: Vec3::ONE,
                },
                target: ArenaTarget::Backdrop {
                    extent: UVec2::new(319, 180),
                    depth: None,
                },
            });
        }
        let sound = match age {
            EMITTER_AGE => Some(0x174),
            32 => Some(0x175),
            53 => Some(0x176),
            _ => None,
        };
        if let Some(sound) = sound {
            operations.push(EffectOperation::sound(SoundRecipe::at(
                sound,
                EffectAnchor::saved(CENTER),
            )));
        }
        if (INWARD_AGES.0..=INWARD_AGES.1).contains(&age) {
            operations.push(self.inward((age - INWARD_AGES.0) as usize));
        }
        if (EXPLOSION_AGES.0..=EXPLOSION_AGES.1).contains(&age) {
            operations.push(self.explosions());
        }
        if age == LAYER_AGE {
            operations.extend(self.layers());
        }
        if (OUTWARD_AGES.0..=OUTWARD_AGES.1).contains(&age) {
            // Four sprites follow table entries 0..=43 in order; four more use
            // random X and Y angles in 0..0x1000.
            let first = (age - OUTWARD_AGES.0) as usize * 4;
            for index in first..first + 4 {
                let angles = ROTATIONS.get(index).cloned().unwrap_or((0, 0));
                operations.push(self.outward(angles));
            }
            for _ in 0..4 {
                let angles = (
                    context.random.random_range(0..0x1000),
                    context.random.random_range(0..0x1000),
                );
                operations.push(self.outward(angles));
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
