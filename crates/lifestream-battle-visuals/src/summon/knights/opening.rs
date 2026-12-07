//! Builds Knights of the Round's opening: the sunken arena receiver, its fragments and the tube.
//!
//! At main age 15 the parent timeline captures the arena below frame 0 and
//! starts the receiver, the fragment births and the recipient lifts; the tube
//! starts at 25. Positions use frame 0's native axes (X right, Y down, Z
//! forward); native `(x, y, z)` converts to Bevy `(x, -y, -z) * 0.01`.
//!
//! # Receiver
//!
//! The receiver is a radial grid of 32 segments. Ring `r < 16` has native
//! radius `r * 0x120` and texture radius `r * 6` texels, ring 16 radius
//! `0x11d0` and texture radius 95, around texel `(96, 96)` of the 196 x 196
//! capture. On its ages 1..=39 every ring `r < 16` sinks to native
//! `Y = h * (0x1000 - e_r) >> 12` with `e_r = ease(r / 15, -0x3ff)`, where
//!
//! | Ages | `h` | Gray `p` | Gray `q` |
//! | --- | --- | --- | --- |
//! | 1..=9 | `ease(age / 10, 0x2ff) * 1000` | `0x80 - e * 0x20` | `0x80 - e * 0x60` |
//! | 10..=39 | `1000 + ease((age - 10) / 30, 0) * 500` | `0x60 - e * 0x60` | `0x20 - e * 0x20` |
//!
//! and `e` is the same row's easing. Ring `r < 16` draws gray
//! `p + (q - p) * k * e_r` with `k = h * 0x1000 / 2500` Q12, where gray `0x80`
//! draws the image unchanged. Ring 16 keeps height zero and gray `0x80`.
//!
//! The ring grays are affine in `g_r = 1 - e_r`: `gray = P + Q * g_r` with
//! `P = p + (q - p) * k` and `Q = (p - q) * k`. The inner bands carry vertex
//! gray `g_r` and mix toward `P / (1 - Q)` with weight `1 - Q`; the outer band
//! carries gray 0 inside and 1 outside and mixes toward white with weight `P`.
//!
//! # Fragments
//!
//! Over 40 frames the emitter starts `rate >> 8` fragments per frame, with
//! `rate = 0x700` over ages 0..10 and `(0x1000 - (age - 10) * 0x1000 / 30) * 0x700 >> 12`
//! after. A fragment is a square of one or two window pixels that shows the
//! capture texels from `(94, 94)` on. It starts on the receiver surface at
//! angle `0..0x7ff` and radius `(ease(u, 0x1ff) / 2 + 1/2) * 0x1200`, moves
//! by native `(x / 64, -(200..=299), z / 64)` per frame and keeps `0xd00 / 0x1000`
//! of its speed after each frame. It draws ten frames: gray `0x80` for five,
//! then fading by `0x1000 / 5` per frame.
//!
//! # Tube
//!
//! `TUBE_1` turns by native yaw `age * 32` for 58 frames at Q12 scale
//! `(0x2f52, sy, 0x2f52)`. Over ages 0..30 `sy` grows as `age * 0x2000 / 30`.
//! From age 30 `sy` is `0x1000` and three segments 8000 native units apart
//! scroll by 500 per frame along mesh-local Y; their texture V alternates
//! between `v` and `0.98046875 - v`. From age 48 the inverse fade rises by
//! `0x1000 / 10` per frame.

use super::{super::GUARD_WAIT, phase::eased, FRAME, TUBE_1, TUBE_1_MIRROR};
use crate::native::{velocity_vec, world_vec};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{RadialRing, RadialSource},
    recipe::{
        CaptureRecipe, CaptureSlot, CaptureSubject, CaptureView, MeshAnimation, MeshAssetId,
        MeshRecipe, MeshSample, MeshTexture, ParticleIntegrator, PointImage, PointMotion,
        PointParticle, PointRecipe, PointShape, PointTexture, PolygonBlend,
    },
    BATTLE_SCALE,
};
use lifestream_render::model::ModelDepth;

use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};
use std::{collections::BTreeMap, sync::Arc};

/// Identifies the receiver's inner fifteen bands.
pub(super) const RECEIVER: MeshAssetId = MeshAssetId(20);

/// Identifies the receiver's outer band.
pub(super) const RECEIVER_EDGE: MeshAssetId = MeshAssetId(21);

/// Defines the capture image width and height in pixels.
const IMAGE: u32 = 196;

/// Defines the texture center of the receiver in capture texels.
const UV_CENTER: f32 = 96.0;

/// Defines the receiver's segment count.
pub(super) const SEGMENTS: u16 = 32;

/// Defines the receiver's last drawn age.
const RECEIVER_AGES: u32 = 39;

/// Returns the eased Q12 parameter `e` of the receiver's height and gray rows at an age.
fn row(age: u32) -> i32 {
    match age {
        0 => 0,
        1..10 => eased(Q12::ratio(age as i32, 10).0, 0x2ff),
        _ => eased(Q12::ratio((age.min(RECEIVER_AGES) - 10) as i32, 30).0, 0),
    }
}

/// Returns the receiver's native center height `h` at an age; ages from 40 hold the age-39 value.
fn center(age: u32) -> i32 {
    let e = row(age);
    match age {
        0..10 => Q12(e).mul(1000),
        _ => Q12(e).mul(500) + 1000,
    }
}

/// Returns ring `ring`'s Q12 falloff `e_r = ease(r / 15, -0x3ff)`.
fn falloff(ring: i32) -> i32 {
    eased(Q12::ratio(ring, 15).0, -0x3ff)
}

/// Returns ring `ring`'s native height at an age; ring 16 stays at zero.
fn ring_height(age: u32, ring: i32) -> i32 {
    if ring >= 16 {
        return 0;
    }
    Q12(falloff(ring)).complement().mul(center(age))
}

/// Returns the receiver's native height at a native radius, interpolated between rings.
///
/// The radius selects ring `radius / 0x120` and the fraction of the ring step
/// in sixths; radii from ring 16 on return zero.
pub(super) fn surface(age: u32, radius: i32) -> i32 {
    let steps = radius / 0x30;
    let ring = steps / 6;
    if ring >= 16 {
        return 0;
    }
    let inner = ring_height(age, ring);
    inner + Q12::ratio(steps % 6, 6).mul(ring_height(age, ring + 1) - inner)
}

/// Returns a recipient's native lift below its birth height at the lift's age `age` in `0..39`.
///
/// The recipient samples the receiver at its horizontal distance from the
/// frame origin divided by `0x30` once more, so the lift reads ring
/// `distance / 0x30 / 0x30 / 6`.
pub(super) fn sink(age: u32, distance: i32) -> i32 {
    surface(age, distance / 0x30)
}

/// Builds the inner rings of the receiver: rings 0..=15 lie `0x120` apart, the
/// image radius grows by 6 pixels per ring and the gray falls with the ring's falloff.
fn inner_rings() -> Vec<RadialRing> {
    (0..16)
        .map(|ring| RadialRing {
            radius: ring * 0x120,
            uv_radius: (ring * 6) as f32,
            shade: Q12(0x1000 - falloff(ring)).to_f32(),
        })
        .collect()
}

/// Returns an inner ring's native height at the receiver age given as pose index.
fn inner_height(age: u16, ring: usize) -> i32 {
    // The ring count bounds the index to 0..16, so the conversion is exact.
    ring_height(u32::from(age), ring as i32)
}

/// Builds the outer band's rings: ring 15 at gray 0 and ring 16 at gray 1, both flat.
fn edge_rings() -> Vec<RadialRing> {
    vec![
        RadialRing {
            radius: 15 * 0x120,
            uv_radius: 90.0,
            shade: 0.0,
        },
        RadialRing {
            radius: 0x11d0,
            uv_radius: 95.0,
            shade: 1.0,
        },
    ]
}

/// Returns the outer band's native height, which stays at zero.
fn edge_height(_age: u16, _ring: usize) -> i32 {
    0
}

/// Declares the receiver's inner bands with a height pose per receiver age 0..=39.
pub(super) const RECEIVER_SOURCE: RadialSource = RadialSource {
    asset: RECEIVER,
    rings: inner_rings,
    poses: RECEIVER_AGES as u16 + 1,
    height: inner_height,
    ..EDGE_SOURCE
};

/// Declares the receiver's flat outer band.
pub(super) const RECEIVER_EDGE_SOURCE: RadialSource = EDGE_SOURCE;

/// Declares an opaque flat receiver part that binds the capture at birth.
const EDGE_SOURCE: RadialSource = RadialSource {
    asset: RECEIVER_EDGE,
    rings: edge_rings,
    segments: SEGMENTS,
    center_z: 0,
    uv_center: UV_CENTER,
    uv_size: IMAGE as f32,
    poses: 1,
    height: edge_height,
    blend: EffectBlend::Opaque,
    depth: ModelDepth::Automatic,
};

/// Builds the arena capture below frame 0.
///
/// The native view rows `(0x400, 0, 0)`, `(0, 0, -0x400)` and `(0, 0x400, 0)`
/// with translation `(0, 0, 0x1800)` look down on frame 0 from native 6144
/// units at a quarter scale. The 196 x 196 image uses focal length `0x200`:
/// field of view `2 * atan(98 / 512)`.
pub(super) fn capture() -> CaptureRecipe {
    CaptureRecipe {
        view: CaptureView::Native {
            anchor: FRAME,
            matrix: Mat3::from_cols(
                Vec3::new(0.25, 0.0, 0.0),
                Vec3::new(0.0, 0.0, 0.25),
                Vec3::new(0.0, -0.25, 0.0),
            ),
            translation: Vec3::new(0.0, 0.0, 6144.0),
            fov: 2.0 * (98.0f32 / 512.0).atan(),
        },
        slot: CaptureSlot(0),
        subject: CaptureSubject::Arena(0),
        key: false,
        size: UVec2::splat(IMAGE),
        // The main timeline frees the capture at main age 1130, 1115 frames after
        // it starts. The owner drains when the party restoration guard returns,
        // at most GUARD_WAIT + 1 frames later: 1115 + 240 + 1 = 1356.
        ticks: (1115 + GUARD_WAIT + 1) as u16,
    }
}

/// Returns the receiver's gray mixes `(inner, edge)` at an age.
///
/// See the module header for the affine gray rule.
fn mixes(age: u32) -> (Vec4, Vec4) {
    let e = row(age);
    let (p, q) = match age {
        0..10 => (0x80 - Q12(e).mul(0x20), 0x80 - Q12(e).mul(0x60)),
        _ => (0x60 - Q12(e).mul(0x60), 0x20 - Q12(e).mul(0x20)),
    };
    let k = Q12::ratio(center(age), 2500).to_f32();
    // Gray 0x80 draws the image unchanged.
    let (p, q) = (color::modulation(p), color::modulation(q));
    let offset = p + (q - p) * k;
    let slope = (p - q) * k;
    let weight = 1.0 - slope;
    let target = if weight > 0.0 { offset / weight } else { 0.0 };
    (
        Vec3::splat(target.min(1.0)).extend(weight),
        Vec3::ONE.extend(offset.clamp(0.0, 1.0)),
    )
}

/// Builds the receiver's two parts, drawn over its ages 1..=39 in frame 0.
pub(super) fn receiver() -> [MeshRecipe; 2] {
    let samples = |edge: bool| {
        (1..=RECEIVER_AGES)
            .map(|age| {
                let (inner, outer) = mixes(age);
                MeshSample {
                    display_mix: if edge { outer } else { inner },
                    // The inner part draws the height pose of its age.
                    shape: if edge { 0.0 } else { age as f32 },
                    ..MeshSample::IDENTITY
                }
            })
            .collect::<Vec<_>>()
    };
    [(RECEIVER, false), (RECEIVER_EDGE, true)].map(|(mesh, edge)| MeshRecipe {
        mesh,
        anchor: FRAME,
        texture: MeshTexture::Capture(CaptureSlot(0)),
        animation: MeshAnimation::Samples(samples(edge).into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Defines the fragment texel corner: the emitter's zero X/Z give `0x1200 * 0xbd / 0x2400 = 94`.
const FRAGMENT_TEXEL: f32 = 94.0;

/// Returns the fragments that the emitter starts at its age, one pool per pixel size.
///
/// `delay` frames of each fragment pass before its first draw: the pools start
/// with the position, speed and gray of the fragment's age `delay`.
pub(super) fn fragments(age: u32, delay: u32, random: &mut SmallRng) -> Vec<PointRecipe> {
    if age >= 40 {
        return Vec::new();
    }
    let rate = if age < 10 {
        0x700
    } else {
        Q12(0x1000 - Q12::ratio(age as i32 - 10, 30).0).mul(0x700)
    };
    let colors: Arc<[Vec3]> = (delay as i32..10)
        .map(|age: i32| {
            let gray = if age < 5 {
                0x80
            } else {
                Q12(0x1000 - Q12::ratio(age - 5, 5).0).mul(0x80)
            };
            // Gray 0x80 draws the texels unchanged.
            Vec3::splat(color::modulation(gray))
        })
        .collect();
    let mut pools: BTreeMap<i32, Vec<PointParticle>> = BTreeMap::new();
    for _ in 0..(rate >> 8) {
        let size = random.random_range(0..2) + 1;
        let angle = random.random_range(0..0x800) as f32 * Angle::RADIANS_PER_UNIT;
        let radius =
            Q12(Q12(0x800).mul(eased(random.random_range(0..0x1000), 0x1ff)) + 0x800).mul(0x1200);
        let x = Q12::from_f32_trunc(angle.sin()).mul(radius);
        let z = Q12::from_f32_trunc(angle.cos()).mul(radius);
        let y = surface(age, radius);
        let rise = -(random.random_range(0..100) + 200);
        let mut position = IVec3::new(x, y, z);
        let mut velocity = IVec3::new(Q12(0x40).mul(x), rise, Q12(0x40).mul(z));
        for _ in 0..delay {
            position += velocity;
            velocity = Q12(0xd00).mul_ivec3(velocity);
        }
        pools.entry(size).or_default().push(PointParticle {
            position: world_vec(position.as_vec3()),
            velocity: velocity_vec(velocity.as_vec3()),
            colors: colors.clone(),
        });
    }
    pools
        .into_iter()
        .map(|(size, points)| {
            let texels = size as f32;
            PointRecipe {
                // A window pixel is half a logical pixel.
                shape: PointShape::Square(texels * 0.5),
                blend: PolygonBlend::Opaque,
                motion: PointMotion {
                    integrator: ParticleIntegrator::PositionFirst,
                    velocity_scale: Vec3::splat(Q12(0xd00).to_f32()),
                    ..PointMotion::DEFAULT
                },
                texture: Some(PointTexture {
                    image: PointImage::Capture(CaptureSlot(0)),
                    uv: Rect::new(
                        FRAGMENT_TEXEL / IMAGE as f32,
                        FRAGMENT_TEXEL / IMAGE as f32,
                        (FRAGMENT_TEXEL + texels) / IMAGE as f32,
                        (FRAGMENT_TEXEL + texels) / IMAGE as f32,
                    ),
                }),
                ..PointRecipe::new(FRAME, points.into())
            }
        })
        .collect()
}

/// Defines the tube segment length in native mesh units.
const SEGMENT: f32 = 8000.0;

/// Defines the tube's Q12 X and Z scale.
const WIDTH: f32 = Q12(0x2f52).to_f32();

/// Returns the opening tube's mesh clips that start at the tube's age `start`.
///
/// The growth clip starts at age 0; each scrolling segment starts on the
/// first age that draws it, from age 30.
pub(super) fn tube(start: u32) -> Vec<MeshRecipe> {
    let pose = |age: u32, height: f32, offset: f32| {
        let rotation = euler_yxz(IVec3::new(0, (age as i32) << 5, 0));
        let scale = Vec3::new(WIDTH, height, WIDTH);
        // The native mesh-local Y offset converts to Bevy -Y at 0.01, before scale and turn.
        let shift = Vec3::new(0.0, -offset * BATTLE_SCALE, 0.0);
        let fade = Q12::ratio(age.saturating_sub(48) as i32, 10).0;
        MeshSample {
            transform: Transform {
                translation: rotation * (scale * shift),
                rotation,
                scale,
            },
            display_mix: color::keep(color::inverse_level(fade)),
            ..MeshSample::IDENTITY
        }
    };
    let growth = (0..30u32)
        .map(|age| {
            let height = Q12(Q12::ratio(age as i32, 30).mul(0x2000)).to_f32();
            pose(age, height, 0.0)
        })
        .collect::<Vec<_>>();
    let mut clips = vec![(0, TUBE_1, growth)];
    // Segment m sits at offset 8000 * m - 500 * age and mirrors when m is odd.
    let mut segments: BTreeMap<i32, (u32, Vec<MeshSample>)> = BTreeMap::new();
    for age in 30..58u32 {
        let mut offset = (16000 - (age as i32 * 500) % 16000) as f32;
        if offset >= SEGMENT {
            offset -= SEGMENT;
        }
        for repeat in 0..3 {
            let shift = offset - SEGMENT * repeat as f32;
            let segment = ((shift + age as f32 * 500.0) / SEGMENT).round() as i32;
            segments
                .entry(segment)
                .or_insert_with(|| (age, Vec::new()))
                .1
                .push(pose(age, 1.0, shift));
        }
    }
    clips.extend(segments.into_iter().map(|(segment, (start, samples))| {
        let mesh = if segment.rem_euclid(2) == 1 {
            TUBE_1_MIRROR
        } else {
            TUBE_1
        };
        (start, mesh, samples)
    }));
    clips
        .into_iter()
        .filter(|(age, ..)| *age == start)
        .map(|(_, mesh, samples)| MeshRecipe {
            mesh,
            anchor: FRAME,
            animation: MeshAnimation::Samples(samples.into()),
            ..MeshRecipe::DEFAULT
        })
        .collect()
}
