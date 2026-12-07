//! Defines RENBAKU, a chain of explosions that sweeps toward the target-mask center.
//!
//! Suicide Drop, Throw and the Shrapnel item (item effect `0x15`) play
//! [`RENBAKU`](crate::enemy::renbaku::RENBAKU). [`Renbaku`] moves a point along a weaving path and
//! starts four explosions around it on each emission age. The explosions then chase the point's
//! later positions.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Starts the path 3744 native units before the target-mask center, on the camera side. |
//! | 2..=34 | Starts four `EXPLO` explosions around the path point. |
//! | 4, 8, .., 32 | Plays sound `0x7c` at the path point. |
//! | 37 | Reveals every result. |
//! | 43 | Returns; the last explosions, born on age 34, draw through age 41. |
//!
//! # Path
//!
//! The direction `d` is the horizontal Q12 unit vector from the camera
//! position to the center. The base starts at `center - (d * 0xea0 >> 12)`
//! with the center's Y and moves by `d * 0xf9 >> 12` per tick. A random phase
//! step `200 + random % 60` (`0x1000` per turn) also starts the phase. After
//! the births of a tick the base moves, then the point becomes
//! `base + (p * s >> 12)` on X and Z with `p = (-d.z, d.x)` and
//! `s = 1992 * sin(phase) >> 12` (1992 = `0xf9 * 8`); the phase then advances.
//!
//! # Explosions
//!
//! An explosion starts at independent native offsets `random % 1728 - 864`
//! from the path point, with Q12 scale `0x170a * ((random & 0xfff) + 0x800) >> 12`.
//! Before each of its eight draws it moves toward the current path point by
//! `(isqrt(|delta|^2) >> 5) * n >> 12` per axis, where `n` is the Q12 unit
//! vector of the delta. It draws its age's `EXPLO` group at RGB 128, moved
//! `-(scale >> 3)` native units along its view ray (toward the camera).
//!
//! # Differences
//!
//! - The original keeps the explosion records in a 311-record ring that a
//!   later cast can overwrite while an earlier explosion still draws.
//!   Lifestream gives each explosion its own record (shared-state side effect
//!   between casts).

use crate::native::{native, world_float};
use lifestream_fixed::{Angle, Q12Vec3, Trig, Q12};

use lifestream_fixed::vector::normalize_exact;

use lifestream_battle::authoring::asset::EffectBlend;

use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorRadial, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe, FrameSlot,
        ParticleDistribution, ParticleIntegrator, ParticleRecipe, SoundRecipe, SpriteAssetId,
        SpriteChoice, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::{ops::RangeInclusive, sync::Arc};

/// Declares the explosion bank and the dispatch entry.
///
/// The table's page keys 44 and 45 bind `EXPLO1` and `EXPLO2`, the textures
/// of descriptors 0 and 1. Packed palette `0x7808` selects row 0. The effect
/// directory has no files, so they load from the battle directory.
pub(crate) static RENBAKU: EffectScript = EffectScript {
    name: "renbaku",
    assets: &[EffectAsset::Sprite(SpriteSource::new(
        EXPLOSION.0,
        "ff7/data/battle/explo.s",
        SpriteTextures::Pages(&[
            (44, "ff7/data/battle/explo1.tex"),
            (45, "ff7/data/battle/explo2.tex"),
        ]),
        SpriteFrames::Range { start: 0, end: 8 },
        EffectBlend::Additive,
    ))],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Identifies the `EXPLO` bank.
const EXPLOSION: SpriteAssetId = SpriteAssetId(0);

/// Identifies the world-axis frame captured on age 0.
const WORLD: usize = 0;

/// Defines the number of draws of an explosion.
const DRAWS: usize = 8;

/// Defines the first and last emission ages.
const EMISSION: RangeInclusive<u32> = 2..=34;

/// Defines the age that reveals the results.
const REVEAL_AGE: u32 = 37;

/// Defines the age on which the root returns.
const RETURN_AGE: u32 = 43;

/// Plays the sweeping path, the explosions and the result reveal.
///
/// The invocation placement must be the target-mask center, and the
/// invocation needs a battle camera.
#[derive(Clone)]
struct Renbaku {
    /// Native path point on each age before that age's move, computed on age 0.
    path: Vec<IVec3>,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Renbaku = Renbaku { path: Vec::new() };

/// Returns the [`normalize_q12`] unit vector of `vector` and the vector's truncated length.
fn normalize(vector: IVec3) -> (IVec3, i32) {
    (normalize_exact(vector).0, vector.as_dvec3().length() as i32)
}

/// Builds the path points from the center, the camera position and the phase step.
///
/// Entry `n` is the point after the move of age `n - 1`; entry 0 is the start.
fn path(center: IVec3, camera: IVec3, step: i32) -> Vec<IVec3> {
    let (direction, _) = normalize(IVec3::new(center.x - camera.x, 0, center.z - camera.z));
    let perpendicular = IVec3::new(-direction.z, 0, direction.x);
    let forward = Q12Vec3(direction).scale(0xf9);
    let mut base = IVec3::new(
        center.x - Q12(direction.x).mul(0xea0),
        center.y,
        center.z - Q12(direction.z).mul(0xea0),
    );
    let mut phase = step;
    let mut points = vec![base];
    for _ in 0..RETURN_AGE {
        base += forward;
        let sine = Trig::F32Trunc.sin(Angle(phase)).0;
        let sweep = Q12(1992).mul(sine);
        phase += step;
        points.push(IVec3::new(
            base.x + Q12(perpendicular.x).mul(sweep),
            center.y,
            base.z + Q12(perpendicular.z).mul(sweep),
        ));
    }
    points
}

/// Builds an explosion that starts at native `start` with Q12 scale `scale`.
///
/// `chase` holds the path points after the moves of the explosion's ages, in age order.
fn explosion(start: IVec3, scale: i16, chase: &[IVec3]) -> EffectOperation {
    let mut position = start;
    let mut draws = Vec::with_capacity(DRAWS);
    for target in chase.iter().take(DRAWS) {
        let (unit, length) = normalize(*target - position);
        let step = length >> 5;
        position += Q12Vec3(unit).scale(step);
        draws.push(position);
    }
    let first = draws.first().cloned().unwrap_or(start);
    let path: Arc<[Vec3]> = draws
        .iter()
        .map(|point| world_float(*point - first))
        .collect();
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor {
                // The sprite moves -(scale >> 3) native units along its view ray; negative is toward the camera.
                radial: AnchorRadial::Fixed {
                    distance: -f32::from(scale >> 3) * BATTLE_SCALE,
                },
                ..EffectAnchor::frame(WORLD, world_float(first))
            },
            assets: SpriteChoice::Fixed(EXPLOSION),
            scale: SpriteScale::uniform(Q12(i32::from(scale)).to_f32()),
            ..SpriteRecipe::DEFAULT
        },
        count: 1,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: Vec3::ZERO },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::Path(path),
        ..ParticleRecipe::DEFAULT
    })
}

impl EffectBehavior for Renbaku {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut operations = Vec::new();
        if age == 0 {
            let camera = context
                .camera
                .as_ref()
                .context("renbaku requires the battle camera")?;
            let step = 200 + context.random.random_range(0..60);
            self.path = path(native(context.origin), native(camera.eye), step);
            operations.push(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(WORLD),
                origin: EffectAnchor::INVOCATION,
                // A zero axis mask places the frame at the world origin; heading +Z keeps world axes.
                axes: Vec3::ZERO,
                heading: FrameHeading::Direction(Vec3::Z),
                offset: Vec3::ZERO,
                reach: None,
                floor: false,
            }));
        }
        let index = age as usize;
        if EMISSION.contains(&age) {
            let point = self
                .path
                .get(index)
                .cloned()
                .context("renbaku requires the path of age 0")?;
            let chase = self.path.get(index + 1..).unwrap_or_default();
            for _ in 0..4 {
                let factor = context.random.random_range(0..0x1000) + 0x800;
                let offset = IVec3::new(
                    context.random.random_range(0..1728) - 864,
                    context.random.random_range(0..1728) - 864,
                    context.random.random_range(0..1728) - 864,
                );
                // The original stores the scale as a signed 16-bit word.
                let scale = Q12(factor).mul(0x170a) as i16;
                operations.push(explosion(point + offset, scale, chase));
            }
            if age.is_multiple_of(4) {
                operations.push(EffectOperation::sound(SoundRecipe::at(
                    0x7c,
                    EffectAnchor::frame(WORLD, world_float(point)).unshifted(),
                )));
            }
        }
        let mut root = context.branch(None, 0);
        root.start_all(operations)?;
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= RETURN_AGE))
    }
}
