//! Builds the TIMEDMG receiver grid and the `TAMA` and `HARI` sprite quads as screen-space frames.
//!
//! Every builder returns a frame per local age `0..=44`. Positions are
//! mesh-local logical viewport pixels relative to the screen origin of the
//! mesh, X right and Y up; the original's screen Y points down, so each
//! builder negates Y. The original projects view-space points with the focal
//! length equal to the projection distance `0x200`, so a view point `v`
//! (X right, Y down, Z forward) lies `v.xy * 0x200 / v.z` pixels from the
//! projection center.

use crate::native::word;
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{FrameMesh, FrameQuad, FrameVertices};

use anyhow::Result;
use bevy::prelude::*;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F64RoundMasked;

/// Defines the number of drawn local ages of each child.
pub(super) const AGES: i32 = 45;

/// Defines the projection distance in native view units.
const DISTANCE: i32 = 0x200;

/// Defines the grid radius in logical pixels.
const RADIUS: i32 = 60;

/// Defines the number of grid rings; ring 16 is the fixed boundary.
const RINGS: usize = 17;

/// Defines the number of grid points on a ring.
const SEGMENTS: usize = 16;

/// Defines the edge of the captured image in logical pixels: `2 * 60 + 1`.
pub(super) const IMAGE: u32 = 2 * RADIUS as u32 + 1;

/// Defines the width and height of `timedmg.tex` in texels.
const TEXTURE: f32 = 128.0;

/// Holds an SPT record of group 0 in SPT units and texels.
struct Record {
    /// Geometry origin in SPT units, X right and Y down.
    origin: IVec2,
    /// Texture origin in texels.
    texel: IVec2,
}

/// Lists the eight `HARI` records: two columns of four rows, each 32 by 32.
const HARI: [Record; 8] = [
    Record {
        origin: IVec2::new(-32, -128),
        texel: IVec2::new(1, 1),
    },
    Record {
        origin: IVec2::new(0, -128),
        texel: IVec2::new(32, 1),
    },
    Record {
        origin: IVec2::new(-32, -96),
        texel: IVec2::new(1, 32),
    },
    Record {
        origin: IVec2::new(0, -96),
        texel: IVec2::new(32, 32),
    },
    Record {
        origin: IVec2::new(-32, -64),
        texel: IVec2::new(1, 64),
    },
    Record {
        origin: IVec2::new(0, -64),
        texel: IVec2::new(32, 64),
    },
    Record {
        origin: IVec2::new(-32, -32),
        texel: IVec2::new(1, 96),
    },
    Record {
        origin: IVec2::new(0, -32),
        texel: IVec2::new(32, 96),
    },
];

/// Defines the `TAMA` record, 32 by 32.
const TAMA: Record = Record {
    origin: IVec2::new(-16, -16),
    texel: IVec2::new(64, 0),
};

/// Defines the record width and height in SPT units and texels.
const RECORD: i32 = 32;

/// Returns the receiver height `H`, the sine phase and the Q12 warp amplitude at a receiver age.
fn receiver_state(age: i32) -> (i32, i32, i32) {
    match age {
        0..=9 => (1500 * age / 10, 0, 0),
        10..=14 => (1500, 0, 0),
        15..=19 => (
            1500 - 1500 * (age - 15) / 5,
            -512 * age,
            512 * (age - 15) / 5,
        ),
        20..=34 => (0, -512 * age, 512),
        _ => (0, -512 * age, 512 - 512 * (age - 35) / 10),
    }
}

/// Returns the raw sprite RGB `C` and the `TAMA` ring radius in native units at a sprite age.
fn sprite_state(age: i32) -> (i32, i32) {
    match age {
        0..=9 => (128 * age / 10, 1000 * age / 10),
        10..=34 => (128, 1000),
        _ => (128 - 128 * (age - 35) / 10, 1000 + 4000 * (age - 35) / 10),
    }
}

/// Appends an SPT record as a quad whose corners `transform` maps to screen pixel offsets, Y down.
fn push_record(
    record: &Record,
    transform: impl Fn(Vec2) -> Vec2,
    color: Vec4,
    quads: Option<&mut Vec<FrameQuad>>,
    frame: &mut FrameVertices,
) {
    // SPT geometry multiplies origin and size by 8.
    let low = record.origin.as_vec2() * 8.0;
    let high = low + Vec2::splat((RECORD * 8) as f32);
    // UV extents span `size - 1` texels from a half-texel origin.
    let uv_low = (record.texel.as_vec2() + 0.5) / TEXTURE;
    let uv_high = uv_low + Vec2::splat((RECORD - 1) as f32) / TEXTURE;
    let base = frame.positions.len();
    // Corner order: (low, low), (low X, high Y), (high X, low Y), (high, high).
    for corner in [
        low,
        Vec2::new(low.x, high.y),
        Vec2::new(high.x, low.y),
        high,
    ] {
        let screen = transform(corner);
        frame.positions.push(Vec3::new(screen.x, -screen.y, 0.0));
        frame.colors.push(color);
    }
    if let Some(quads) = quads {
        quads.push(FrameQuad {
            vertices: [base, base + 1, base + 2, base + 3],
            uvs: [
                uv_low,
                Vec2::new(uv_low.x, uv_high.y),
                Vec2::new(uv_high.x, uv_low.y),
                uv_high,
            ],
        });
    }
}

/// Builds the 17 by 16 receiver grid with UVs over the captured image.
///
/// Ring `j` has radius `trunc(60 * j / 16)` pixels and height weight
/// `w = f * f >> 12` with `f = trunc((60 - radius) * 0x1000 / 60)`. Rings
/// `0..=15` rise to `z = H * w >> 12` native units, project through the
/// diagonal Q12 `0x4000` transform at four projection distances, so a point
/// moves to `p * 0x200 / (z + 0x200)`, and then expand by the radial wave
/// `p * (0x1000 + (sin(100 * |p| + phase) * warp >> 12)) >> 12`. Ring 16
/// keeps its initial points. The image coordinate is `(p + 60) / 121`.
pub(super) fn receiver() -> Result<FrameMesh> {
    let mut initial = Vec::with_capacity(RINGS * SEGMENTS);
    for ring in 0..RINGS as i32 {
        let radius = RADIUS * ring / 16;
        let falloff = Q12::ratio(RADIUS - radius, RADIUS).0;
        for segment in 0..SEGMENTS as i32 {
            let angle = 256 * segment;
            let point = IVec2::new(
                TRIG.sin(Angle(angle)).mul(radius),
                TRIG.cos(Angle(angle)).mul(radius),
            );
            initial.push((point, Q12(falloff).mul(falloff)));
        }
    }
    let index = |ring: usize, segment: usize| ring * SEGMENTS + segment % SEGMENTS;
    let uv = |vertex: usize| {
        initial
            .get(vertex)
            .map(|(point, _)| (point + RADIUS).as_vec2() / IMAGE as f32)
            .unwrap_or_default()
    };
    let mut quads = Vec::with_capacity((RINGS - 1) * SEGMENTS);
    for ring in 0..RINGS - 1 {
        for segment in 0..SEGMENTS {
            let vertices = [
                index(ring, segment),
                index(ring, segment + 1),
                index(ring + 1, segment),
                index(ring + 1, segment + 1),
            ];
            quads.push(FrameQuad {
                vertices,
                uvs: vertices.map(uv),
            });
        }
    }
    let mut frames = Vec::with_capacity(AGES as usize);
    for age in 0..AGES {
        let (height, phase, warp) = receiver_state(age);
        let mut frame = FrameVertices {
            positions: Vec::with_capacity(initial.len()),
            colors: vec![Vec4::ONE; initial.len()],
            uvs: None,
        };
        for (vertex, (point, weight)) in initial.iter().enumerate() {
            let mut screen = *point;
            if vertex < (RINGS - 1) * SEGMENTS {
                let z = Q12(*weight).mul(height);
                // The screen point floors the projected offset from the integer center.
                screen = (point.as_vec2() * DISTANCE as f32 / (z + DISTANCE) as f32)
                    .floor()
                    .as_ivec2();
                if warp != 0 {
                    let distance = (screen.as_vec2().length()) as i32;
                    let factor = 0x1000 + (TRIG.sin(Angle(100 * distance + phase)).mul(warp));
                    screen = IVec2::new(Q12(factor).mul(screen.x), Q12(factor).mul(screen.y));
                }
            }
            frame
                .positions
                .push(Vec3::new(screen.x as f32, -screen.y as f32, 0.0));
        }
        frames.push(frame);
    }
    Ok(FrameMesh { quads, frames })
}

/// Builds the four `TAMA` rings of sixteen quads each.
///
/// Ring task `t` starts at native rotation `(0, 0, 512 * t)` and turns by
/// `(16, 192, 64)` after each draw of ages `0..=34`. Point `k` lies at
/// `(sin(256k) * r >> 12, sin(1024k) * r >> 15, cos(256k) * r >> 12)`,
/// turned by `Ry * Rx * Rz` and moved five projection distances forward. Its
/// projected offset `q` places the quad center at `q / 5` pixels; the quad
/// uses Q12 scale `0x400` at that depth, so a geometry unit spans `1 / 20` pixel.
/// A point at or behind the camera does not project; the quad then keeps the
/// offset of the last projected point.
pub(super) fn tama() -> Result<FrameMesh> {
    let mut quads = Vec::with_capacity(64);
    let mut frames = Vec::with_capacity(AGES as usize);
    let mut last = Vec2::ZERO;
    for age in 0..AGES {
        let (raw, radius) = sprite_state(age);
        let color = Vec3::splat(color::modulation(raw)).extend(1.0);
        let steps = age.min(35);
        let mut frame = FrameVertices {
            positions: Vec::with_capacity(256),
            colors: Vec::with_capacity(256),
            uvs: None,
        };
        for task in 0..4 {
            let angles = IVec3::new(16 * steps, 192 * steps, 512 * task + 64 * steps).as_vec3()
                * Angle::RADIANS_PER_UNIT;
            // Native column-vector rotation: Rz applies first, then Rx, then Ry.
            let rotation = Mat3::from_rotation_y(angles.y)
                * Mat3::from_rotation_x(angles.x)
                * Mat3::from_rotation_z(angles.z);
            for point in 0..16 {
                let local = IVec3::new(
                    word(TRIG.sin(Angle(256 * point)).mul(radius)),
                    word((TRIG.sin(Angle(1024 * point)).0 * radius) >> 15),
                    word(TRIG.cos(Angle(256 * point)).mul(radius)),
                );
                let view = rotation * local.as_vec3() + Vec3::new(0.0, 0.0, (5 * DISTANCE) as f32);
                if view.z > 0.0 {
                    last = (view.truncate() * DISTANCE as f32 / view.z).floor();
                }
                let center = last / 5.0;
                push_record(
                    &TAMA,
                    |corner| center + corner / 20.0,
                    color,
                    (age == 0).then_some(&mut quads),
                    &mut frame,
                );
            }
        }
        frames.push(frame);
    }
    Ok(FrameMesh { quads, frames })
}

/// Builds the two `HARI` emissions of eight quads each.
///
/// Both lie two projection distances forward, so a view unit spans half a
/// pixel. The first emission turns by the signed word `age << 8` about the
/// view Z axis after Q12 scale `(0x200, 0x200)`; the second turns by that
/// angle divided by 12, truncated, after Q12 scale `(0x200, 0x180)`.
pub(super) fn hari() -> Result<FrameMesh> {
    let mut quads = Vec::with_capacity(16);
    let mut frames = Vec::with_capacity(AGES as usize);
    for age in 0..AGES {
        let color = Vec3::splat(color::modulation(sprite_state(age).0)).extend(1.0);
        let first = word(age << 8);
        let mut frame = FrameVertices {
            positions: Vec::with_capacity(64),
            colors: Vec::with_capacity(64),
            uvs: None,
        };
        for (angle, scale) in [
            (first, Vec2::new(512.0, 512.0)),
            (first / 12, Vec2::new(512.0, 384.0)),
        ] {
            // Native Z turns X toward Y; the scale applies along the local axes first.
            let rotation = Mat2::from_angle(Angle(angle).radians());
            for record in &HARI {
                push_record(
                    record,
                    |corner| rotation * (corner * scale / 4096.0) / 2.0,
                    color,
                    (age == 0).then_some(&mut quads),
                    &mut frame,
                );
            }
        }
        frames.push(frame);
    }
    Ok(FrameMesh { quads, frames })
}
