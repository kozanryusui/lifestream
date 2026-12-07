//! Computes the WEAPON2 radial grid: its amplitude, ring heights, ring grays, receiver frames and height samples.
//!
//! The grid has 17 rings of 16 vertices around the grid center at native
//! `(0, 0, -2000)`. Ring `v < 16` has native radius `v << 8`, ring 16 radius
//! `0xfc0`; segment `s` lies at angle `256 * s` with X `r * sin >> 12` and Z
//! `-r * cos >> 12` in grid-local native axes. Every age `k` of the grid
//! initializer sets the Q12 amplitude `A` and rewrites the heights and grays of
//! rings `0..=15`; ring 16 keeps height zero and gray `0x80`.
//!
//! | Age `k` | `A` | Ring update with `i` |
//! | --- | --- | --- |
//! | 0 | 0 | Heights 0, grays `0x80` |
//! | 1..=29 | `k * 0x1000 / 30` | `i = ease(A, 0x3ff)` |
//! | 30..=89 | `0x1000` | Keeps the age-29 rings |
//! | 90..=119 | `(120 - k) * 0x1000 / 30` | `i = A` |
//!
//! The update uses `h = i * 1000 >> 12`, the ring weight
//! `e = ease(r * 0x1000 / 15, -0x3ff)`, height `h * (0x1000 - e) >> 12` (native
//! Y down, so the center sinks) and gray
//! `p + ((0x80 - p) * (((h << 12) / 1000) * e >> 12) >> 12)` with
//! `p = (i * -0x50 >> 12) + 0x80`.
//!
//! Draws scale the whole grid, heights included, by `A`. The height sample
//! that actors and particles read uses the unscaled ring heights.
//!
//! # Coordinate space
//!
//! Frame positions are grid-local native points converted to Bevy as
//! `(x, -y, -z) * 0.01`. Vertex grays `g` convert to `2g / 255`, full at
//! `0x80`, as textured packet colors do.

use crate::native::word;
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::{
    asset::{FrameMesh, FrameQuad, FrameVertices},
    BATTLE_SCALE,
};

use anyhow::Result;
use bevy::prelude::*;
use std::iter;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F64RoundMasked;

/// Defines the number of vertex rings; ring 16 is the fixed rim.
const RINGS: usize = 17;
/// Defines the number of vertices on a ring.
const SEGMENTS: usize = 16;
/// Defines the number of grid ages with frames: initializer ages `0..=119`.
pub(super) const AGES: u16 = 120;
/// Defines the grid center's native Z; the height sample measures Z from it.
pub(super) const CENTER_Z: i32 = -2000;

/// Holds the grid amplitude, ring heights and ring grays of an initializer age.
pub(super) struct GridState {
    /// Q12 scale of every draw.
    pub amplitude: i32,
    /// Native heights of rings `0..=16`, positive downward, before the amplitude scale.
    pub heights: [i32; RINGS],
    /// Vertex gray bytes of rings `0..=16`.
    pub grays: [i32; RINGS],
}

/// Applies the original's easing: repeated quarter-angle sines toward one end.
///
/// A positive `shape` repeats `x = sin(x / 4)` `shape >> 8` times; a
/// negative shape does the same on `0x1000 - x` and mirrors the result. The low
/// byte `b` then mixes the result with the input by `(b + 1) / 256`.
pub(super) fn ease(value: i32, shape: i32) -> i32 {
    let mirrored = shape < 0;
    let magnitude = shape.abs();
    let mut eased = if mirrored { 0x1000 - value } else { value };
    for _ in 0..magnitude >> 8 {
        // The division truncates toward zero, as the original's signed shift with bias does.
        eased = TRIG.sin(Angle(eased / 4)).0;
    }
    if mirrored {
        eased = 0x1000 - eased;
    }
    let weight = (magnitude & 0xff) + 1;
    (eased * weight + value * (0x100 - weight)) >> 8
}

/// Returns the Q12 grid amplitude of an initializer age; ages past 119 keep the age-119 value.
pub(super) fn amplitude(age: u16) -> i32 {
    let age = i32::from(age.min(AGES - 1));
    match age {
        0 => 0,
        1..=29 => Q12::ratio(age, 30).0,
        30..=89 => 0x1000,
        _ => Q12::ratio(120 - age, 30).0,
    }
}

/// Returns the amplitude, ring heights and ring grays of an initializer age.
pub(super) fn state(age: u16) -> GridState {
    let mut state = GridState {
        amplitude: amplitude(age),
        heights: [0; RINGS],
        grays: [0x80; RINGS],
    };
    // Ages 30..=89 keep the rings that age 29 wrote; later ages keep age 119.
    let update = match age.min(AGES - 1) {
        0 => return state,
        30..=89 => ease(amplitude(29), 0x3ff),
        age @ 1..=29 => ease(amplitude(age), 0x3ff),
        age => amplitude(age),
    };
    let height = Q12(update).mul(1000);
    let low = Q12(-0x50).mul(update) + 0x80;
    for ring in 0..RINGS - 1 {
        let weight = ease(Q12::ratio(ring as i32, 15).0, -0x3ff);
        if let (Some(target), Some(gray)) = (state.heights.get_mut(ring), state.grays.get_mut(ring))
        {
            // Ring heights narrow to the grid's signed 16-bit vertex words.
            *target = word(Q12(height).mul(0x1000 - weight));
            *gray = low + Q12(0x80 - low).mul(Q12::ratio(height, 1000).mul(weight));
        }
    }
    state
}

/// Returns the native grid-local X/Z of a ring vertex.
fn vertex(ring: usize, segment: usize) -> IVec2 {
    let radius = if ring < RINGS - 1 {
        (ring as i32) << 8
    } else {
        0xfc0
    };
    let angle = segment as i32 * 256;
    IVec2::new(
        word(TRIG.sin(Angle(angle)).mul(radius)),
        word(TRIG.cos(Angle(angle)).mul(-radius)),
    )
}

/// Returns the image radius of a ring in texels: `4v`, at most 63.
fn image_radius(ring: usize) -> i32 {
    (4 * ring as i32).min(63)
}

/// Returns the receiver height under a native point at an initializer age.
///
/// The sample measures the distance `d` from native `(0, CENTER_Z)` with an
/// integer square root and reads `q = ((d / 64) << 12) / A`: ring `q / 4`
/// blended toward the next ring by `(q % 4) / 4`. Rings at 16 and beyond and
/// a zero amplitude return zero.
pub(super) fn height(state: &GridState, x: i32, z: i32) -> i32 {
    let dz = z - CENTER_Z;
    let distance = ((f64::from(x) * f64::from(x) + f64::from(dz) * f64::from(dz)).sqrt()) as i32;
    distance_height(state, distance)
}

/// Returns the receiver height at a native horizontal distance from the grid center.
pub(super) fn distance_height(state: &GridState, distance: i32) -> i32 {
    if state.amplitude == 0 || distance < 0 {
        return 0;
    }
    let position = Q12::ratio(distance >> 6, state.amplitude).0;
    let ring = (position >> 2) as usize;
    match (state.heights.get(ring), state.heights.get(ring + 1)) {
        (Some(inner), Some(outer)) if ring < RINGS - 1 => {
            inner + Q12(outer - inner).mul((position & 3) << 10)
        }
        _ => 0,
    }
}

/// Builds the quads over the grid vertices with the given corner coordinates.
fn quads(uv: impl Fn(usize, usize) -> Vec2) -> Vec<FrameQuad> {
    let index = |ring: usize, segment: usize| ring * SEGMENTS + segment % SEGMENTS;
    let mut quads = Vec::with_capacity((RINGS - 1) * SEGMENTS);
    for ring in 0..RINGS - 1 {
        for segment in 0..SEGMENTS {
            let corners = [
                (ring, segment),
                (ring, segment + 1),
                (ring + 1, segment),
                (ring + 1, segment + 1),
            ];
            quads.push(FrameQuad {
                vertices: corners.map(|(ring, segment)| index(ring, segment)),
                uvs: corners.map(|(ring, segment)| uv(ring, segment % SEGMENTS)),
            });
        }
    }
    quads
}

/// Returns the grid positions of a state, scaled by its amplitude, in Bevy mesh-local units.
fn positions(state: &GridState) -> Vec<Vec3> {
    let scale = Q12(state.amplitude).to_f32() * BATTLE_SCALE;
    let mut positions = Vec::with_capacity(RINGS * SEGMENTS);
    for ring in 0..RINGS {
        let height = state.heights.get(ring).cloned().unwrap_or(0);
        for segment in 0..SEGMENTS {
            let point = vertex(ring, segment);
            // Native (x, y, z) converts to Bevy (x, -y, -z).
            positions.push(Vec3::new(point.x as f32, -height as f32, -point.y as f32) * scale);
        }
    }
    positions
}

/// Returns the vertex colors of ring grays mixed toward black by a Q12 weight.
fn colors(state: &GridState, black: i32) -> Vec<Vec4> {
    // The mix weight clamps to one; the original rounds the mixed byte.
    let keep = 1.0 - Q12(black.clamp(0, 0x1000)).to_f32();
    let mut colors = Vec::with_capacity(RINGS * SEGMENTS);
    for ring in 0..RINGS {
        let gray = state.grays.get(ring).cloned().unwrap_or(0x80);
        let mixed = (gray as f32 * keep).round() as i32;
        let factor = color::modulation(mixed & 0xff);
        colors.extend(iter::repeat_n(
            Vec4::new(factor, factor, factor, 1.0),
            SEGMENTS,
        ));
    }
    colors
}

/// Builds the captured-arena receiver: a frame per initializer age.
///
/// The image coordinates scale with the amplitude around texel `(64, 128)` of
/// the 128 by 256 capture: ring `v` with image radius `R = min(4v, 63)` reads
/// U `64 + ((R * sin >> 12) * A >> 12)` and V `128 + ((R * cos >> 11) * A >> 12)`.
pub(super) fn receiver() -> Result<FrameMesh> {
    let mut frames = Vec::with_capacity(usize::from(AGES));
    for age in 0..AGES {
        let state = state(age);
        let mut uvs = Vec::with_capacity(RINGS * SEGMENTS);
        for ring in 0..RINGS {
            let radius = image_radius(ring);
            for segment in 0..SEGMENTS {
                let angle = segment as i32 * 256;
                let u = 0x40 + Q12(TRIG.sin(Angle(angle)).mul(radius)).mul(state.amplitude);
                let v = 0x80 + Q12((radius * TRIG.cos(Angle(angle)).0) >> 11).mul(state.amplitude);
                // The bytes stay in 0..=255: |u - 64| <= 63 and |v - 128| <= 126.
                uvs.push(Vec2::new(u as f32 / 128.0, v as f32 / 256.0));
            }
        }
        frames.push(FrameVertices {
            positions: positions(&state),
            colors: colors(&state, 0),
            uvs: Some(uvs),
        });
    }
    Ok(FrameMesh {
        // The frames' per-vertex coordinates replace these corner coordinates.
        quads: quads(|_, _| Vec2::ZERO),
        frames,
    })
}

/// Returns the black mix weight of the textured copies at an initializer age.
///
/// The control `t` falls from `0x1000` over ages `0..=29`, holds zero and
/// rises over ages `90..=119`; the weight is `((t - 0x1000) * 0x800 >> 12) + 0x1000`.
fn copy_black(age: u16) -> i32 {
    let age = i32::from(age);
    let control = match age {
        0..=29 => 0x1000 - Q12::ratio(age, 30).0,
        30..=89 => 0,
        _ => Q12::ratio(age - 90, 30).0,
    };
    Q12(control - 0x1000).mul(0x800) + 0x1000
}

/// Builds the textured copy of the grid: a frame per initializer age.
///
/// The copy maps `ANT1` texels `128 + (R * sin >> 11)` and
/// `128 + (R * cos >> 11)` with `R = min(4v, 63)` and mixes the ring grays
/// toward black by [`copy_black`].
pub(super) fn copy() -> Result<FrameMesh> {
    let mut frames = Vec::with_capacity(usize::from(AGES));
    for age in 0..AGES {
        let state = state(age);
        frames.push(FrameVertices {
            positions: positions(&state),
            colors: colors(&state, copy_black(age)),
            uvs: None,
        });
    }
    Ok(FrameMesh {
        quads: quads(|ring, segment| {
            let radius = image_radius(ring);
            let angle = segment as i32 * 256;
            Vec2::new(
                (0x80 + ((radius * TRIG.sin(Angle(angle)).0) >> 11)) as f32,
                (0x80 + ((radius * TRIG.cos(Angle(angle)).0) >> 11)) as f32,
            ) / 256.0
        }),
        frames,
    })
}
