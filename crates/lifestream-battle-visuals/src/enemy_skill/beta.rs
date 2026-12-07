//! Defines Beta (`blue/beata`), two turning fire meshes and a swirl of embers over the recipients.
//!
//! [`Beta`] runs at the recipients' center on the ground. It flashes the
//! screen, darkens the arena, draws the `BEATA_1` and `BEATA_2` meshes and
//! moves 120 embers through a field of 16 anchors.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x8c` at the recipients; raises the screen overlay over 10 frames. |
//! | 14 | Lowers the overlay over 36 frames; starts the meshes and the embers. |
//! | 14..=33 | Darkens the arena toward black by Q12 `(age - 14) * 204`. |
//! | 34..=63 | Holds the arena at Q12 3876. |
//! | 64..=71 | Brightens the arena: Q12 `4096 - (age - 64) * 512`. |
//! | 60 | Reveals every result. |
//! | 72 | Returns; the arena fade ends. |
//!
//! # Meshes
//!
//! Each mesh draws local ages 0..=50 at the center and turns by native yaw
//! `step * age`. With `base = trunc(3840 * 0x1000 / d)`, the Q12 scale is
//! `base + trunc(base / 3)` on X and Z and `base` on Y.
//!
//! | Mesh | Multiplier | `d` | Yaw step | Native Y |
//! | --- | --- | --- | --- | --- |
//! | `BEATA_1` | 50 | 2200 | -16 | 0 |
//! | `BEATA_2` | 200 | 2400 | -12 | -2500 |
//!
//! The raw control is 128 through local age 42, then `128 - (age - 42) * 16`;
//! it mixes the mesh colors toward black.
//!
//! # Embers
//!
//! Each of 120 embers starts at native X/Z `center + random % 8000 - 4000`;
//! a coordinate in `(-800, 800)` moves 800 units outward, `X <= 0` toward
//! negative. Its Y is `-(random % 3000)` and its divisor is
//! `86 + (x & 15) + (z & 15) + (y & 3) * 16`. After the draws of local ages
//! 0..=11 ten embers activate with a life of `34 + (random & 7)` frames, so
//! they first draw on the next frame. On each draw an ember finds the closest
//! anchor by Manhattan distance, scanning in table order; the anchor that held
//! the record before the last improvement is the second anchor. It moves by
//! `trunc(closest / divisor) + trunc((second >> 1) / divisor)` per axis, where
//! the values are the anchors' influence vectors. When the first anchor stays
//! the closest, the second anchor is the one of the previous ember's scan.
//! The anchors lie at their table positions plus the center.
//!
//! An ember draws a flat diamond with corners at logical pixel offsets
//! `(0, 0)`, `(1, 1)`, `(-1, 1)` and `(0, 2)` around its new point, raw RGB
//! `(66, 50, 34)`, and a Gouraud triangle from the new point (raw
//! `(48, 20, 16)`), the point 2 pixels below it (raw `(50, 22, 18)`) and its
//! previous point (raw `(4, 4, 4)`). Both draw additive.
//!
//! # Packed color
//!
//! No worker of this effect sets a [packed color](crate#packed-color), so the
//! meshes mix toward black as their control falls.
//!
//! # Differences
//!
//! - The original adds the center to the anchor table in place on every cast,
//!   so later casts move the anchors further. Lifestream adds the center to
//!   the table values once per cast, which is the first cast's behavior
//!   (shared state between casts).
//! - The second-anchor scan scratch keeps an earlier value in the original
//!   (shared state); Lifestream starts the scratch at anchor 0.

use crate::native::{native, world_float, wrap};
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::recipe::StageRamp;
use lifestream_fixed::Q12;

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId,
        MeshRecipe, MeshSample, OverlayRamp, Polygon, PolygonRecipe, PolygonShape, PolygonVertex,
        SoundPlacement, SoundRecipe,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, num::NonZeroU8};

/// Declares the two meshes and the dispatch entry.
pub(crate) static BETA: EffectScript = EffectScript {
    name: "beta",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 50 precedes world-unit conversion.
            scale: 50.0,
            texture_directory: Some("ff7/data/battle/blue/beata"),
            ..MeshSource::new(
                0,
                "ff7/data/battle/beata_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 200 precedes world-unit conversion.
            scale: 200.0,
            texture_directory: Some("ff7/data/battle/blue/beata"),
            ..MeshSource::new(
                1,
                "ff7/data/battle/beata_2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&Beta),
};

/// Plays the overlay, the arena fade, the meshes and the embers, then reveals every result.
#[derive(Clone, Copy)]
struct Beta;

/// Lists the field anchors: native position and influence vector.
const ANCHORS: [(IVec3, IVec3); 16] = [
    (
        IVec3::new(4100, -100, 2600),
        IVec3::new(-10000, -1000, 10000),
    ),
    (
        IVec3::new(-2600, -100, 4100),
        IVec3::new(-10000, -1000, -10000),
    ),
    (
        IVec3::new(-4100, -100, -2600),
        IVec3::new(10000, -1000, -10000),
    ),
    (
        IVec3::new(2600, -100, -4100),
        IVec3::new(10000, -1000, 10000),
    ),
    (IVec3::new(2700, -700, 3000), IVec3::new(-6000, -5500, 7000)),
    (
        IVec3::new(-3000, -700, 2700),
        IVec3::new(-7000, -6500, -6000),
    ),
    (
        IVec3::new(-2700, -700, -3000),
        IVec3::new(6000, -6500, -7000),
    ),
    (IVec3::new(3000, -700, -2700), IVec3::new(7000, -6000, 6000)),
    (
        IVec3::new(3400, -1800, 3400),
        IVec3::new(-4000, 1800, 10000),
    ),
    (
        IVec3::new(-3400, -1800, 3400),
        IVec3::new(-4000, 1800, -11000),
    ),
    (
        IVec3::new(-3400, -1800, -3400),
        IVec3::new(4000, 1800, -12000),
    ),
    (
        IVec3::new(3400, -1800, -3400),
        IVec3::new(4000, 1800, 12000),
    ),
    (
        IVec3::new(5500, -1300, -3300),
        IVec3::new(-3000, 9000, 9000),
    ),
    (
        IVec3::new(-3300, -1300, 5500),
        IVec3::new(-3000, 8000, -9000),
    ),
    (
        IVec3::new(-5500, -1300, -3300),
        IVec3::new(3000, 9000, -9000),
    ),
    (IVec3::new(3300, -1300, -5500), IVec3::new(3000, 8000, 9000)),
];

/// Defines the age that lowers the overlay and starts the meshes and the embers.
const START_AGE: u32 = 14;

/// Defines the age that reveals the results.
const REVEAL_AGE: u32 = 60;

/// Defines the age that clears the arena fade and returns.
const RETURN_AGE: u32 = 72;

/// Defines the mesh display duration in battle frames: local ages 0..=50.
const MESH_TICKS: i32 = 51;

/// Defines the ember pool size.
const EMBERS: usize = 120;

/// Defines the ember pool display duration in battle frames: local ages 0..=54.
const POOL_TICKS: usize = 55;

/// Darkens the stage from age 14 by 204 per frame for 20 frames, holds Q12 3876 and lightens it from age 64 by 512 per frame.
const DARKNESS: StageRamp = StageRamp {
    delay: 14,
    rise_step: 204 << 16,
    rise_frames: 20,
    hold: 3876,
    fall_age: 64,
    fall_from: 4096 << 16,
    fall_step: 512 << 16,
};

/// Builds a mesh clip with Q12 base scale `base`, yaw step `step` and native height `height`.
fn mesh(asset: usize, base: i32, step: i32, height: i32) -> MeshRecipe {
    let samples = (0..MESH_TICKS)
        .map(|age| {
            let control = if age < 42 { 128 } else { 128 - (age - 42) * 16 };
            let flat = Q12(base + base / 3).to_f32();
            MeshSample {
                transform: Transform {
                    translation: world_float(IVec3::new(0, height, 0)),
                    rotation: euler_yxz(IVec3::new(0, step * age, 0)),
                    scale: Vec3::new(flat, Q12(base).to_f32(), flat),
                },
                display_mix: color::keep(color::modulation(control)),
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: MeshAssetId(asset),
        anchor: EffectAnchor::INVOCATION.ground(),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds a corner at Bevy offset `position` with logical pixel offset `offset` and raw RGB `rgb`.
fn corner(position: Vec3, offset: Vec2, rgb: [u8; 3]) -> PolygonVertex {
    PolygonVertex {
        position,
        offset,
        color: color::flat_rgb(IVec3::new(
            i32::from(rgb[0]),
            i32::from(rgb[1]),
            i32::from(rgb[2]),
        )),
    }
}

/// Simulates the ember pool and returns its diamonds and triangles.
///
/// `center` is the native center on the ground; offsets are relative to it.
fn embers(context: &mut EffectContext, center: IVec3) -> Vec<Polygon> {
    /// Simulated ember state.
    struct Ember {
        /// Native position.
        position: IVec3,
        /// Movement divisor.
        divisor: i32,
        /// Remaining draws.
        life: i32,
        /// Diamond and triangle of each draw.
        frames: Vec<(PolygonShape, PolygonShape)>,
        /// Pool frames before the first draw.
        delay: u16,
    }
    let push = |coordinate: i32| match coordinate {
        1..800 => coordinate + 800,
        -799..=0 => coordinate - 800,
        _ => coordinate,
    };
    let mut pool: Vec<Ember> = (0..EMBERS)
        .map(|_| {
            let x = push(center.x + context.random.random_range(0..8000) - 4000);
            let z = push(center.z + context.random.random_range(0..8000) - 4000);
            let y = -context.random.random_range(0..3000);
            Ember {
                position: wrap(IVec3::new(x, y, z)),
                divisor: (x & 15) + 0x56 + (z & 15) + (y & 3) * 16,
                life: 0,
                frames: Vec::new(),
                delay: 0,
            }
        })
        .collect();
    let anchors: Vec<(IVec3, IVec3)> = ANCHORS
        .iter()
        .map(|(position, influence)| (wrap(*position + center), *influence))
        .collect();
    let mut second = 0;
    let mut active = 0;
    for age in 0..POOL_TICKS {
        for ember in pool.iter_mut().filter(|ember| ember.life != 0) {
            let mut best = i32::MAX;
            let mut runner = i32::MAX;
            let mut closest = 0;
            for (index, (position, _)) in anchors.iter().enumerate() {
                let distance = (ember.position - *position).abs().element_sum();
                if distance < best {
                    if best < runner {
                        runner = best;
                        second = closest;
                    }
                    best = distance;
                    closest = index;
                }
            }
            let near = anchors.get(closest).map_or(IVec3::ZERO, |anchor| anchor.1);
            let far = anchors.get(second).map_or(IVec3::ZERO, |anchor| anchor.1);
            let divisor = ember.divisor.max(1);
            let step = wrap(near / divisor + (far >> 1_i32) / divisor);
            let next = wrap(ember.position + step);
            let new = world_float(next - center);
            let old = world_float(ember.position - center);
            let diamond = PolygonShape::Quad([
                corner(new, Vec2::new(0.0, 0.0), [0x42, 0x32, 0x22]),
                corner(new, Vec2::new(1.0, 1.0), [0x42, 0x32, 0x22]),
                corner(new, Vec2::new(-1.0, 1.0), [0x42, 0x32, 0x22]),
                corner(new, Vec2::new(0.0, 2.0), [0x42, 0x32, 0x22]),
            ]);
            let streak = PolygonShape::Triangle([
                corner(new, Vec2::ZERO, [0x30, 0x14, 0x10]),
                corner(new, Vec2::new(0.0, 2.0), [0x32, 0x16, 0x12]),
                corner(old, Vec2::ZERO, [4, 4, 4]),
            ]);
            ember.frames.push((diamond, streak));
            ember.position = next;
            ember.life -= 1;
        }
        // Ten embers activate after the draws of local ages 0..=11.
        if age < 12 {
            for ember in pool.iter_mut().skip(active).take(10) {
                ember.life = 34 + context.random.random_range(0..8);
                ember.delay = age as u16 + 1;
            }
            active += 10;
        }
    }
    pool.into_iter()
        .filter(|ember| !ember.frames.is_empty())
        .flat_map(|ember| {
            let (diamonds, streaks): (Vec<_>, Vec<_>) = ember.frames.into_iter().unzip();
            [
                Polygon {
                    delay: ember.delay,
                    frames: diamonds.into(),
                },
                Polygon {
                    delay: ember.delay,
                    frames: streaks.into(),
                },
            ]
        })
        .collect()
}

impl EffectBehavior for Beta {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut operations = Vec::new();
        if age == 0 {
            operations.push(EffectOperation::sound(SoundRecipe {
                sound: 0x8c,
                placement: SoundPlacement::Recipients,
            }));
            operations.push(EffectOperation::ScreenOverlay(OverlayRamp::Rise {
                updates: NonZeroU8::new(10).context("overlay duration is zero")?,
            }));
            // The arena RGB clears to black on age 14; the fade weight is zero before it.
            operations.push(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(DARKNESS.weights(RETURN_AGE)),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Mix,
            });
        }
        if age == START_AGE {
            operations.push(EffectOperation::ScreenOverlay(OverlayRamp::Reverse {
                updates: NonZeroU8::new(36).context("overlay duration is zero")?,
            }));
            // Base scales are trunc(0xf00 * 0x1000 / 2200) and trunc(0xf00 * 0x1000 / 2400).
            operations.push(EffectOperation::Mesh(mesh(
                0,
                Q12::ratio(0xf00, 2200).0,
                -16,
                0,
            )));
            operations.push(EffectOperation::Mesh(mesh(
                1,
                Q12::ratio(0xf00, 2400).0,
                -12,
                -2500,
            )));
            let origin = context.origin;
            let center = native(origin.with_y(0.0));
            let polygons = embers(context, center);
            operations.push(EffectOperation::Polygons(PolygonRecipe::new(
                EffectAnchor::INVOCATION.ground(),
                polygons.into(),
            )));
        }
        let mut branch = context.branch(None, 0);
        branch.start_all(operations)?;
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= RETURN_AGE))
    }
}
