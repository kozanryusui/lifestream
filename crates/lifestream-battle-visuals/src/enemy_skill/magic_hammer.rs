//! Defines Magic Hammer's swinging hammer and ground ring at each recipient.
//!
//! [`MagicHammer`] runs a branch for each result recipient, starting five
//! frames apart. Each branch places `HANMER` in the recipient's facing frame at
//! attachment 10, grows it, swings it a quarter turn and starts a ring of
//! `SEFFECT3` sparks that spread outward. The radius
//! `r = min(extent + 288, 1900)` native units sets the hammer scale and offset;
//! the ring caps it at 1266.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Captures the recipient frame; plays sound `0xa4` there; starts the hammer for 27 frames. |
//! | 0..=7 | The hammer grows. |
//! | 10..=13 | The hammer turns by `-0x100` per frame about its local Z axis. |
//! | 14..=17 | Starts nine ring sparks for 8 frames on each age. |
//! | 16 | Reveals the recipient's result. |
//! | 27 | Ends the branch; the root returns after the last branch ends. |

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::asset::MeshBlend;
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{AtlasSource, AtlasVariant, EffectAsset, MeshSource},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        EffectAnchor, EffectOperation, FrameHeading, FrameRecipe, FrameSlot, MeshAnimation,
        MeshAssetId, MeshRecipe, MeshSample, ParticleDistribution, ParticleRecipe, PointSelection,
        RadialBurst, SoundRecipe, SpriteAssetId, SpriteChoice, SpriteColor, SpritePlayback,
        SpriteRecipe, SpriteScale,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_battle::authoring::{color, BATTLE_RATE};
use lifestream_fixed::Q12;
use lifestream_render::model::ModelDepth;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;

/// Declares the hammer mesh, the ring spark atlas and the dispatch entry.
pub(crate) static MAGIC_HAMMER: EffectScript = EffectScript {
    name: "magic-hammer",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 50 precedes world-unit conversion.
            scale: 50.0,
            // The descriptor draws the mesh opaque.
            ..MeshSource::new(
                0,
                "ff7/data/battle/blue/hanmmer/hanmer.rsd",
                MeshBlend::Fixed(EffectBlend::Opaque),
            )
        }),
        EffectAsset::Atlas(AtlasSource {
            texture: "ff7/data/battle/seffect3.tex",
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
            // Native corner (-16, -16) and extent 31 multiply by 8 * 0.01.
            origin: Vec2::new(-1.28, 1.28),
            size: Vec2::splat(2.48),
            uv_size: Vec2::new(30.0, 30.0),
            variants: &[AtlasVariant {
                asset: SpriteAssetId(0),
                frames: &[[0, 32]],
            }],
            palettes: &[0],
        }),
    ],
    entries: &EffectScriptEntry::start(&MAGIC_HAMMER_START),
};

/// Supplies the state cloned at each Magic Hammer invocation.
static MAGIC_HAMMER_START: MagicHammer = MagicHammer { radii: Vec::new() };

/// Plays the hammer and the ring at each recipient and reveals its result.
///
/// Action bindings must supply at least one result recipient with an attachment.
#[derive(Clone)]
struct MagicHammer {
    /// Hammer radius `r` of each recipient in native units, captured on age 0.
    radii: Vec<i32>,
}

/// Starts successive recipient branches five frames apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(5);

/// Defines the frame slot at the recipient.
const FRAME: usize = 0;

/// Defines the hammer display duration in battle frames: the hammer draws ages 0..=26.
const HAMMER_TICKS: i32 = 27;

/// Defines the first and last branch ages that start ring sparks.
const RING_AGES: (u32, u32) = (14, 17);

/// Defines the ring sparks started on each ring age.
const RING_SPARKS: u16 = 9;

/// Defines the ring spark display duration in battle frames: sparks draw ages 0..=7.
const RING_TICKS: usize = 8;

/// Defines the branch age that reveals the recipient's result.
const REVEAL_AGE: u32 = 16;

/// Defines the branch duration in battle frames.
const BRANCH_TICKS: u32 = 27;

/// Returns the ring spark colors: the first raw channel is `age << 5` and the
/// others stay 128.
///
/// Rendering doubles raw channels and saturates them at 255, so 128 displays as 255.
const fn ring_colors() -> [Vec4; RING_TICKS] {
    let mut colors = [Vec4::ONE; RING_TICKS];
    let mut age = 0;
    while age < RING_TICKS {
        colors[age] = Vec4::new(color::modulation(age as i32 * 32), 1.0, 1.0, 1.0);
        age += 1;
    }
    colors
}

/// Lists the ring spark colors in spark age order.
static RING_COLORS: [Vec4; RING_TICKS] = ring_colors();

/// Builds the hammer clip in the recipient's facing frame for radius `r`.
///
/// The native hammer turns by `Ry(yaw + 0x400) * Rz(angle)` and sits at
/// `Ry(yaw + 0x400) * (r * 750 / 650, 0, 0)`, raised by `r * 750 / 900`. In the
/// facing frame the offset is native `(0, -raise, -reach)`, which converts to
/// Bevy `(0, raise, reach)`. Each age draws before its update.
fn hammer(radius: i32) -> MeshRecipe {
    // The scale step is trunc(trunc(r * 4096 / 750) / 8) in Q12.
    let growth = Q12::ratio(radius, 750).0 / 8;
    let reach = (radius * 750 / 650) as f32 * BATTLE_SCALE;
    let raise = (radius * 750 / 900) as f32 * BATTLE_SCALE;
    let samples = (0..HAMMER_TICKS)
        .map(|age| {
            let angle = -0x100 * (age.min(14) - 10).max(0);
            MeshSample {
                transform: Transform {
                    translation: Vec3::new(0.0, raise, reach),
                    rotation: euler_yxz(IVec3::new(0, 0x400, angle)),
                    scale: Vec3::splat(Q12(growth * age.min(8)).to_f32()),
                },
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: MeshAssetId(0),
        anchor: EffectAnchor::frame(FRAME, Vec3::ZERO),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds nine ring sparks around the recipient for hammer radius `r`.
///
/// The ring caps `r` at 1266. Sparks start at a radius of `r / 2 - r / 4` up to
/// `r / 2 + r / 4` and move outward by `r * 50 / 600 + (random & 31)` per frame
/// at the captured height.
fn ring(radius: i32) -> EffectOperation {
    let radius = radius.min(1266);
    let middle = radius / 2;
    let half = middle / 2;
    let speed = radius * 50 / 600;
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(0),
                ticks: RING_TICKS as u16,
            },
            color: SpriteColor::Steps(&RING_COLORS),
            anchor: EffectAnchor::frame(FRAME, Vec3::ZERO).unshifted(),
            // The Q12 scale is r * 4096 / 350.
            scale: SpriteScale::uniform(Q12::ratio(radius, 350).to_f32()),
            ..SpriteRecipe::DEFAULT
        },
        count: RING_SPARKS,
        distribution: ParticleDistribution::Radial(RadialBurst {
            radius: Vec2::new((middle - half) as f32, (middle + half) as f32) * BATTLE_SCALE,
            height: Vec2::ZERO,
            extent: 0.0,
            speed: Vec2::new(speed as f32, (speed + 31) as f32) * BATTLE_SCALE * BATTLE_RATE,
            vertical: Vec2::ZERO,
        }),
        ..ParticleRecipe::DEFAULT
    })
}

impl EffectBehavior for MagicHammer {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            // Native radius min(size + 288, 1900); the extent converts back from Bevy units.
            self.radii = context
                .recipient_points
                .iter()
                .map(|point| {
                    point
                        .as_ref()
                        .map(|point| ((point.extent / BATTLE_SCALE) as i32 + 288).min(1900))
                        .context("magic hammer requires each recipient's attachment")
                })
                .collect::<Result<_>>()?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let radius = self
                .radii
                .get(recipient)
                .cloned()
                .context("magic hammer recipient radius is absent")?;
            let mut branch = context.branch(Some(recipient), 0);
            if age == 0 {
                branch.start(EffectOperation::CaptureFrame(FrameRecipe {
                    slot: FrameSlot(FRAME),
                    origin: EffectAnchor::recipient(PointSelection::Attachment(10)),
                    axes: Vec3::ONE,
                    heading: FrameHeading::Facing,
                    offset: Vec3::ZERO,
                    reach: None,
                    floor: false,
                }))?;
                branch.start(EffectOperation::sound(SoundRecipe::at(
                    0xa4,
                    EffectAnchor::frame(FRAME, Vec3::ZERO),
                )))?;
                branch.start(EffectOperation::Mesh(hammer(radius)))?;
            }
            if (RING_AGES.0..=RING_AGES.1).contains(&age) {
                branch.start(ring(radius))?;
            }
            if age == REVEAL_AGE {
                branch.start(EffectOperation::RevealRecipient)?;
            }
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}
