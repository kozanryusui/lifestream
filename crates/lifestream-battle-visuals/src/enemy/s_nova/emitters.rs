//! Plays Super Nova's late Sun, star and rock emitters on main counters 1398..1656.
//!
//! Main counter 1398 starts two owners. At owner age `t` (main counter
//! `1398 + t`):
//!
//! | Owner | Ages | Draws and births |
//! | --- | --- | --- |
//! | Sun | 0..=239 | Two `SUN_X` copies at native `(0, -4000, -8000)` with native Euler `(32t, 16t, 0)` and `(32t, -32t, 0)` and Q12 scale `s = 8192 + 64t`; then three stars |
//! | Rocks | 0..=219 | A rock on each even age through 218: 110 rocks |
//!
//! Children draw on their birth frame and then for 20 battle frames in total.
//!
//! # Stars
//!
//! Each star takes a native Y angle `(random & 0x7ff) - 0x400`. With `R` the
//! turn about native Y, the star starts at `(0, 0, -8000) + R * (0, 0, trunc(s / 2) + 500)`
//! (native Y forced to 0) with velocity `R * (0, 0, 200)`. After each draw it
//! adds its velocity, then its Y velocity loses 50. It draws group 0 of
//! `STAR_1.SPT` on `STA_NEB.TIM` with neutral gray 128 at Q12 scale `0x1000`.
//!
//! # Rocks
//!
//! | Births | Native point | Native velocity | Q12 scale |
//! | --- | --- | --- | --- |
//! | `t < 140` | `(r % 6000 - 3000, 0, r % 4000 - 1000)` | `(0, -500 - r % 1500, 0)` | `r % 0x3800 + 0x800` |
//! | `t >= 140` | `(r % 10000 - 5000, r % 500 - 500, r % 2000 - 2000)` | `(0, -50 - r % 200, 780 - r % 400)` | `r % 0x2c00 + 0x400` |
//!
//! `r` is a new 15-bit random value per use. A rock draws `ROCK_1`, `ROCK_2`
//! or `ROCK_3` (`r % 3`) with native Euler `(-256a, 100a, 20a)` at its age
//! `a`. After each draw every velocity component becomes
//! `(v * d) >> 12` with the Q12 damping `d`, then the position adds it. On
//! owner ages below 140 `d` is `0xe00` (7/8); from owner age 140 the owner
//! sets `0xf00` (15/16) on each update, which also slows older rocks.
//!
//! Rocks keep their source colors through age 11. On ages 12..19 raw control
//! `c = (sin((20 - a) * 128) * 128) >> 12` converts to RGB control
//! `min(2c, 255)`, which mixes the rest of the color toward the black tint.
//!
//! # Coordinate space
//!
//! Native `(x, y, z)` converts to Bevy `(x, -y, -z) * BATTLE_SCALE` at the
//! stage frame's world origin; native rotations convert with `euler_yxz`
//! and `euler_xyz`.
//!
//! # Allowed differences
//!
//! - Star angles and rock values come from the effect's random generator, not
//!   from the original's random sequence (category a: randomness details).
//! - The original keeps the damping `0xf00` after the cast, so the next cast
//!   starts its rocks at 15/16. Lifestream starts every cast at the initial
//!   `0xe00` (category a: state between casts).

use super::{late_sun::SUN_X, stage};
use crate::native::{native, word, world, wrap};
use crate::random::rand15;
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{euler_xyz, euler_yxz};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    recipe::{
        EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId, MeshRecipe, MeshSample,
        ParticleIntegrator, ParticleRecipe, SpriteAssetId, SpriteChoice, SpritePlayback,
        SpriteRecipe,
    },
};

use bevy::prelude::*;
use rand::rngs::SmallRng;

/// Identifies `STAR_1.SPT` (resource `0x25`) in the `0x5000` range of this task.
const STAR: usize = 0x5025;

/// Identifies `ROCK_1` through `ROCK_3` (resources `0x1f..=0x21`).
const ROCKS: [usize; 3] = [0x501f, 0x5020, 0x5021];

/// Declares `STAR_1.SPT` on `STA_NEB.TIM` (descriptor flags `0x2a39`, additive); the stars use group 0 of its five.
pub(super) const STAR_ASSET: EffectAsset = EffectAsset::Sprite(SpriteSource::new(
    STAR,
    "ff7/data/battle/star_1.s",
    SpriteTextures::Single("ff7/data/battle/sta_neb.tex"),
    SpriteFrames::Range { start: 0, end: 1 },
    EffectBlend::Additive,
));

/// Declares `ROCK_1` (descriptor flags `0x00b6`).
pub(super) const ROCK_1_ASSET: EffectAsset =
    rock(ROCKS[0], "ff7/data/battle/weapon/s_nova/rock_1.rsd");

/// Declares `ROCK_2` (descriptor flags `0x00b6`).
pub(super) const ROCK_2_ASSET: EffectAsset =
    rock(ROCKS[1], "ff7/data/battle/weapon/s_nova/rock_2.rsd");

/// Declares `ROCK_3` (descriptor flags `0x00b6`).
pub(super) const ROCK_3_ASSET: EffectAsset =
    rock(ROCKS[2], "ff7/data/battle/weapon/s_nova/rock_3.rsd");

/// Defines the main counter of owner age 0.
const FIRST_COUNTER: u32 = 1398;

/// Defines the Sun owner's draws.
const SUN_DRAWS: i32 = 240;

/// Defines the rock owner's last birth age.
const LAST_ROCK_AGE: i32 = 218;

/// Defines the owner age that switches the rock rules and the damping.
const SECOND_RANGE: i32 = 140;

/// Defines the native Sun owner center.
const CENTER: IVec3 = IVec3::new(0, -4000, -8000);

/// Defines the draws of a child.
const CHILD_DRAWS: i32 = 20;

/// Defines the stars born on each Sun owner age.
const STARS_PER_AGE: usize = 3;

/// Declares a rock mesh with its loaded materials.
const fn rock(asset: usize, descriptor: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        texture_directory: Some("ff7/data/battle"),
        ..MeshSource::new(asset, descriptor, MeshBlend::Source)
    })
}

/// Returns the emitter operations that start on a main counter.
pub(super) fn operations(counter: u32, random: &mut SmallRng) -> Vec<EffectOperation> {
    let Some(age) = counter
        .checked_sub(FIRST_COUNTER)
        .and_then(|age| i32::try_from(age).ok())
    else {
        return Vec::new();
    };
    let mut operations = Vec::new();
    if age == 0 {
        for yaw in [16, -32] {
            let samples = (0..SUN_DRAWS)
                .map(|age| MeshSample {
                    transform: Transform {
                        translation: world(CENTER),
                        rotation: euler_yxz(IVec3::new(32 * age, yaw * age, 0)),
                        scale: Vec3::splat(Q12(8192 + 64 * age).to_f32()),
                    },
                    ..MeshSample::IDENTITY
                })
                .collect::<Vec<_>>();
            operations.push(mesh(SUN_X, samples));
        }
    }
    if age < SUN_DRAWS {
        let radius = (8192 + 64 * age) / 2 + 500;
        for _ in 0..STARS_PER_AGE {
            let angle = (rand15(random) & 0x7ff) - 0x400;
            let turn = euler_xyz(IVec3::new(0, angle, 0));
            let mut point =
                (CENTER * IVec3::new(1, 0, 1)) + native(turn * world(IVec3::new(0, 0, radius)));
            let mut velocity = native(turn * world(IVec3::new(0, 0, 200)));
            let path = (0..CHILD_DRAWS)
                .map(|_| {
                    let position = world(point);
                    point += velocity;
                    velocity.y -= 50;
                    position
                })
                .collect::<Vec<_>>();
            operations.push(EffectOperation::ParticleBurst(ParticleRecipe {
                sprite: SpriteRecipe {
                    assets: SpriteChoice::Fixed(SpriteAssetId(STAR)),
                    playback: SpritePlayback::Hold {
                        frame: SpriteChoice::Fixed(0),
                        ticks: CHILD_DRAWS as u16,
                    },
                    anchor: EffectAnchor::frame(
                        stage::FRAME,
                        path.first().copied().unwrap_or_default(),
                    ),
                    ..SpriteRecipe::DEFAULT
                },
                integrator: ParticleIntegrator::Path(path.into()),
                ..ParticleRecipe::DEFAULT
            }));
        }
    }
    if age <= LAST_ROCK_AGE && age % 2 == 0 {
        operations.push(rock_child(age, random));
    }
    operations
}

/// Builds the rock born on owner age `birth`.
fn rock_child(birth: i32, random: &mut SmallRng) -> EffectOperation {
    let mut next = || rand15(random);
    let (mut point, mut velocity, scale) = if birth < SECOND_RANGE {
        let z = next() % 4000 - 1000;
        let x = next() % 6000 - 3000;
        let y = -500 - next() % 1500;
        (
            IVec3::new(x, 0, z),
            IVec3::new(0, y, 0),
            next() % 0x3800 + 0x800,
        )
    } else {
        let point = IVec3::new(
            next() % 10000 - 5000,
            next() % 500 - 500,
            next() % 2000 - 2000,
        );
        let y = -50 - next() % 200;
        let z = 780 - next() % 400;
        (point, IVec3::new(0, y, z), next() % 0x2c00 + 0x400)
    };
    let asset = ROCKS
        .get((next() % 3) as usize)
        .copied()
        .unwrap_or(ROCKS[0]);
    let samples = (0..CHILD_DRAWS)
        .map(|age| {
            let kept = if age < 12 {
                1.0
            } else {
                color::modulation(Trig::F32Trunc.sin(Angle((20 - age) * 128)).mul(128))
            };
            let sample = MeshSample {
                transform: Transform {
                    translation: world(point),
                    rotation: euler_yxz(IVec3::new(-256 * age, 100 * age, 20 * age)),
                    scale: Vec3::splat(Q12(scale).to_f32()),
                },
                display_mix: color::keep(kept),
                ..MeshSample::IDENTITY
            };
            let damping = if birth + age >= SECOND_RANGE {
                0xf00
            } else {
                0xe00
            };
            // The product shifts arithmetically and narrows to a signed word.
            velocity = velocity.map(|component| word(Q12(damping).mul(component)));
            point = wrap(point + velocity);
            sample
        })
        .collect::<Vec<_>>();
    mesh(asset, samples)
}

/// Builds a mesh at the stage frame's world origin from its draw samples.
fn mesh(asset: usize, samples: Vec<MeshSample>) -> EffectOperation {
    EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(asset),
        anchor: EffectAnchor::frame(stage::FRAME, Vec3::ZERO),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}
