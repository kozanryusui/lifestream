//! Defines HITMARK, gun fire from the first enemy that sweeps across a fixed glass circle in the arena.
//!
//! Glass Shatter plays [`HITMARK`](crate::enemy::hitmark::HITMARK) (enemy effect `0x7d`).
//! [`Hitmark`] is a mask-wide owner at fixed native points: it reads no recipient or source point.
//! A shot ray from the origin `O = (0, -1000, -4500)` sweeps across the vertical cylinder of radius
//! 3000 around native X/Z `(0, 1700)`.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Starts two gun-fire emitters on actor 4 (the first enemy slot) at model points `0x13` and `0x23`: flash offset 1500, ages 0..=44, with shells. |
//! | 0..=44 | Casts a ray; see below. |
//! | 44 | Releases every recipient without a visual event. |
//! | 45 | Returns; particles, sprites and gun fire finish their own lifetimes. |
//!
//! # Ray
//!
//! On age `a` the ray direction is `d = (sin(t), r % 512 - 256, cos(t))` in
//! Q12 with `t = trunc(1280 * a / 45) - 768` and a random value `r`. With
//! `dz = -6200`, `C = (dz * dz - 9000000) >> 12` and
//! `B = (2 * d.z * dz) >> 12`, the ray meets the cylinder when
//! `B * B - 16384 * C` is not negative. With `S` the truncated square root, the
//! contacts are `O + i16((d * k) >> 12)` for `k = trunc((-S - B) / 2)` and
//! `k = trunc((S - B) / 2)`.
//!
//! - Each contact starts twenty triangle particles and a `JO_C01` sprite
//!   (groups 4..=7, one per tick) at Q12 scale `0x1000`, 32 native units
//!   toward the camera.
//! - On even ages each contact draws a fan for one tick: eight triangles from
//!   the contact to `p(k) = (sin(0x200 k) * R >> 12, cos(0x200 k) * R >> 11, 0)`
//!   with `R = 1000 + r % 500` per corner, in the direction basis of
//!   `(contact.x, 0, contact.z - 1700)`. The center is gray 128, the rim black.
//! - The first ray that meets the cylinder plays sound `0x227` on channel 2 at
//!   the first contact.
//! - A ray that misses ends at native X -3300: `k = trunc(-3300 * 0x1000 / d.x)`.
//!   When the end point's native Z lies strictly between -3500 and 700, a
//!   `JO_C01` sprite at Q12 scale `0x4000` draws there, 128 native units toward
//!   the camera. Before the first contact a miss plays sound `0x1e7`.
//!
//! # Triangle particles
//!
//! A particle is the flat triangle `(0, -50, 0)`, `(-50, 50, 0)`,
//! `(50, 50, 0)` turned by its native Euler angles (Z, then X, then Y turns)
//! at its point, drawn additively for 15 ticks with gray `trunc(128 * n / 15)`
//! for the remaining ticks `n = 15..=1`. Its velocity is
//! `trunc(R(e) * d / 8)` for Euler `e = (r % 1792 - 896, r % 1792 - 896, 0)`
//! (Z, then X, then Y turns); its angles start at zero and change by
//! `(r & 1023) - 512` per tick on each axis. After each draw it moves, keeps
//! `0xc00 / 0x1000` of its X/Z velocity (arithmetic shift) and gains 200 Y
//! velocity.
//!
//! # Differences
//!
//! - The sound latch survives between casts in the original, so later casts
//!   play no contact sound and keep playing miss sounds. Every cast here
//!   starts with a clear latch (shared state between casts).
//! - A miss sound after a miss without a sprite pans from a point that mixes
//!   the previous X/Y with the new Z; Lifestream pans it from the end point
//!   (uninitialized values).
//! - The particles share a pool of 600 records; Lifestream has no such
//!   limit (capacity).

use super::frames::{world_frame, WORLD};
use crate::native::{world, world_vec, wrap};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Q12Vec3, Trig, Q12};

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::rotation::{euler_yxz, from_native_matrix};
use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ActorVisual, AnchorRadial, EffectAnchor, EffectOperation, ParticleDistribution,
        ParticleRecipe, Polygon, PolygonRecipe, PolygonShape, PolygonVertex, SoundRecipe,
        SoundVoice, SpriteAssetId, SpriteChoice, SpritePlayback, SpriteRecipe, SpriteScale,
        VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use crate::direction_basis;

use anyhow::Result;
use bevy::prelude::*;
use lifestream_formats::battle::GunfireWindow;
use lifestream_types::SoundChannel;
use rand::RngExt;
use std::sync::Arc;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F64RoundMasked;

/// Declares the `JO_C01` bank and the dispatch entry.
///
/// `JO_C01` has no image of its own; it draws the stage page `SEFFECT3`, and
/// packed palette `0x7807` gives row 0.
pub(crate) static HITMARK: EffectScript = EffectScript {
    name: "hitmark",
    assets: &[EffectAsset::Sprite(SpriteSource::new(
        MARK.0,
        "ff7/data/battle/magic/hitmark/jo_c01.s",
        SpriteTextures::Single("ff7/data/battle/seffect3.tex"),
        SpriteFrames::Range { start: 4, end: 8 },
        EffectBlend::Additive,
    ))],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Identifies the `JO_C01` bank, groups 4..=7.
const MARK: SpriteAssetId = SpriteAssetId(0);

/// Defines the native ray origin.
const ORIGIN: IVec3 = IVec3::new(0, -1000, -4500);
/// Defines the native X/Z center of the cylinder.
const CENTER: IVec2 = IVec2::new(0, 1700);
/// Defines the age of the last ray.
const LAST_AGE: u32 = 44;
/// Defines the draws of a triangle particle.
const PARTICLE_TICKS: i32 = 15;

/// Casts the rays and starts their contacts.
#[derive(Clone, Copy)]
struct Hitmark {
    /// Set by the first contact; it stops the miss sounds.
    latched: bool,
}

/// Supplies the invocation state cloned at each start.
static TEMPLATE: Hitmark = Hitmark { latched: false };

/// Builds a `JO_C01` sprite at a native point with a Q12 scale, moved `scale * 32 >> 12` native units toward the camera.
fn mark(point: IVec3, scale: i32) -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor {
                radial: AnchorRadial::Fixed {
                    distance: -Q12(scale).mul(32) as f32 * BATTLE_SCALE,
                },
                ..EffectAnchor::frame(WORLD, world(point))
            },
            assets: SpriteChoice::Fixed(MARK),
            playback: SpritePlayback::Bank,
            scale: SpriteScale::uniform(Q12(scale).to_f32()),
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

/// Builds the corners of a triangle particle for each of its draws.
fn particle(context: &mut EffectContext, contact: IVec3, direction: IVec3) -> Polygon {
    let x = context.random.random_range(0..1792) - 896;
    let y = context.random.random_range(0..1792) - 896;
    // Native Q12 scale 512 is one eighth; the rotated vector truncates to words.
    let turned =
        euler_yxz(IVec3::new(x, y, 0)) * (world_vec(direction.as_vec3()) / BATTLE_SCALE / 8.0);
    let mut velocity = Vec3::new(turned.x, -turned.y, -turned.z).trunc().as_ivec3();
    let steps = IVec3::new(
        context.random.random_range(0..1024) - 512,
        context.random.random_range(0..1024) - 512,
        context.random.random_range(0..1024) - 512,
    );
    let mut position = contact;
    let mut angles = IVec3::ZERO;
    let corners = [
        IVec3::new(0, -50, 0),
        IVec3::new(-50, 50, 0),
        IVec3::new(50, 50, 0),
    ];
    let frames: Vec<PolygonShape> = (0..PARTICLE_TICKS)
        .map(|age| {
            let rotation = euler_yxz(angles);
            let gray = color::flat(128 * (PARTICLE_TICKS - age) / PARTICLE_TICKS);
            let vertex = |corner: IVec3| PolygonVertex {
                position: world(position) + rotation * world_vec(corner.as_vec3()),
                offset: Vec2::ZERO,
                color: Vec3::splat(gray),
            };
            let shape = PolygonShape::Triangle(corners.map(vertex));
            position += velocity;
            // Arithmetic shifts round the damped X/Z velocity toward negative infinity.
            velocity.x = Q12(0xc00).mul(velocity.x);
            velocity.y += 200;
            velocity.z = Q12(0xc00).mul(velocity.z);
            angles += steps;
            shape
        })
        .collect();
    Polygon {
        delay: 0,
        frames: frames.into(),
    }
}

/// Builds the eight fan triangles at a contact for one draw.
fn fan(context: &mut EffectContext, contact: IVec3) -> Vec<Polygon> {
    let direction = Vec3::new(
        (contact.x - CENTER.x) as f32,
        0.0,
        (contact.z - CENTER.y) as f32,
    );
    let Some(basis) = direction_basis(direction) else {
        return Vec::new();
    };
    let rotation = from_native_matrix(&basis);
    let rim: Vec<Vec3> = (0..8)
        .map(|k| {
            let radius = 1000 + context.random.random_range(0..500);
            let local = Vec3::new(
                (TRIG.sin(Angle(0x200 * k)).mul(radius)) as f32,
                ((TRIG.cos(Angle(0x200 * k)).0 * radius) >> 11) as f32,
                0.0,
            );
            world(contact) + rotation * world_vec(local)
        })
        .collect();
    let center = PolygonVertex {
        position: world(contact),
        offset: Vec2::ZERO,
        color: Vec3::splat(color::flat(0x80)),
    };
    (0..8)
        .filter_map(|k| {
            let first = rim.get(k)?;
            let second = rim.get((k + 1) % 8)?;
            let edge = |position: Vec3| PolygonVertex {
                position,
                offset: Vec2::ZERO,
                color: Vec3::ZERO,
            };
            Some(Polygon {
                delay: 0,
                frames: Arc::new([PolygonShape::Triangle([
                    edge(*first),
                    edge(*second),
                    center.clone(),
                ])]),
            })
        })
        .collect()
}

impl EffectBehavior for Hitmark {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut operations = Vec::new();
        if age == 0 {
            operations.push(world_frame());
            for point in [0x13, 0x23] {
                operations.push(EffectOperation::ActorVisual(ActorVisual::Gunfire {
                    actor: 4,
                    point,
                    offset: 1500,
                    start: 0,
                    window: GunfireWindow {
                        frames: 45,
                        debris: true,
                    },
                }));
            }
        }
        if age <= LAST_AGE {
            let angle = (1280 * age as i32) / 45 - 768;
            let direction = IVec3::new(
                TRIG.sin(Angle(angle)).0,
                context.random.random_range(0..512) - 256,
                TRIG.cos(Angle(angle)).0,
            );
            let delta = IVec2::new(-CENTER.x, ORIGIN.z - CENTER.y);
            let c = Q12(delta.x * delta.x + delta.y * delta.y - 9_000_000).floor();
            let b = Q12(direction.x * delta.x + direction.z * delta.y).mul(2);
            let discriminant = b * b - 16384 * c;
            // Each axis narrows to a signed word.
            let reach = |distance: i32| {
                let offset: IVec3 = Q12Vec3(direction).scale(distance);
                ORIGIN + wrap(offset)
            };
            let mut polygons = Vec::new();
            if discriminant >= 0 {
                let root = f64::from(discriminant).sqrt() as i32;
                let contacts = [reach((-root - b) / 2), reach((root - b) / 2)];
                if !self.latched {
                    self.latched = true;
                    if let Some(first) = contacts.first() {
                        operations.push(EffectOperation::Sound {
                            voice: SoundVoice::Channel(SoundChannel::Channel2),
                            recipe: SoundRecipe::at(
                                0x227,
                                EffectAnchor::frame(WORLD, world(*first)),
                            ),
                        });
                    }
                }
                for contact in contacts {
                    for _ in 0..20 {
                        polygons.push(particle(context, contact, direction));
                    }
                    operations.push(mark(contact, 0x1000));
                }
                if age.is_multiple_of(2) {
                    for contact in contacts {
                        polygons.extend(fan(context, contact));
                    }
                }
            } else if direction.x != 0 {
                let distance = Q12::ratio(-3300 - ORIGIN.x, direction.x).0;
                let end = reach(distance);
                if -3500 < end.z && end.z < 700 {
                    operations.push(mark(end.with_x(-3300), 0x4000));
                }
                if !self.latched {
                    operations.push(EffectOperation::sound(SoundRecipe::at(
                        0x1e7,
                        EffectAnchor::frame(WORLD, world(end.with_x(-3300))),
                    )));
                }
            }
            if !polygons.is_empty() {
                operations.push(EffectOperation::Polygons(PolygonRecipe::new(
                    EffectAnchor::frame(WORLD, Vec3::ZERO),
                    polygons.into(),
                )));
            }
        }
        if age == LAST_AGE {
            for recipient in 0..context.recipients {
                context
                    .branch(Some(recipient), 0)
                    .start(EffectOperation::ReleaseRecipient)?;
            }
        }
        let mut root = context.branch(None, 0);
        root.start_all(operations)?;
        Ok(Flow::until(age > LAST_AGE))
    }
}
