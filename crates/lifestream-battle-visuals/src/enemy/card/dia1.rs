//! Builds DIA1's finish: coin meshes and hit and glow sprites at the first recipient.
//!
//! [`Dia1`] runs from finish age 0. It saves the finish point `P`: the first
//! recipient's attachment 0 X/Z with native Y of its attachment 10 lowered by
//! `0x200`. It plays sound `0x1db` at `P` and derives the glow width
//! `W = min(extent + 0x300, 0x76c)` in native units.
//!
//! | Finish age | Operations |
//! | --- | --- |
//! | 1..=13 | Two `HIT1` sprites within native `±256` of `P`. |
//! | 4..=10 | Six `KOIN` coins at `P`. |
//! | 8..=19 | Four `HIKARI1` sprites in the native X/Z square `±W` about `P`, with Y in `P.y..=-1`. |
//! | 35 | Reveals the first recipient. |
//! | 40 | The owner ends. |
//!
//! # Sprites
//!
//! Each sprite keeps its point and a random Q12 scale and draws every group
//! of its table once: `HIT1` eight groups at RGB 104, `HIKARI1` three groups
//! at RGB 128. Scales are `((random % 4096 + 2560) * 5120) >> 12` for `HIT1`
//! and `((random % 3584 + 2048) * 5120) >> 12` for `HIKARI1`. Each sprite
//! moves native `scale >> 3` units toward the camera.
//!
//! # Coins
//!
//! A coin starts at `P` with Q12 scale `0x492` and draws ages `0..=30`. Its
//! horizontal direction is the normalized native vector
//! `(random % 4096 - 2048, 0, random % 4096 - 2048)` at speed `60..=139`.
//! Initial Y velocity is `-(165..=224)` and gravity `26..=47`. The spin
//! factor `f` is `random % 6 - 3`, with zero replaced by 3; the X spin rate
//! is `(84..=155) * f` from angle `2 * rate`, and the Z spin rate is
//! `(46..=112) * f` from angle `rate`. After each draw the coin moves by its
//! horizontal velocity. While native Y is below zero it moves by its Y
//! velocity, which then gains the gravity, and gravity loses a sixteenth.
//! Otherwise it bounces: horizontal velocity becomes `2 * trunc(v / 3)`, Y
//! velocity `-((vy >> 2) + random % 45)`, gravity `(g >> 3) + random % 25`,
//! and Y moves by the new velocity. Ages `0..=23` draw the opaque descriptor;
//! ages `24..=30` draw the additive descriptor with control
//! `0x80 - 21 * (age - 24)`.
//!
//! # Differences
//!
//! - The original keeps the sprite records in a 200-row ring that a later
//!   cast resets and overwrites while earlier sprites still read it. Each
//!   sprite keeps its own record (shared-buffer side effect between casts,
//!   category a).

use super::{native, WORLD};
use crate::native::{word, world};
use lifestream_battle::authoring::behavior::Timeline;
use lifestream_battle::authoring::color;
use lifestream_fixed::Q12;

use lifestream_battle::authoring::rotation::euler_xyz;
use lifestream_battle::authoring::{
    behavior::EffectContext,
    recipe::{
        AnchorRadial, EffectAnchor, EffectOperation, MeshAssetId, MeshSample, ParticleDistribution,
        ParticleRecipe, SoundRecipe, SpriteAssetId, SpriteChoice, SpriteColor, SpriteRecipe,
        SpriteScale, VectorSpread,
    },
    BATTLE_SCALE,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};

/// Identifies the opaque `KOIN` descriptor.
pub(super) const COIN: MeshAssetId = MeshAssetId(2);

/// Identifies the additive `KOIN` descriptor.
pub(super) const FADING_COIN: MeshAssetId = MeshAssetId(3);

/// Identifies the `HIKARI1` sprite bank.
pub(super) const GLOW: SpriteAssetId = SpriteAssetId(0);

/// Identifies the `HIT1` sprite bank.
pub(super) const HIT: SpriteAssetId = SpriteAssetId(1);

/// Selects the `HIKARI1` palette row: packed word `0x7988 >> 6 = 486` minus the texture palette origin 486.
pub(super) const GLOW_PALETTE: u8 = 0;

/// Selects the `HIT1` palette row: packed word `0x7948 >> 6 = 485` minus the texture palette origin 485.
pub(super) const HIT_PALETTE: u8 = 0;

/// Defines a coin's draw count: it retires after drawing age 30.
const COIN_DRAWS: i32 = 31;

/// Defines the coin age that switches to the additive descriptor.
const COIN_FADE_AGE: usize = 24;

/// Defines the finish age that reveals the first recipient.
const REVEAL_AGE: u32 = 35;

/// Defines the finish age after the last coins, born on age 10, draw age 30.
const END_AGE: u32 = 41;

/// Holds DIA1's finish point and glow width.
#[derive(Clone, Copy)]
pub(super) struct Dia1 {
    /// Native finish point `P`, saved on finish age 0.
    point: IVec3,
    /// Native glow half width `W`, saved on finish age 0.
    width: i32,
}

impl Dia1 {
    /// Supplies the state before finish age 0.
    pub(super) const START: Self = Self {
        point: IVec3::ZERO,
        width: 1,
    };

    /// Starts the operations of finish age `age` and reports whether the finish has ended.
    ///
    /// `now` is the owner age; additive coin clips go to `pending` with their owner start age.
    pub(super) fn tick(
        &mut self,
        context: &mut EffectContext,
        age: u32,
        now: u32,
        pending: &mut Timeline,
    ) -> Result<bool> {
        let mut operations = Vec::new();
        if age == 0 {
            let recipient = context
                .recipient_points
                .first()
                .cloned()
                .flatten()
                .context("dia1 needs the first recipient's attachments")?;
            let raised = recipient
                .attachments
                .get(10)
                .cloned()
                .flatten()
                .context("dia1 needs the first recipient's attachment 10")?;
            let point = native(recipient.position);
            self.point = IVec3::new(point.x, native(raised).y - 0x200, point.z);
            // The extent converts from Bevy units to native units.
            self.width = ((recipient.extent / BATTLE_SCALE) as i32 + 0x300).clamp(1, 0x76c);
            operations.push(EffectOperation::sound(SoundRecipe::at(
                0x1db,
                EffectAnchor::frame(WORLD, world(self.point)).unshifted(),
            )));
        }
        // Coins start before either sprite family.
        if (4..=10).contains(&age) {
            for _ in 0..6 {
                let (opaque, fading) = coin(self.point, &mut context.random);
                operations.push(opaque);
                pending.at(now + COIN_FADE_AGE as u32, Some(0), fading);
            }
        }
        if (1..=13).contains(&age) {
            for _ in 0..2 {
                let offset = IVec3::new(
                    context.random.random_range(-256..256),
                    context.random.random_range(-256..256),
                    context.random.random_range(-256..256),
                );
                let scale = Q12(context.random.random_range(0..4096) + 2560).mul(5120);
                operations.push(sprite(self.point + offset, scale, HIT, HIT_PALETTE, 104));
            }
        }
        if (8..=19).contains(&age) {
            for _ in 0..4 {
                let x = context.random.random_range(-self.width..self.width);
                // Native Y lies in P.y..=-1 above the ground; a point at or below the ground keeps P.y.
                let y = if self.point.y < 0 {
                    self.point.y + context.random.random_range(0..-self.point.y)
                } else {
                    self.point.y
                };
                let z = context.random.random_range(-self.width..self.width);
                let scale = Q12(context.random.random_range(0..3584) + 2048).mul(5120);
                let point = IVec3::new(self.point.x + x, y, self.point.z + z);
                operations.push(sprite(point, scale, GLOW, GLOW_PALETTE, 128));
            }
        }
        let mut branch = context.branch(Some(0), 0);
        branch.start_all(operations)?;
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        Ok(age >= END_AGE)
    }
}

/// Builds a sprite at native `point` with Q12 `scale`, bank `asset`, palette row `palette` and raw RGB `gray`.
fn sprite(
    point: IVec3,
    scale: i32,
    asset: SpriteAssetId,
    palette: u8,
    gray: i32,
) -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor {
                // Native camera-ray offset -(scale >> 3) converts to world units at 0.01.
                radial: AnchorRadial::Fixed {
                    distance: -((scale >> 3) as f32) * BATTLE_SCALE,
                },
                ..EffectAnchor::frame(WORLD, world(point))
            },
            assets: SpriteChoice::Fixed(asset),
            palettes: SpriteChoice::Fixed(palette),
            scale: SpriteScale::uniform(Q12(scale).to_f32()),
            color: SpriteColor::gray(color::modulation(gray)),
            ..SpriteRecipe::DEFAULT
        },
        count: 1,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: Vec3::ZERO },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    })
}

/// Builds a coin's opaque clip and its additive clip, which starts 24 ages later.
fn coin(point: IVec3, random: &mut SmallRng) -> (EffectOperation, EffectOperation) {
    let direction = Vec2::new(
        (random.random_range(0..4096) - 2048) as f32,
        (random.random_range(0..4096) - 2048) as f32,
    )
    .normalize_or_zero();
    let unit = IVec2::new(
        Q12::from_f32_trunc(direction.x).0,
        Q12::from_f32_trunc(direction.y).0,
    );
    let speed = random.random_range(60..140);
    let mut velocity = IVec3::new(
        Q12(unit.x).mul(speed),
        -random.random_range(165..225),
        Q12(unit.y).mul(speed),
    );
    let mut gravity: i32 = random.random_range(26..48);
    let factor = match random.random_range(-3..3) {
        0 => 3,
        factor => factor,
    };
    let spin_x = random.random_range(84..156) * factor;
    let spin_z = random.random_range(46..113) * factor;
    let mut angle = IVec2::new(2 * spin_x, spin_z);
    let mut position = point;
    let samples: Vec<MeshSample> = (0..COIN_DRAWS)
        .map(|age| {
            // The additive descriptor fades by control 0x80 - 21 * (age - 24); earlier ages keep 0x80.
            let control = if age < COIN_FADE_AGE as i32 {
                0x80
            } else {
                0x80 - 21 * (age - COIN_FADE_AGE as i32)
            };
            let sample = MeshSample {
                transform: Transform {
                    translation: world(position),
                    rotation: euler_xyz(IVec3::new(angle.x, 0, angle.y)),
                    // Native Q12 scale 0x492 is 1170 / 4096.
                    scale: Vec3::splat(Q12(1170).to_f32()),
                },
                display_mix: color::keep(color::modulation(control)),
                ..MeshSample::IDENTITY
            };
            position.x = word(position.x + velocity.x);
            position.z = word(position.z + velocity.z);
            if position.y < 0 {
                position.y = word(position.y + velocity.y);
                velocity.y = word(velocity.y + gravity);
                gravity = word(gravity - (gravity >> 4));
            } else {
                velocity.x = word(2 * (velocity.x / 3));
                velocity.z = word(2 * (velocity.z / 3));
                velocity.y = word(-((velocity.y >> 2) + random.random_range(0..45)));
                gravity = word((gravity >> 3) + random.random_range(0..25));
                position.y = word(position.y + velocity.y);
            }
            angle.x = word(angle.x + spin_x);
            angle.y = word(angle.y + spin_z);
            sample
        })
        .collect();
    let (opaque, fading) = samples.split_at(COIN_FADE_AGE);
    (
        super::world_clip(COIN, opaque.to_vec()),
        super::world_clip(FADING_COIN, fading.to_vec()),
    )
}
