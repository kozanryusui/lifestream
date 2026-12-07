//! Defines Life, whose angel descends while light particles fall.
//!
//! [`Life`] shows the `ANGELDAT` angel above a center and emits
//! `SEFFECT1` atlas particles around it. The recipient count selects the
//! center and the particle family:
//!
//! | Recipients | Center | Particles |
//! | --- | --- | --- |
//! | One | X/Z of the recipient's first attachment, height of attachment 10 raised by native `0x1c0` | Two per age 18..=28 in native X/Z `[-r, r - 1]`, falling with damped speed. `r = min(extent + 0xe0, 0x3b6)`. |
//! | Several | Recipients' center on the ground, raised by native `0x620` | Sixteen per age 18..=21, thrown outward with radius `0xa80..0xc3f` and falling back. |
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x17e` panned to the recipients' center and captures the center frame with the source's facing. |
//! | 1 | Shows the angel native `0x2a0` above the center, turned by a half turn (native yaw `0x800`) from the frame; it descends native 42 per frame on ages 2..=16. |
//! | 18..=28 | Starts the particles of the selected family. |
//! | 32 | Hides the angel. |
//! | 40 | Reveals every result. |
//! | 45 | Returns; particle tails continue. |
//!
//! # Differences
//!
//! - Multiple-recipient particles retire when they rise above the ground plane
//!   in the game. They do not reach it within their 15 frames for the shipped
//!   center height, so Lifestream draws all 15 frames.
//! - The particle palette is a request word that enemy effect `0x90` changes
//!   and Life does not restore. Lifestream selects the palette per entry.

use crate::native::{velocity, world_float};
use lifestream_fixed::Q12;

use lifestream_battle::authoring::asset::{palette_row, EffectBlend};
use lifestream_battle::authoring::{
    asset::{AtlasSource, AtlasVariant, EffectAsset, ModelSource},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorRadial, AnchorSlot, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe,
        FrameSlot, ModelAssetId, ModelRecipe, ModelSlot, MotionFacing, MotionPath, MotionPhase,
        ParticleDistribution, ParticleIntegrator, ParticleRecipe, PointSelection, SoundPlacement,
        SoundRecipe, SpriteAssetId, SpriteChoice, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_render::model::ModelDepth;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, f32::consts::PI};

/// Declares the angel package and the light particle atlas.
const ASSETS: &[EffectAsset] = &[
    EffectAsset::Model(ModelSource {
        asset: ModelAssetId(0),
        prefix: "ff7/data/battle/angeldat",
    }),
    EffectAsset::Atlas(AtlasSource {
        texture: "ff7/data/battle/seffect1.tex",
        blend: EffectBlend::Additive,
        depth: ModelDepth::Automatic,
        // Native corner (-16, -16) and extent 31 multiply by 8 * 0.01.
        origin: Vec2::new(-1.28, 1.28),
        size: Vec2::splat(2.48),
        uv_size: Vec2::new(30.0, 30.0),
        variants: &[
            AtlasVariant {
                asset: SINGLE_LIGHT,
                // U is (age & 7) * 32 on ages 0..=10 with V 64.
                frames: &[
                    [0, 64],
                    [32, 64],
                    [64, 64],
                    [96, 64],
                    [128, 64],
                    [160, 64],
                    [192, 64],
                    [224, 64],
                    [0, 64],
                    [32, 64],
                    [64, 64],
                ],
            },
            AtlasVariant {
                asset: SPREAD_LIGHT,
                // U is (age >> 1) * 32 on ages 0..=14 with V 64.
                frames: &[
                    [0, 64],
                    [0, 64],
                    [32, 64],
                    [32, 64],
                    [64, 64],
                    [64, 64],
                    [96, 64],
                    [96, 64],
                    [128, 64],
                    [128, 64],
                    [160, 64],
                    [160, 64],
                    [192, 64],
                    [192, 64],
                    [224, 64],
                ],
            },
        ],
        palettes: &[LIFE_PALETTE, ENEMY_PALETTE],
    }),
];

/// Declares the Life spell entry.
pub(crate) static LIFE: EffectScript = EffectScript {
    name: "aleiz",
    assets: ASSETS,
    entries: &EffectScriptEntry::start(&Life {
        palette: LIFE_PALETTE,
    }),
};

/// Declares the enemy entry, which selects the second particle palette.
pub(crate) static LIFE_ENEMY: EffectScript = EffectScript {
    name: "aleiz",
    assets: ASSETS,
    entries: &EffectScriptEntry::start(&Life {
        palette: ENEMY_PALETTE,
    }),
};

/// Plays the angel and the light particles and reveals every result at age 40.
#[derive(Clone, Copy)]
struct Life {
    /// Definition-owned atlas palette row of every particle.
    palette: u8,
}

/// Defines the eleven-frame atlas sequence of single-recipient particles.
const SINGLE_LIGHT: SpriteAssetId = SpriteAssetId(0);

/// Defines the fifteen-frame atlas sequence of multiple-recipient particles.
const SPREAD_LIGHT: SpriteAssetId = SpriteAssetId(1);

/// Selects the Life palette row.
const LIFE_PALETTE: u8 = palette_row(0x78c7);

/// Selects the enemy palette row.
const ENEMY_PALETTE: u8 = palette_row(0x7947);

/// Identifies the center frame, which takes the source's facing.
const FRAME: usize = 0;

/// Identifies the saved center in world axes.
const CENTER: usize = 0;

/// Identifies the saved recipient point that supplies the single-recipient center's world X/Z.
const HORIZONTAL: usize = 1;

/// Identifies the saved recipient point that supplies the single-recipient center's world Y.
const HEIGHT: usize = 2;

/// Defines the age that shows the angel.
const ANGEL_AGE: u32 = 1;

/// Defines the angel's visible duration in battle frames: it hides on age 32.
const ANGEL_TICKS: u16 = 31;

/// Defines the age that reveals every result.
const REVEAL_AGE: u32 = 40;

/// Defines the age on which the root flow returns.
const RETURN_AGE: u32 = 45;

/// Builds a particle that follows native `path` offsets from the center at Q12 `scale`.
///
/// The particle sits `scale >> 4` native units toward the camera.
fn particle(asset: SpriteAssetId, palette: u8, scale: i32, path: Vec<Vec3>) -> EffectOperation {
    let origin = path.first().cloned().unwrap_or(Vec3::ZERO);
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            assets: SpriteChoice::Fixed(asset),
            palettes: SpriteChoice::Fixed(palette),
            anchor: EffectAnchor {
                radial: AnchorRadial::Fixed {
                    distance: -((scale >> 4) as f32) * BATTLE_SCALE,
                },
                ..EffectAnchor::saved(CENTER)
            },
            scale: SpriteScale::uniform(Q12(scale).to_f32()),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: origin },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::Path(path.into()),
        ..ParticleRecipe::DEFAULT
    })
}

impl Life {
    /// Returns the Q12 particle scale `(random % 0xc00 + 0xa00) * 0x22aa >> 12`.
    fn scale(context: &mut EffectContext) -> i32 {
        Q12(0x22aa).mul(context.random.random_range(0..0xc00) + 0xa00)
    }

    /// Builds a falling particle within native radius `radius` of the center.
    ///
    /// Native Y starts `201..=300` above the center. The downward speed starts at
    /// `radius / 6 + 0..=99` and loses `speed >> 3` after each of the 11 frames.
    fn falling(&self, context: &mut EffectContext, radius: i32) -> EffectOperation {
        let scale = Self::scale(context);
        let mut position = IVec3::new(
            context.random.random_range(-radius..radius),
            context.random.random_range(-300..-200),
            context.random.random_range(-radius..radius),
        );
        let mut speed = radius / 6 + context.random.random_range(0..100);
        let mut path = Vec::with_capacity(11);
        for _ in 0..11 {
            path.push(world_float(position));
            position.y += speed;
            speed -= speed >> 3;
        }
        particle(SINGLE_LIGHT, self.palette, scale, path)
    }

    /// Builds a particle thrown outward from the center.
    ///
    /// The X/Z velocity is `radius * direction / 16` with radius `0xa80..=0xc3f`
    /// and a Q12 unit direction. Native Y velocity starts at `-309..=-250`; the
    /// downward acceleration `0x620 / 24` loses `accel >> 4` after each of the 15 frames.
    fn thrown(&self, context: &mut EffectContext) -> EffectOperation {
        let scale = Self::scale(context);
        let direction = Vec2::new(
            context.random.random_range(-2048..2048) as f32,
            context.random.random_range(-2048..2048) as f32,
        )
        .normalize_or(Vec2::X);
        let radius = 0xa80 + context.random.random_range(0..0x1c0);
        let mut velocity = IVec3::new(
            Q12::from_f32_trunc(direction.x).mul(radius) / 16,
            context.random.random_range(-309..-249),
            Q12::from_f32_trunc(direction.y).mul(radius) / 16,
        );
        let mut accel = 0x620 / 24;
        let mut position = IVec3::ZERO;
        let mut path = Vec::with_capacity(15);
        for _ in 0..15 {
            path.push(world_float(position));
            position += velocity;
            velocity.y += accel;
            accel -= accel >> 4;
        }
        particle(SPREAD_LIGHT, self.palette, scale, path)
    }
}

impl EffectBehavior for Life {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let single = context.recipients == 1;
        let mut operations = Vec::new();
        if age == 0 {
            // The sound plays on the root branch, so a single recipient's
            // Life branch does not own it.
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe {
                    sound: 0x17e,
                    placement: SoundPlacement::Recipients,
                }))?;
            let heading = FrameHeading::FacingOf(EffectAnchor::source(PointSelection::Placement));
            let frame = if single {
                operations.push(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(HORIZONTAL),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                });
                operations.push(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(HEIGHT),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(10)),
                });
                // Native Y - 0x1c0 raises the center by 4.48 world units.
                FrameRecipe {
                    slot: FrameSlot(FRAME),
                    origin: EffectAnchor::split(HORIZONTAL, HEIGHT),
                    axes: Vec3::ONE,
                    heading,
                    offset: Vec3::new(0.0, 0x1c0 as f32 * BATTLE_SCALE, 0.0),
                    reach: None,
                    floor: false,
                }
            } else {
                // Native Y -0x620 places the center 15.68 world units above the ground.
                FrameRecipe {
                    slot: FrameSlot(FRAME),
                    origin: EffectAnchor::INVOCATION,
                    axes: Vec3::new(1.0, 0.0, 1.0),
                    heading,
                    offset: Vec3::new(0.0, 0x620 as f32 * BATTLE_SCALE, 0.0),
                    reach: None,
                    floor: false,
                }
            };
            operations.push(EffectOperation::CaptureFrame(frame));
            operations.push(EffectOperation::CaptureAnchor {
                slot: AnchorSlot(CENTER),
                anchor: EffectAnchor::frame(FRAME, Vec3::ZERO),
            });
        }
        if age == ANGEL_AGE {
            // Native Y +42 per battle frame points down.
            let descent = MotionPhase {
                ticks: 15,
                travel: 0.0,
                velocity: velocity(IVec3::new(0, 42, 0)),
                acceleration: Vec3::ZERO,
            };
            let hold = MotionPhase {
                ticks: ANGEL_TICKS - 15,
                velocity: Vec3::ZERO,
                ..descent.clone()
            };
            // Native Y -0x2a0 raises the angel 6.72 world units above the center.
            let anchor =
                EffectAnchor::frame(FRAME, Vec3::new(0.0, 0x2a0 as f32 * BATTLE_SCALE, 0.0));
            operations.push(EffectOperation::Model(ModelRecipe {
                asset: ModelAssetId(0),
                slot: ModelSlot(0),
                ticks: ANGEL_TICKS,
                anchor: anchor.clone(),
                // Native yaw `0x800` is a half turn from the source's facing.
                transform: Transform::from_rotation(Quat::from_rotation_y(PI)),
                motion: Some(MotionPath {
                    target: anchor,
                    offset: Vec3::ZERO,
                    facing: MotionFacing::Fixed,
                    phases: Cow::Owned(vec![descent, hold]),
                }),
                ..ModelRecipe::DEFAULT
            }));
        }
        if single && (18..=28).contains(&age) {
            let extent = context
                .recipient_points
                .first()
                .cloned()
                .flatten()
                .context("life requires the recipient's attachment")?
                .extent;
            // Native radius min(extent + 0xe0, 0x3b6); the extent converts back from Bevy units.
            let radius = ((extent / BATTLE_SCALE) as i32 + 0xe0).clamp(1, 0x3b6);
            for _ in 0..2 {
                let operation = self.falling(context, radius);
                operations.push(operation);
            }
        }
        if !single && (18..=21).contains(&age) {
            for _ in 0..16 {
                let operation = self.thrown(context);
                operations.push(operation);
            }
        }
        let mut branch = context.branch(single.then_some(0), 0);
        branch.start_all(operations)?;
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= RETURN_AGE))
    }
}
