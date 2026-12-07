//! Builds Typhon's curved smoke and the `SMOKE_A` impact puffs.
//!
//! | Element | Births | Display |
//! | --- | --- | --- |
//! | Curved smoke | Two per battle frame on ages 155..=194 (80) | `SMOKE_1` through `SMOKE_16`, one bank per age over 16 ages |
//! | Impact puff | Each sky crossing of a late fragment or a falling recipient | `SMOKE_A` groups 0..=7, 10 world units toward the camera |
//!
//! Both elements draw additively (descriptor flags select additive blending). Each sprite scale
//! is a Q12 value divided by `0x1000`.
//!
//! # Curved smoke
//!
//! A smoke puff starts at native frame-local `(0, -3300, 2000)` and moves
//! toward a random point at distance `random % 2000` around native
//! `(0, 0, 7000)`. With the delta `d` to that point and `p = age * 256`, the
//! puff at age `age` sits at `source + d * p >> 12`; Y adds
//! `(d.z * sin(p / 2) >> 12) * 0x280 >> 12` and Z subtracts
//! `(d.y * sin(p / 2) >> 12) * 0x280 >> 12`, so the path bends upward. Age
//! `age` draws bank `SMOKE_(age + 1)`; the Q12 scale is
//! `(random & 0xfff) + 0x2000`.

use super::FRAME_SLOT;
use crate::native::world_vec;

use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    recipe::{
        AnchorRadial, EffectAnchor, SpriteAssetId, SpriteChoice, SpritePlayback, SpriteRecipe,
        SpriteScale,
    },
};

use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F32Trunc;

/// Identifies the `SMOKE_A` impact bank; the smoke banks use 0..16.
const SMOKE_A: SpriteAssetId = SpriteAssetId(16);

/// Declares a single-group smoke bank.
const fn smoke(asset: usize, table: &'static str, texture: &'static str) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource::new(
        asset,
        table,
        SpriteTextures::Single(texture),
        SpriteFrames::Range { start: 0, end: 1 },
        EffectBlend::Additive,
    ))
}

/// Declares smoke bank `index` in `0..16` (`SMOKE_(index + 1)`) or the eight-group `SMOKE_A` bank for 16.
///
/// Each original name resolves to the archive member that exists:
/// `smoke_1/2/10..16.s` and `smoke_1..4.tex` lie in the Typhon folder, the
/// other tables and images at the battle root. Other indices declare `SMOKE_A`.
pub(super) const fn bank(index: usize) -> EffectAsset {
    match index {
        0 => smoke(
            0,
            "ff7/data/battle/summon/tupon/smoke_1.s",
            "ff7/data/battle/summon/tupon/smoke_1.tex",
        ),
        1 => smoke(
            1,
            "ff7/data/battle/summon/tupon/smoke_2.s",
            "ff7/data/battle/summon/tupon/smoke_2.tex",
        ),
        2 => smoke(
            2,
            "ff7/data/battle/smoke_3.s",
            "ff7/data/battle/summon/tupon/smoke_3.tex",
        ),
        3 => smoke(
            3,
            "ff7/data/battle/smoke_4.s",
            "ff7/data/battle/summon/tupon/smoke_4.tex",
        ),
        4 => smoke(
            4,
            "ff7/data/battle/smoke_5.s",
            "ff7/data/battle/smoke_5.tex",
        ),
        5 => smoke(
            5,
            "ff7/data/battle/smoke_6.s",
            "ff7/data/battle/smoke_6.tex",
        ),
        6 => smoke(
            6,
            "ff7/data/battle/smoke_7.s",
            "ff7/data/battle/smoke_7.tex",
        ),
        7 => smoke(
            7,
            "ff7/data/battle/smoke_8.s",
            "ff7/data/battle/smoke_8.tex",
        ),
        8 => smoke(
            8,
            "ff7/data/battle/smoke_9.s",
            "ff7/data/battle/smoke_9.tex",
        ),
        9 => smoke(
            9,
            "ff7/data/battle/summon/tupon/smoke_10.s",
            "ff7/data/battle/smoke_10.tex",
        ),
        10 => smoke(
            10,
            "ff7/data/battle/summon/tupon/smoke_11.s",
            "ff7/data/battle/smoke_11.tex",
        ),
        11 => smoke(
            11,
            "ff7/data/battle/summon/tupon/smoke_12.s",
            "ff7/data/battle/smoke_12.tex",
        ),
        12 => smoke(
            12,
            "ff7/data/battle/summon/tupon/smoke_13.s",
            "ff7/data/battle/smoke_13.tex",
        ),
        13 => smoke(
            13,
            "ff7/data/battle/summon/tupon/smoke_14.s",
            "ff7/data/battle/smoke_14.tex",
        ),
        14 => smoke(
            14,
            "ff7/data/battle/summon/tupon/smoke_15.s",
            "ff7/data/battle/smoke_15.tex",
        ),
        15 => smoke(
            15,
            "ff7/data/battle/summon/tupon/smoke_16.s",
            "ff7/data/battle/smoke_16.tex",
        ),
        _ => EffectAsset::Sprite(SpriteSource::new(
            SMOKE_A.0,
            "ff7/data/battle/smoke_a.s",
            SpriteTextures::Single("ff7/data/battle/smoke_a.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )),
    }
}

/// Defines the first and the last invocation age of the smoke emitter.
pub(super) const SMOKE_AGES: (u32, u32) = (155, 194);

/// Defines the number of smoke ages, one bank each.
const SMOKE_TICKS: u32 = 16;

/// Holds a smoke puff's birth values in native frame-local units.
pub(super) struct Puff {
    /// Emitter age at birth.
    birth: u32,
    /// Native delta from the source to the destination.
    delta: IVec3,
    /// Q12 sprite scale.
    scale: i32,
}

impl Puff {
    /// Draws a puff's destination and scale.
    pub(super) fn new(birth: u32, random: &mut SmallRng) -> Self {
        let angle = random.random_range(0..0x1000);
        let distance = random.random_range(0..2000);
        let scale = random.random_range(0..0x1000) + 0x2000;
        Self {
            birth,
            // The source is native (0, -3300, 2000); the destination lies around (0, 0, 7000).
            delta: IVec3::new(
                TRIG.sin(Angle(angle)).mul(distance),
                3300,
                (TRIG.sin(Angle(angle + 0x400)).mul(distance)) + 5000,
            ),
            scale,
        }
    }

    /// Returns the puff's one-tick sprite at invocation age `age`, or `None` outside its 16 ages.
    pub(super) fn sprite(&self, age: u32) -> Option<SpriteRecipe> {
        let step = age
            .checked_sub(self.birth)
            .filter(|step| *step < SMOKE_TICKS)?;
        let progress = step as i32 * 256;
        let arc = TRIG.sin(Angle(progress / 2));
        let position = IVec3::new(
            Q12(progress).mul(self.delta.x),
            -3300 + Q12(progress).mul(self.delta.y) + Q12(0x280).mul(arc.mul(self.delta.z)),
            2000 + Q12(progress).mul(self.delta.z) - Q12(0x280).mul(arc.mul(self.delta.y)),
        );
        Some(SpriteRecipe {
            assets: SpriteChoice::Fixed(SpriteAssetId(step as usize)),
            playback: SpritePlayback::Bank,
            anchor: EffectAnchor::frame(FRAME_SLOT, world_vec(position.as_vec3())).unshifted(),
            scale: SpriteScale::uniform(Q12(self.scale).to_f32()),
            ..SpriteRecipe::DEFAULT
        })
    }
}

/// Builds an eight-age `SMOKE_A` puff at a frame-local Bevy point.
///
/// The Q12 scale is `random % 0x5000 + 0x3000`. The puff sits native 1000
/// units (10 world units) toward the camera along the camera-to-point ray.
pub(super) fn impact(point: Vec3, random: &mut SmallRng) -> SpriteRecipe {
    let scale = random.random_range(0..0x5000) + 0x3000;
    SpriteRecipe {
        assets: SpriteChoice::Fixed(SMOKE_A),
        playback: SpritePlayback::Bank,
        anchor: EffectAnchor {
            radial: AnchorRadial::Fixed { distance: -10.0 },
            ..EffectAnchor::frame(FRAME_SLOT, point)
        },
        scale: SpriteScale::uniform(Q12(scale).to_f32()),
        ..SpriteRecipe::DEFAULT
    }
}
