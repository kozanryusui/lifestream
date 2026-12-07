//! Defines Big Guard's rising sparkles, turning lights and shield mesh at each recipient.
//!
//! [`BigGuard`] starts a branch per recipient, three frames apart. Each
//! branch uses the radius `r = min(extent + 0xe0, 0x76c)` native units. The
//! Mighty Guard item plays the same definition.
//!
//! # Branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Captures the recipient's first attachment point and facing. |
//! | 1..=43, odd | Starts three `SEFFECT1` sparkles for 8 frames; they rise from random points around the recipient. |
//! | 6, 12, 18 | Starts a turning `LIGHT_1` mesh for 11 frames. |
//! | 26 | Starts the `MYTYG_1` shield in front of the recipient for 17 frames. |
//! | 48 | Reveals the recipient's result. |
//! | 55 | Ends the branch. |
//!
//! The invocation plays sound `0x170` at the recipients' center on age 0.

use crate::native::world_float;
use crate::random::rand15;
use lifestream_battle::authoring::asset::{palette_row, EffectBlend, MeshBlend};
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::rotation::euler_xyz;
use lifestream_battle::authoring::{
    asset::{AtlasSource, AtlasVariant, EffectAsset, MeshSource},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorRadial, AnchorSlot, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe,
        FrameSlot, MeshAnimation, MeshAssetId, MeshRecipe, MeshSample, ParticleDistribution,
        ParticleIntegrator, ParticleRecipe, PointSelection, SoundPlacement, SoundRecipe,
        SpriteAssetId, SpriteChoice, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_fixed::Q12;
use lifestream_render::model::ModelDepth;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;

/// Declares the shield and light meshes, the sparkle atlas and the dispatch entry.
pub(crate) static BIG_GUARD: EffectScript = EffectScript {
    name: "big-guard",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 75 precedes world-unit conversion.
            scale: 75.0,
            ..MeshSource::new(
                SHIELD.0,
                "ff7/data/battle/mytyg_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 100 precedes world-unit conversion.
            scale: 100.0,
            ..MeshSource::new(
                LIGHT.0,
                "ff7/data/battle/blue/mytyg/light_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Atlas(AtlasSource {
            texture: "ff7/data/battle/seffect1.tex",
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
            // Native corner (-16, -16) and extent 31 multiply by 8 * 0.01.
            origin: Vec2::new(-1.28, 1.28),
            size: Vec2::splat(2.48),
            uv_size: Vec2::new(30.0, 30.0),
            // U is age * 32 on row V 64.
            variants: &[AtlasVariant {
                asset: SpriteAssetId(0),
                frames: &[
                    [0, 64],
                    [32, 64],
                    [64, 64],
                    [96, 64],
                    [128, 64],
                    [160, 64],
                    [192, 64],
                    [224, 64],
                ],
            }],
            palettes: &[palette_row(0x7b07)],
        }),
    ],
    entries: &EffectScriptEntry::start(&BIG_GUARD_START),
};

/// Supplies the state cloned at each Big Guard invocation.
static BIG_GUARD_START: BigGuard = BigGuard { radii: Vec::new() };

/// Plays the sparkles, lights and shield at each recipient and reveals its result.
///
/// Action bindings must supply at least one result recipient with an attachment.
#[derive(Clone)]
struct BigGuard {
    /// Radius `r` of each recipient in native units, captured on age 0.
    radii: Vec<i32>,
}

/// Defines the shield mesh.
const SHIELD: MeshAssetId = MeshAssetId(0);

/// Defines the light mesh.
const LIGHT: MeshAssetId = MeshAssetId(1);

/// Starts successive recipient branches three frames apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(3);

/// Defines the frame slot at the recipient's first attachment point.
const FRAME: usize = 0;

/// Defines the slot of the ground point below the recipient's first attachment.
const GROUND: usize = 0;

/// Defines the slot of the recipient's first attachment point.
const POINT: usize = 1;

/// Defines the last branch age that starts sparkles.
const SPARKLE_END: u32 = 43;

/// Defines the sparkle display duration in battle frames: sparkles draw ages 0..=7.
const SPARKLE_TICKS: i32 = 8;

/// Defines the light display duration in battle frames: lights draw ages 0..=10.
const LIGHT_TICKS: i32 = 11;

/// Defines the branch age that starts the shield.
const SHIELD_AGE: u32 = 26;

/// Defines the shield display duration in battle frames: the shield draws ages 0..=16.
const SHIELD_TICKS: i32 = 17;

/// Defines the branch age that reveals the recipient's result.
const REVEAL_AGE: u32 = 48;

/// Defines the branch duration in battle frames.
const BRANCH_TICKS: u32 = 55;

impl BigGuard {
    /// Builds a sparkle at a random point around the recipient for radius `r`.
    fn sparkle(radius: i32, context: &mut EffectContext) -> EffectOperation {
        // X and Z add random % 2r - r to the point; native Y is -(random % r),
        // above the ground and independent of the point's height.
        let offset = IVec3::new(
            context.random.random_range(0..radius * 2) - radius,
            -context.random.random_range(0..radius),
            context.random.random_range(0..radius * 2) - radius,
        );
        // A random value r15 supplies the upward speed 50 + r15 % 90 and the Q12
        // scale ((r15 & 0xfff) + 0x800) * trunc(r * 4096 / 350) >> 12.
        let random = rand15(&mut context.random);
        let speed = 50 + random % 90;
        let scale = Q12((random & 0xfff) + 0x800).mul(Q12::ratio(radius, 350).0);
        let path: Vec<Vec3> = (0..SPARKLE_TICKS)
            .map(|age| {
                let native = offset - IVec3::new(0, speed * age, 0);
                world_float(native)
            })
            .collect();
        let origin = path.first().cloned().unwrap_or(Vec3::ZERO);
        EffectOperation::ParticleBurst(ParticleRecipe {
            sprite: SpriteRecipe {
                assets: SpriteChoice::Fixed(SpriteAssetId(0)),
                palettes: SpriteChoice::Fixed(12),
                // The sparkle sits scale >> 4 native units toward the camera.
                anchor: EffectAnchor {
                    radial: AnchorRadial::Fixed {
                        distance: -((scale >> 4) as f32) * BATTLE_SCALE,
                    },
                    ..EffectAnchor::saved(GROUND)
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

    /// Builds a turning light started on branch age `start` for radius `r`.
    fn light(radius: i32, start: u32, context: &mut EffectContext) -> EffectOperation {
        // The X angle step is 100..=147 and the Y angle starts at that step times the
        // branch age; the Y and Z steps are 20..=67 and -(70..=101) per frame.
        let spin_x = 100 + context.random.random_range(0..0x30);
        let spin = IVec3::new(
            spin_x,
            20 + context.random.random_range(0..0x30),
            -(70 + context.random.random_range(0..0x20)),
        );
        let phase = IVec3::new(0, spin_x * start as i32, 0);
        // The Q12 scale step is trunc(r * 4096 / 2250).
        let growth = Q12::ratio(radius, 2250).0;
        let samples = (0..LIGHT_TICKS)
            .map(|age| {
                // The Q12 black mix is zero through age 1, then (age - 2) * 0x200.
                let mix = Q12((age - 2).max(0) * 0x200).to_f32();
                MeshSample {
                    transform: Transform {
                        translation: Vec3::ZERO,
                        rotation: euler_xyz(phase + spin * age),
                        scale: Vec3::splat(Q12(growth * age).to_f32()),
                    },
                    display_mix: Vec4::new(0.0, 0.0, 0.0, mix.min(1.0)),
                    ..MeshSample::IDENTITY
                }
            })
            .collect::<Vec<_>>();
        EffectOperation::Mesh(MeshRecipe {
            mesh: LIGHT,
            anchor: EffectAnchor::saved(POINT),
            animation: MeshAnimation::Samples(samples.into()),
            ..MeshRecipe::DEFAULT
        })
    }

    /// Builds the shield for radius `r`, `r` native units in front of the recipient.
    fn shield(radius: i32) -> EffectOperation {
        // The Q12 scale step is trunc(r * 4096 / 7000).
        let growth = Q12::ratio(radius, 7000).0;
        let samples = (0..SHIELD_TICKS)
            .map(|age| {
                // Raw intensity is 128 through age 8, then 128 - (age - 8) * 16.
                // Values above 128 on earlier ages also keep the full color.
                let intensity = color::modulation(128 - (age - 8) * 16);
                MeshSample {
                    transform: Transform::from_scale(Vec3::splat(Q12(growth * age).to_f32())),
                    display_mix: color::keep(intensity),
                    ..MeshSample::IDENTITY
                }
            })
            .collect::<Vec<_>>();
        // The native offset Ry(yaw) * (0, 0, -r) is (0, 0, r) in the Bevy facing frame.
        EffectOperation::Mesh(MeshRecipe {
            mesh: SHIELD,
            anchor: EffectAnchor::frame(FRAME, Vec3::new(0.0, 0.0, radius as f32 * BATTLE_SCALE)),
            animation: MeshAnimation::Samples(samples.into()),
            ..MeshRecipe::DEFAULT
        })
    }
}

impl EffectBehavior for BigGuard {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            // Native radius min(size + 0xe0, 0x76c); the extent converts back from Bevy units.
            self.radii = context
                .recipient_points
                .iter()
                .map(|point| {
                    point
                        .as_ref()
                        .map(|point| ((point.extent / BATTLE_SCALE) as i32 + 0xe0).clamp(1, 0x76c))
                        .context("big guard requires each recipient's attachment")
                })
                .collect::<Result<_>>()?;
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe {
                    sound: 0x170,
                    placement: SoundPlacement::Recipients,
                }))?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let radius = self
                .radii
                .get(recipient)
                .cloned()
                .context("big guard recipient radius is absent")?;
            let mut operations = Vec::new();
            if age == 0 {
                operations.push(EffectOperation::CaptureFrame(FrameRecipe {
                    slot: FrameSlot(FRAME),
                    origin: EffectAnchor::recipient(PointSelection::Attachment(0)),
                    axes: Vec3::ONE,
                    heading: FrameHeading::Facing,
                    offset: Vec3::ZERO,
                    reach: None,
                    floor: false,
                }));
                operations.push(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(GROUND),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)).ground(),
                });
                operations.push(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(POINT),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                });
            }
            if age % 2 == 1 && age <= SPARKLE_END {
                for _ in 0..3 {
                    operations.push(Self::sparkle(radius, context));
                }
            }
            if matches!(age, 6 | 12 | 18) {
                operations.push(Self::light(radius, age, context));
            }
            if age == SHIELD_AGE {
                operations.push(Self::shield(radius));
            }
            if age == REVEAL_AGE {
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
