//! Defines Berserk.
//!
//! [`Berserk`] runs a branch per result recipient. Up to three branches start
//! together; four or more start eight ticks apart. A branch reveals the
//! recipient's result on its first tick, before any visual ends.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Captures the recipient's first attachment; reveals the result; plays sound `0x42` there; starts the `BARSAC_1` mesh on the ground and the electric sprite at the point. |
//! | 0..=7 | Starts three rising smoke sprites on the ground around the point each age. |
//! | 0..=21 | The mesh turns by `0x50` per age, alternates its U offset and fades from age 12. |
//! | 0..=16 | The electric sprite cycles its four groups and fades from age 12. |
//! | 21 | The last smoke sprite ends; the branch ends. |
//!
//! The game also selects the mesh's alternate material on ages with bit 1 set.
//! The `BARSAC_1` descriptor declares no alternate texture, so that material is
//! absent and the selection applies no render state; the mesh draws with its
//! ordinary material on every age.

use crate::native::world_vec;
use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorSlot, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId, MeshRecipe,
        MeshSample, ParticleDistribution, ParticleIntegrator, ParticleRecipe, PointSelection,
        SoundRecipe, SpriteAssetId, SpriteChoice, SpriteColor, SpritePlayback, SpriteRecipe,
        SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};
use lifestream_fixed::{Angle, Q12};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;

/// Declares the Berserk mesh, the electric sprite and the smoke sprite.
pub(crate) static BERSERK: EffectScript = EffectScript {
    name: "barsac",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 100 precedes world-unit conversion.
            scale: 100.0,
            texture_directory: Some("ff7/data/battle/magic/barsac"),
            cull: false,
            ..MeshSource::new(
                0,
                "ff7/data/battle/barsac_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Sprite(SpriteSource::new(
            0,
            "ff7/data/battle/magic/barsac/elec_1.s",
            SpriteTextures::Single("ff7/data/battle/magic/barsac/elec_1.tex"),
            SpriteFrames::Range { start: 0, end: 4 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            1,
            "ff7/data/battle/magic/barsac/smoke_1.s",
            SpriteTextures::Single("ff7/data/battle/magic/barsac/smoke_1.tex"),
            SpriteFrames::Range {
                start: 0,
                end: SMOKE_TICKS,
            },
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&Berserk),
};

/// Plays the Berserk mesh, electric sprite and smoke at each recipient.
///
/// Action bindings must supply at least one result recipient with an attachment.
#[derive(Clone, Copy)]
struct Berserk;

/// Starts up to three branches together and staggers larger groups by eight ticks.
const SPACING: RecipientSpacing = RecipientSpacing::Above { count: 3, ticks: 8 };

/// Identifies the saved recipient point.
const POINT: usize = 0;

/// Defines the mesh display duration in battle frames.
const MESH_TICKS: i32 = 22;

/// Defines the electric sprite display duration in battle frames.
const ELECTRIC_TICKS: u16 = 17;

/// Defines the smoke display duration in battle frames, one sprite group per age.
const SMOKE_TICKS: usize = 14;

/// Defines the last branch age that starts smoke sprites.
const SMOKE_AGES: u32 = 8;

/// Builds the mesh clip on the ground below the point.
///
/// The native Euler angles are `(0, age * 0x50, 0)` at Q12 scale `0x1000`. The
/// U offset alternates between 0 and half the texture. Mesh control 128 holds
/// through age 11, then falls as `128 - trunc(128 * (age - 12) / 10)`. Controls
/// below 128 keep `2 * control / 255` of the mesh color.
fn mesh() -> EffectOperation {
    let samples = (0..MESH_TICKS)
        .map(|age| {
            let control = if age < 12 {
                128
            } else {
                128 - 128 * (age - 12) / 10
            };
            MeshSample {
                transform: Transform::from_rotation(euler_yxz(IVec3::new(0, age * 0x50, 0))),
                display_mix: color::keep(color::modulation(control)),
                texture_offset: Vec2::new(0.5 * (age & 1) as f32, 0.0),
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(0),
        anchor: EffectAnchor::saved(POINT).ground(),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Lists the electric sprite colors: raw RGB 128 through age 11, then
/// `128 - trunc(128 * (age - 12) / 5)`.
///
/// Rendering doubles raw channels and saturates them at 255, so 128 displays as 255.
static ELECTRIC_COLORS: [Vec4; ELECTRIC_TICKS as usize] = electric_colors();

/// Builds [`ELECTRIC_COLORS`].
const fn electric_colors() -> [Vec4; ELECTRIC_TICKS as usize] {
    let mut colors = [Vec4::ONE; ELECTRIC_TICKS as usize];
    let mut age = 12;
    while age < ELECTRIC_TICKS as usize {
        let value = color::modulation((128 - 128 * (age - 12) / 5) as i32);
        colors[age] = Vec4::new(value, value, value, 1.0);
        age += 1;
    }
    colors
}

/// Builds the electric sprite at the point with the recipient's negative extent as camera-ray offset.
///
/// The native Q12 scale is `0x2500`.
fn electric() -> EffectOperation {
    EffectOperation::Sprite(SpriteRecipe {
        assets: SpriteChoice::Fixed(SpriteAssetId(0)),
        playback: SpritePlayback::Cycle {
            ticks: ELECTRIC_TICKS,
        },
        color: SpriteColor::Steps(&ELECTRIC_COLORS),
        anchor: EffectAnchor::saved(POINT),
        scale: SpriteScale::uniform(Q12(0x2500).to_f32()),
        ..SpriteRecipe::DEFAULT
    })
}

/// Builds a smoke sprite on the ground around the point at a native angle.
///
/// The sprite starts at native radius `0xfa` and moves outward by `0x46` per
/// age along `(sin, cos)` of the angle in native X/Z. Its vertical velocity
/// starts at zero and changes by `-8` native units per age after each draw.
/// Native offsets convert to Bevy `(x, -y, -z)` at the battle scale. The native
/// Q12 scale is `0x1500`.
fn smoke(angle: i32) -> EffectOperation {
    let radians = Angle(angle).radians();
    let direction = Vec3::new(radians.sin(), 0.0, radians.cos());
    let mut position = direction * 250.0;
    let mut rise = 0.0;
    let path = (0..SMOKE_TICKS)
        .map(|_| {
            let point = world_vec(position);
            position += direction * 70.0 + Vec3::new(0.0, rise, 0.0);
            rise -= 8.0;
            point
        })
        .collect::<Vec<_>>();
    let start = path.first().cloned().unwrap_or(Vec3::ZERO);
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            assets: SpriteChoice::Fixed(SpriteAssetId(1)),
            anchor: EffectAnchor::saved(POINT).ground().unshifted(),
            scale: SpriteScale::uniform(Q12(0x1500).to_f32()),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: start },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::Path(path.into()),
        ..ParticleRecipe::DEFAULT
    })
}

impl EffectBehavior for Berserk {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let smokes = if age < SMOKE_AGES {
                (0..3)
                    .map(|_| smoke(context.random.random_range(0..0x1000)))
                    .collect()
            } else {
                Vec::new()
            };
            let mut branch = context.branch(Some(recipient), 0);
            if age == 0 {
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(POINT),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                })?;
                branch.start(EffectOperation::RevealRecipient)?;
                branch.start(EffectOperation::sound(SoundRecipe::at(
                    0x42,
                    EffectAnchor::saved(POINT),
                )))?;
                branch.start(mesh())?;
                branch.start(electric())?;
            }
            branch.birth(age).start_all(smokes)?;
        }
        // The last smoke starts at age 7 and draws 14 ages.
        Ok(Flow::until(
            context.recipients_done(&SPACING, 7 + SMOKE_TICKS as u32)?,
        ))
    }
}
