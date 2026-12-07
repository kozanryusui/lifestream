//! Defines Remedy, the burst of rising quads around each recipient.
//!
//! [`Remedy`] starts all recipient branches together for up to three
//! recipients and ten frames apart for more. It loads no private assets: the
//! quads are 31-by-31 cells of `seffect1.tex` at V 64 with palette word
//! `0x7947`.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x8b` at the recipient's ground point. |
//! | 0..=9 | Spawns a ring of six quads (three when the item has more than one recipient) at the ground point. |
//! | 10 | Reveals the recipient's result. |
//! | 26 | Ends the branch after the last quads finish; the root returns after the last branch ends. |
//!
//! # Quad motion
//!
//! The ground point is the recipient's first attachment at native Y zero.
//! Each spawn tick picks a ring angle `random & 0xfff`; the quads of the
//! ring advance it by `0x1000 / count`. A quad has a native speed
//! `(100 + random % 400) * 16`, a Q12 scale `0x1000 + (random & 0x1fff)`,
//! and an X angle step `random % 100 - 50`. It draws seventeen frames with
//! the U origins `[0, 32, 64, 96, 128, 160, 128, 96, 128, 160, 128, 96, 128,
//! 160, 192, 224, 0]`. After each draw it moves by `v >> 4` per axis, where
//! `v` is the native vector `(speed, 0, 0)` turned by the `Ry * Rx * Rz`
//! builder with the X, ring and Z angles. Then the speed loses an eighth,
//! the Z angle moves a quarter of the way to `-0x400` (upward) and the X
//! angle adds its step. The X and Z angles start at zero.

use super::world;
use lifestream_fixed::{Angle, Q12Vec3, Trig, Q12};

use lifestream_battle::authoring::asset::{palette_row, EffectBlend};
use lifestream_battle::authoring::{
    asset::{AtlasSource, AtlasVariant, EffectAsset},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        EffectAnchor, EffectOperation, ParticleDistribution, ParticleIntegrator, ParticleRecipe,
        PointSelection, SoundRecipe, SpriteAssetId, SpriteChoice, SpritePlayback, SpriteRecipe,
        SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};
use lifestream_render::model::ModelDepth;

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F32Trunc;

/// Declares the `seffect1` quad atlas and the start entry.
pub(crate) static REMEDY: EffectScript = EffectScript {
    name: "remedy",
    assets: &[EffectAsset::Atlas(AtlasSource {
        texture: "ff7/data/battle/seffect1.tex",
        blend: EffectBlend::Additive,
        depth: ModelDepth::Automatic,
        // Native corner (-16, -16) and extent 31 multiply by 8 * 0.01; Bevy Y points up.
        origin: Vec2::new(-1.28, 1.28),
        size: Vec2::splat(2.48),
        uv_size: Vec2::new(30.0, 30.0),
        variants: &VARIANTS,
        palettes: &[PALETTE],
    })],
    entries: &EffectScriptEntry::start(&Remedy),
};

/// Spawns the quad rings at each recipient and reveals its result at branch age 10.
#[derive(Clone, Copy)]
struct Remedy;

/// Lists the quad frames: the U origin of each draw at V 64.
static VARIANTS: [AtlasVariant; 1] = [AtlasVariant {
    asset: SpriteAssetId(0),
    frames: &[
        [0, 64],
        [32, 64],
        [64, 64],
        [96, 64],
        [128, 64],
        [160, 64],
        [128, 64],
        [96, 64],
        [128, 64],
        [160, 64],
        [128, 64],
        [96, 64],
        [128, 64],
        [160, 64],
        [192, 64],
        [224, 64],
        [0, 64],
    ],
}];

/// Selects the quad palette row of the request word.
const PALETTE: u8 = palette_row(0x7947);

/// Defines a quad's display lifetime in battle frames: it draws ages 0..=16.
const QUAD_TICKS: usize = 17;

/// Defines the number of spawning ticks of a branch.
const SPAWN_TICKS: u32 = 10;

/// Defines the branch age at which a branch ends after its last quads finish.
const BRANCH_TICKS: u32 = SPAWN_TICKS - 1 + QUAD_TICKS as u32;

/// Starts up to three recipient branches together and staggers more by ten frames.
const SPACING: RecipientSpacing = RecipientSpacing::Above {
    count: 3,
    ticks: 10,
};

impl EffectBehavior for Remedy {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let count: i32 = if context.recipients == 1 { 6 } else { 3 };
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let mut operations = Vec::new();
            if age == 0 {
                operations.push(EffectOperation::sound(SoundRecipe::at(
                    0x8b,
                    ground_point(),
                )));
            }
            if age < SPAWN_TICKS {
                let mut ring = context.random.random_range(0..0x1000);
                for _ in 0..count {
                    let scale = 0x1000 + context.random.random_range(0..0x2000);
                    let speed = (100 + context.random.random_range(0..400)) * 16;
                    let step = context.random.random_range(0..100) - 50;
                    operations.push(quad(ring, scale, speed, step));
                    ring += 0x1000 / count;
                }
            }
            if age == SPAWN_TICKS {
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

/// Selects the recipient's first attachment at ground height without a camera-ray offset.
fn ground_point() -> EffectAnchor {
    EffectAnchor::recipient(PointSelection::Attachment(0))
        .ground()
        .unshifted()
}

/// Builds a quad with ring angle `ring`, Q12 scale `scale`, native speed `speed` and X angle step `step`.
fn quad(ring: i32, scale: i32, speed: i32, step: i32) -> EffectOperation {
    let mut position = IVec3::ZERO;
    let mut speed = speed;
    let (mut x_angle, mut z_angle) = (0, 0);
    let (sin_y, cos_y) = (TRIG.sin(Angle(ring)), TRIG.sin(Angle(ring + 0x400)));
    let mut path = Vec::with_capacity(QUAD_TICKS);
    for _ in 0..QUAD_TICKS {
        path.push(world(position));
        let (sin_x, cos_x) = (TRIG.sin(Angle(x_angle)), TRIG.sin(Angle(x_angle + 0x400)));
        let (sin_z, cos_z) = (TRIG.sin(Angle(z_angle)), TRIG.sin(Angle(z_angle + 0x400)));
        // First column of the Q12 matrix Ry * Rx * Rz, which turns (speed, 0, 0).
        let column = IVec3::new(
            (cos_y.mul_q12(cos_z)).0 + ((sin_y.mul_q12(sin_x)).mul_q12(sin_z)).0,
            cos_x.mul_q12(sin_z).0,
            ((-sin_y).mul_q12(cos_z)).0 + ((cos_y.mul_q12(sin_x)).mul_q12(sin_z)).0,
        );
        let velocity = Q12Vec3(column).scale(speed);
        position += velocity >> 4;
        speed -= speed >> 3;
        z_angle += (-0x400 - z_angle) >> 2;
        x_angle += step;
    }
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: ground_point(),
            assets: SpriteChoice::Fixed(SpriteAssetId(0)),
            palettes: SpriteChoice::Fixed(PALETTE),
            playback: SpritePlayback::Bank,
            scale: SpriteScale::uniform(Q12(scale).to_f32()),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: Vec3::ZERO },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::AnchorPath(path.into()),
        ..ParticleRecipe::DEFAULT
    })
}
