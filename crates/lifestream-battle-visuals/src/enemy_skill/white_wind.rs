//! Defines White Wind's wind quads that spread from a recipient and curl upward.
//!
//! [`WhiteWind`] selects an emission center on the ground below a recipient: the
//! acting actor when it is a recipient, otherwise recipient `(count - 1) / 2`.
//! Each particle is a `W_WIND` quad that leaves the center along a random yaw,
//! slows down and turns upward. Particle paths are computed at birth with the
//! integer motion of the source.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x81` at the recipients' center and saves the emission center. |
//! | 0..=9 | Starts six particles for a single recipient, otherwise three, each for 17 frames. |
//! | 10 | Reveals every result. |
//! | 27 | Returns after the last particles end on age 25. |

use crate::native::world_float;
use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::{
    asset::{AtlasSource, AtlasVariant, EffectAsset},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorSlot, EffectAnchor, EffectOperation, ParticleDistribution, ParticleIntegrator,
        ParticleRecipe, PointSelection, SoundPlacement, SoundRecipe, SpriteAssetId, SpriteChoice,
        SpriteColor, SpritePlayback, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};
use lifestream_fixed::{Angle, Trig, Q12};
use lifestream_render::model::ModelDepth;

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F32Trunc;

/// Declares the wind quad and the dispatch entry.
pub(crate) static WHITE_WIND: EffectScript = EffectScript {
    name: "white-wind",
    assets: &[EffectAsset::Atlas(AtlasSource {
        texture: "ff7/data/battle/w_wind.tex",
        blend: EffectBlend::Additive,
        depth: ModelDepth::Automatic,
        // Native corner (-64, -64) and extent 127 multiply by 8 * 0.01.
        origin: Vec2::new(-5.12, 5.12),
        size: Vec2::splat(10.16),
        uv_size: Vec2::new(126.0, 126.0),
        variants: &[AtlasVariant {
            asset: SpriteAssetId(0),
            frames: &[[0, 0]],
        }],
        palettes: &[0],
    })],
    entries: &EffectScriptEntry::start(&WhiteWind { center: 0 }),
};

/// Emits the wind particles from the emission center, then reveals every result.
#[derive(Clone, Copy)]
struct WhiteWind {
    /// Recipient branch that owns the saved emission center, chosen on age 0.
    center: usize,
}

/// Defines the slot of the emission center.
const CENTER: usize = 0;

/// Defines the number of emitting ages, starting at age 0.
const EMIT_TICKS: u32 = 10;

/// Defines the particle display duration in battle frames: particles draw ages 0..=16.
const PARTICLE_TICKS: usize = 17;

/// Defines the return age: the last particles draw ages 9..=25.
const RETURN_AGE: u32 = 27;

/// Returns the particle colors: native RGB 128 on ages 0..=13, then `128 - (age - 13) * 32`.
///
/// Rendering doubles native channels below 128, so 96, 64 and 32 display as 192,
/// 128 and 64 of 255.
const fn particle_colors() -> [Vec4; PARTICLE_TICKS] {
    let mut colors = [Vec4::ONE; PARTICLE_TICKS];
    let mut age = 14;
    while age < PARTICLE_TICKS {
        let intensity = color::modulation(128 - (age as i32 - 13) * 32);
        colors[age] = Vec4::new(intensity, intensity, intensity, 1.0);
        age += 1;
    }
    colors
}

/// Lists the particle colors in particle age order.
static PARTICLE_COLORS: [Vec4; PARTICLE_TICKS] = particle_colors();

/// Returns the particle path in Bevy world units, one position per particle age.
///
/// Each age draws first. The update then turns local `(speed, 0, 0)` by
/// `Ry * Rx * Rz` and adds a sixteenth of the result. Speed loses an eighth,
/// the Z angle moves an eighth of the way to `-0x400` and the X angle adds
/// `spin`. The X and Z angles start at zero.
fn path(yaw: i32, mut speed: i32, spin: i32) -> Vec<Vec3> {
    let mut position = IVec3::ZERO;
    let (mut x_angle, mut z_angle) = (0, 0);
    let (sin_y, cos_y) = TRIG.sin_cos(Angle(yaw));
    (0..PARTICLE_TICKS)
        .map(|_| {
            let point = world_float(position);
            let (sin_z, cos_z) = TRIG.sin_cos(Angle(z_angle));
            let (sin_x, cos_x) = TRIG.sin_cos(Angle(x_angle));
            // First column of the Q12 matrix `Ry * Rx * Rz`, which turns the
            // local X axis: `(cy cz + sy sx sz, cx sz, -sy cz + cy sx sz)`.
            let lift = sin_x.mul(sin_z.0);
            let column = [
                cos_y.mul(cos_z.0) + sin_y.mul(lift),
                cos_x.mul(sin_z.0),
                cos_y.mul(lift) - sin_y.mul(cos_z.0),
            ];
            let [x, y, z] = column.map(|entry| Q12(entry).mul(speed));
            position += IVec3::new(x, y, z) >> 4;
            speed -= Q12(0x200).mul(speed);
            z_angle += Q12(0x200).mul(-0x400 - z_angle);
            x_angle += spin;
            point
        })
        .collect()
}

impl WhiteWind {
    /// Builds a particle with random scale, speed and spin along `yaw`.
    fn particle(context: &mut EffectContext, yaw: i32) -> EffectOperation {
        // Q12 scale 0x400 + random % 0xc00 lies in 0.25..1.0.
        let scale = Q12(0x400 + context.random.random_range(0..0xc00)).to_f32();
        let speed = (200 + context.random.random_range(0..600)) * 16;
        let spin = context.random.random_range(0..100) - 50;
        EffectOperation::ParticleBurst(ParticleRecipe {
            sprite: SpriteRecipe {
                playback: SpritePlayback::Hold {
                    frame: SpriteChoice::Fixed(0),
                    ticks: PARTICLE_TICKS as u16,
                },
                color: SpriteColor::Steps(&PARTICLE_COLORS),
                anchor: EffectAnchor::saved(CENTER).unshifted(),
                scale: SpriteScale::uniform(scale),
                ..SpriteRecipe::DEFAULT
            },
            distribution: ParticleDistribution::Independent {
                position: VectorSpread::Fixed { value: Vec3::ZERO },
                velocity: VectorSpread::Fixed { value: Vec3::ZERO },
            },
            integrator: ParticleIntegrator::Path(path(yaw, speed, spin).into()),
            ..ParticleRecipe::DEFAULT
        })
    }
}

impl EffectBehavior for WhiteWind {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            // The acting actor is a recipient when one recipient shares its first attachment point.
            let source = context.source.as_ref().map(|source| source.position);
            self.center = context
                .recipient_points
                .iter()
                .position(|recipient| {
                    recipient
                        .as_ref()
                        .zip(source)
                        .is_some_and(|(recipient, source)| {
                            recipient.position.distance_squared(source) < 1e-6
                        })
                })
                .unwrap_or(context.recipients.saturating_sub(1) / 2);
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe {
                    sound: 0x81,
                    placement: SoundPlacement::Recipients,
                }))?;
            context
                .branch(Some(self.center), 0)
                .start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(CENTER),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)).ground(),
                })?;
        }
        if age < EMIT_TICKS {
            let count = if context.recipients == 1 { 6 } else { 3 };
            // Successive particles advance the random yaw by 0x1000 / count.
            let yaw = context.random.random_range(0..0x1000);
            for particle in 0..count {
                let operation = Self::particle(context, yaw + particle * (0x1000 / count));
                context.branch(Some(self.center), 0).start(operation)?;
            }
        }
        if age == EMIT_TICKS {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= RETURN_AGE))
    }
}
