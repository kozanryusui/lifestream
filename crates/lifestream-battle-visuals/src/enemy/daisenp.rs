//! Defines DAISENP, a whirlwind of particles over the recipients under a darkened arena.
//!
//! Flap, L4 Death and the Bird Wing item play [`DAISENP`](crate::enemy::daisenp::DAISENP); Great
//! Gale plays [`DAISENP_GALE`](crate::enemy::daisenp::DAISENP_GALE). [`Daisenp`] runs a mask-wide
//! owner at the recipients' center: it scatters ground particles that drift toward the owner point,
//! starts rising spiral sprites at the owner point and darkens the arena. The Great Gale owner
//! travels across the center and swings to the sides.
//!
//! # Owner timeline
//!
//! | Owner age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x16a` at the recipients' center. |
//! | 0..=59 | Writes the arena fade: `age * 0x100` on ages 0..=7, `0x800` on ages 8..=47, `0x800 - (age - 48) * 0xaa` after; it clears on age 60. |
//! | 2..=44 | Scatters four ground particles (five for Great Gale) and starts a sprite for each of the first four. |
//! | 5..=49 | Starts three spiral sprites at the owner point. |
//! | 55 | Reveals every recipient's result. |
//! | 60 | Returns; the last sprites draw their final frame on age 60. |
//!
//! # Ground particles
//!
//! A particle starts at native `owner + random % width - width / 2` in X and
//! Z, at native Y 0, with Q12 scale `seed * ((random & 0xfff) + 0x800) >> 12`.
//! Flap uses width `0x1200` and seed `0x1ea0`; Great Gale uses width `0x1b00`
//! and seed `0x2507`. Before each of its 12 draws the particle moves toward
//! the owner point that the owner published on that tick: by
//! `trunc(|d| / 32) * unit(d) >> 12` for the native difference `d`. It draws
//! the `DAISENP` groups in order at gray 64, `scale >> 2` native units toward
//! the camera. Great Gale's fifth particle of a tick never draws.
//!
//! # Spiral sprites
//!
//! A spiral copies the owner point. Its angle starts at
//! `((written + k) & 0xfff) << 6` for the `k`-th sprite of the tick, where
//! `written` counts the ground particles written so far. It draws at
//! `origin + (cos a * r >> 12, 0, -sin a * r >> 12)` for 12 ticks at gray 36,
//! `scale >> 2` native units toward the camera. After each draw the origin
//! rises by its vertical speed, the angle falls by its step, the scale grows
//! by its own sign-extended high byte, the radius grows by the radial speed
//! and the radial speed grows by `speed >> 4`. Every field wraps to 16 bits.
//!
//! | Field | Flap | Great Gale |
//! | --- | --- | --- |
//! | Q12 scale | `seed * (random % 2560 + 3072) >> 12` | same |
//! | Angle step | 32..=59 | 32..=59 |
//! | Radius | 48..=227 | 32..=141 |
//! | Vertical speed | -759..=-500 | -619..=-400 |
//! | Radial speed | 120..=219 | 100..=179 |
//!
//! # Great Gale path
//!
//! The owner starts at `A = C + 3 * (a, 0, b)` for the center `C` and random
//! `a, b` in `[-2016, 2015]`. Its path center moves from `A` toward
//! `C - 3 * (a, 0, b)` by `speed * N >> 12` per tick, where `N` is the Q12 unit
//! direction and `speed = trunc(|B - A| / 60)`. The owner point is the path
//! center plus `speed * 8 * sin(angle) >> 12` along `(-N.z, 0, N.x)`; the angle
//! starts at `random & 0xfff` and grows by 72..=167 per tick. The owner moves
//! at the end of each tick, after its births.
//!
//! # Differences
//!
//! - The original keeps the particle records, the write cursor and the owner
//!   point in shared words, so a concurrent cast overwrites the particles and
//!   the point of an earlier one. Lifestream computes each cast's particles
//!   from its own owner (shared-state side effects between casts).
//! - The callback order of a new particle group relative to the owner is not
//!   fixed by the original's pool. The definition draws a group first on the
//!   tick of its birth, after the owner moved (undetermined order).

use crate::native::{native, word, world, wrap};
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::recipe::StageRamp;
use lifestream_fixed::vector::normalize_exact;
use lifestream_fixed::{Angle, Q12Vec3, Trig, Q12};

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorRadial, ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation,
        ParticleDistribution, ParticleIntegrator, ParticleRecipe, RadialSample, SoundRecipe,
        SpriteAngle, SpriteAssetId, SpriteChoice, SpriteColor, SpriteRecipe, SpriteSample,
        SpriteScale, SpriteTrack, TrackPlane, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, ops::Range, sync::Arc};

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F64RoundMasked;

/// Declares DAISENP's sprite bank and its Flap dispatch entry.
pub(crate) static DAISENP: EffectScript = EffectScript {
    name: "daisenp",
    assets: ASSETS,
    entries: &EffectScriptEntry::start(&FLAP),
};

/// Declares DAISENP's sprite bank and its Great Gale dispatch entry.
pub(crate) static DAISENP_GALE: EffectScript = EffectScript {
    name: "daisenp-gale",
    assets: ASSETS,
    entries: &EffectScriptEntry::start(&GREAT_GALE),
};

/// Starts the Flap owner.
static FLAP: Daisenp = Daisenp {
    variant: &STILL,
    owner: Vec::new(),
};

/// Starts the Great Gale owner.
static GREAT_GALE: Daisenp = Daisenp {
    variant: &GALE,
    owner: Vec::new(),
};

/// Lists the `DAISENP` table; its 12 groups play in order.
const ASSETS: &[EffectAsset] = &[EffectAsset::Sprite(SpriteSource::new(
    BANK.0,
    "ff7/data/battle/daisenp.s",
    SpriteTextures::Single("ff7/data/battle/daisenp.tex"),
    SpriteFrames::Range { start: 0, end: 12 },
    EffectBlend::Additive,
))];

/// Identifies the `DAISENP` bank.
const BANK: SpriteAssetId = SpriteAssetId(0);

/// Defines the number of draws of a ground particle and a spiral sprite.
const DRAWS: usize = 12;

/// Defines the owner age that returns.
const RETURN_AGE: u32 = 60;

/// Holds the parameters that differ between Flap and Great Gale.
struct Variant {
    /// Native half-width of the ground particle square.
    half_width: i32,
    /// Q12 scale seed of both sprite kinds.
    seed: i32,
    /// Ground particles written per tick; only the first four draw.
    written: usize,
    /// Native spiral radius range at birth.
    radius: Range<i32>,
    /// Native vertical spiral speed range per tick.
    rise: Range<i32>,
    /// Native radial spiral speed range per tick at birth.
    spread: Range<i32>,
    /// Selects the traveling owner of Great Gale.
    travels: bool,
}

/// Defines the Flap variant, effect `0x56`.
const STILL: Variant = Variant {
    half_width: 0x900,
    seed: 0x1ea0,
    written: 4,
    radius: 48..228,
    rise: -759..-499,
    spread: 120..220,
    travels: false,
};

/// Defines the Great Gale variant, effect `0x55`.
const GALE: Variant = Variant {
    half_width: 0xd80,
    seed: 0x2507,
    written: 5,
    radius: 32..142,
    rise: -619..-399,
    spread: 100..180,
    travels: true,
};

/// Plays the mask-wide whirlwind of a variant.
///
/// The owner path holds the native owner point of each tick, computed on age 0.
#[derive(Clone)]
struct Daisenp {
    /// Selected variant parameters.
    variant: &'static Variant,
    /// Native owner points before each tick's move, for ticks `0..=RETURN_AGE + 1`.
    owner: Vec<IVec3>,
}

impl EffectBehavior for Daisenp {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        // The invocation placement is the recipients' center; the owner keeps native Y 0.
        let center = native(context.origin) * IVec3::new(1, 0, 1);
        if age == 0 {
            self.owner = owner_path(context, self.variant, center);
            let mut root = context.branch(None, 0);
            root.start(EffectOperation::sound(SoundRecipe::at(
                0x16a,
                EffectAnchor::INVOCATION,
            )))?;
            root.start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(DARKNESS.weights(RETURN_AGE)),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Mix,
            })?;
        }
        let tick = age as usize;
        let mut operations = Vec::new();
        if (2..45).contains(&age) {
            let point = self.owner.get(tick).cloned().unwrap_or(center);
            for _ in 0..4 {
                let x = context.random.random_range(0..2 * self.variant.half_width);
                let z = context.random.random_range(0..2 * self.variant.half_width);
                let scale =
                    Q12(context.random.random_range(0..0x1000) + 0x800).mul(self.variant.seed);
                let start = wrap(
                    point + IVec3::new(x - self.variant.half_width, 0, z - self.variant.half_width),
                );
                operations.push(ground(&self.owner, tick, start, scale, center));
            }
            // Great Gale's fifth particle consumes random values but never draws.
            for _ in 4..self.variant.written {
                for _ in 0..3 {
                    context.random.random_range(0..0x1000);
                }
            }
        }
        if (5..50).contains(&age) {
            let point = self.owner.get(tick).cloned().unwrap_or(center);
            // Ground particles written so far: one tick of writes per age from 2.
            let written = self.variant.written * (age.min(44) as usize - 1);
            for k in 0..3 {
                let spiral = Spiral {
                    origin: point,
                    angle: i32::from((((written + k) & 0xfff) << 6) as i16),
                    step: context.random.random_range(32..60),
                    scale: Q12(context.random.random_range(0..2560) + 3072).mul(self.variant.seed),
                    radius: context.random.random_range(self.variant.radius.clone()),
                    rise: context.random.random_range(self.variant.rise.clone()),
                    spread: context.random.random_range(self.variant.spread.clone()),
                };
                operations.push(spiral.operation(center));
            }
        }
        let mut root = context.branch(None, 0);
        root.start_all(operations)?;
        if age == 55 {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= RETURN_AGE))
    }
}

/// Darkens the stage to Q12 `0x800` in eight frames, holds and lightens it from age 48 by `0xaa` per frame.
const DARKNESS: StageRamp = StageRamp {
    delay: 0,
    rise_step: 0x100 << 16,
    rise_frames: 8,
    hold: 0x800,
    fall_age: 48,
    fall_from: 0x800 << 16,
    fall_step: 0xaa << 16,
};

/// Computes the native owner point of ticks `0..=RETURN_AGE + 1`.
///
/// Entry `k` is the point during tick `k`; the owner publishes entry `k + 1`
/// at the end of tick `k`.
fn owner_path(context: &mut EffectContext, variant: &Variant, center: IVec3) -> Vec<IVec3> {
    let ticks = RETURN_AGE as usize + 2;
    if !variant.travels {
        return vec![center; ticks];
    }
    let mut angle = context.random.random_range(0..0x1000);
    let increment = context.random.random_range(72..168);
    let a = context.random.random_range(-2016..2016);
    let b = context.random.random_range(-2016..2016);
    let start = wrap(center + IVec3::new(3 * a, 0, 3 * b));
    let end = wrap(center - IVec3::new(3 * a, 0, 3 * b));
    let unit = normalize_exact(end - start).0;
    let speed = isqrt(end - start) / 60;
    let step = Q12Vec3(unit).scale(speed);
    let mut path_center = start;
    let mut path = Vec::with_capacity(ticks);
    path.push(start);
    for _ in 1..ticks {
        path_center += step;
        let lateral = TRIG.sin(Angle(angle)).mul(speed * 8);
        angle = word(angle + increment);
        path.push(wrap(
            path_center + IVec3::new(Q12(-unit.z).mul(lateral), 0, Q12(unit.x).mul(lateral)),
        ));
    }
    path
}

/// Builds the sprite of a ground particle written on tick `tick` at native `start` with Q12 `scale`.
///
/// Draw `j` happens on tick `tick + j` after the particle moved toward the
/// owner point published at the end of that tick.
fn ground(
    owner: &[IVec3],
    tick: usize,
    start: IVec3,
    scale: i32,
    center: IVec3,
) -> EffectOperation {
    let mut position = start;
    let path: Vec<Vec3> = (0..DRAWS)
        .map(|draw| {
            let target = owner
                .get(tick + draw + 1)
                .or_else(|| owner.last())
                .cloned()
                .unwrap_or(center);
            let difference = target - position;
            let unit = normalize_exact(difference).0;
            let step = isqrt(difference) / 32;
            position = wrap(position + Q12Vec3(unit).scale(step));
            world(position - center)
        })
        .collect();
    sprite(path, SpriteColor::gray(color::modulation(64)), scale, None)
}

/// Holds a spiral sprite's native birth state.
struct Spiral {
    /// Native origin, copied from the owner point.
    origin: IVec3,
    /// Native orbit angle, `0x1000` per turn.
    angle: i32,
    /// Native angle decrease per tick.
    step: i32,
    /// Q12 sprite scale.
    scale: i32,
    /// Native orbit radius.
    radius: i32,
    /// Native Y change of the origin per tick; negative rises.
    rise: i32,
    /// Native radius change per tick.
    spread: i32,
}

impl Spiral {
    /// Builds the spiral's sprite with its per-draw positions, scales and camera offsets.
    fn operation(mut self, center: IVec3) -> EffectOperation {
        let birth_scale = self.scale;
        let mut path = Vec::with_capacity(DRAWS);
        let mut samples = Vec::with_capacity(DRAWS);
        for _ in 0..DRAWS {
            let orbit = IVec3::new(
                TRIG.sin(Angle(self.angle + 0x400)).mul(self.radius),
                0,
                (-TRIG.sin(Angle(self.angle))).mul(self.radius),
            );
            path.push(world(self.origin + orbit - center));
            samples.push(SpriteSample {
                offset: Vec2::ZERO,
                scale: Vec2::splat(self.scale as f32 / birth_scale.max(1) as f32),
                roll: 0.0,
                radial: RadialSample::Offset {
                    // The sprite sits scale >> 2 native units toward the camera.
                    distance: -((self.scale >> 2) as f32) * BATTLE_SCALE,
                },
            });
            self.origin.y = word(self.origin.y + self.rise);
            self.angle = word(self.angle - self.step);
            // The scale grows by its own high byte, sign-extended.
            self.scale = word(self.scale + i32::from((self.scale >> 8) as i8));
            self.radius = word(self.radius + self.spread);
            self.spread = word(self.spread + (self.spread >> 4));
        }
        sprite(
            path,
            SpriteColor::gray(color::modulation(36)),
            birth_scale,
            Some(Arc::new(SpriteTrack {
                samples: samples.into(),
                orientation: SpriteAngle::Fixed { angle: 0.0 },
                plane: TrackPlane::Camera,
            })),
        )
    }
}

/// Builds a `DAISENP` sprite that follows `path` relative to the ground below the recipients' center.
///
/// Without a track the sprite sits `scale >> 2` native units toward the camera.
fn sprite(
    path: Vec<Vec3>,
    color: SpriteColor,
    scale: i32,
    track: Option<Arc<SpriteTrack>>,
) -> EffectOperation {
    let first = path.first().cloned().unwrap_or(Vec3::ZERO);
    let distance = if track.is_some() {
        0.0
    } else {
        -((scale >> 2) as f32) * BATTLE_SCALE
    };
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor {
                radial: AnchorRadial::Fixed { distance },
                ..EffectAnchor::INVOCATION.unshifted().ground()
            },
            assets: SpriteChoice::Fixed(BANK),
            color,
            scale: SpriteScale::uniform(Q12(scale).to_f32()),
            track,
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: first },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::AnchorPath(path.into()),
        ..ParticleRecipe::DEFAULT
    })
}

/// Returns the floored length of a native vector.
fn isqrt(vector: IVec3) -> i32 {
    vector.as_dvec3().length().floor() as i32
}
