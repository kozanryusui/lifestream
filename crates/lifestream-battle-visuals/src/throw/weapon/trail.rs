//! Builds the two spiral trails that follow spear motion 2.
//!
//! [`spiral`] runs the original ring and spiral rules for every frame at age 0
//! and returns a [`SpiralTrail`] that replays the quads. The trails start with
//! the spear on frame 0. They draw untextured Gouraud quads with additive
//! blending.
//!
//! # Ring
//!
//! Each frame inserts four native points between the spear's position before
//! and after that frame's move: the quarter point, the midpoint, the
//! three-quarter point and the end. Each average is `(a + b) >> 1` per
//! component, so the quarter points round twice. A ring holds at most 24
//! points; when the write cursor reaches the oldest point it drops that point,
//! which keeps at most 23. After the draws of frames 13 and later the count
//! falls by two. The trail ends after a frame whose count falls below two, or
//! after frame 30.
//!
//! # Segments
//!
//! With `n = count - 1`, segment `k` in `1..=n` joins ring point `newest - k` to
//! the edge before it; segment 1 starts at the cap, the newest point plus
//! native `400` along the flight direction. Segment `k` uses
//!
//! - phase `p = phase0 - 300 * frame + 96 * k` (`0x1000` units per turn),
//! - native local point `(0, -32 * (k - 1), -400)` turned about Z by `p + 8k`
//!   for the first side and by `p - 8k` for the second side, then aligned so
//!   that native `(0, 0, -1)` follows the flight direction,
//! - raw color `round(4 * (1 - f) + 128 * f)` per channel with
//!   `f = trunc(0x1000 / n) * (n - k) / 0x1000` on its far edge; the near edge
//!   keeps the color of the segment before it, and the cap has raw `4`.
//!
//! The two trails differ only in `phase0`: `0` and `0x800`. Native `(x, y, z)`
//! converts to Bevy `(x, -y, -z) * 0.01`.
//!
//! The original also builds each side point with the X and Y Euler words of
//! a shared scratch record that this routine never writes. Lifestream uses zero
//! for both.

use super::path::{align, TrailPath};
use crate::native::{world, wrap};
use lifestream_fixed::{Angle, Q12Vec3};

use lifestream_battle::authoring::recipe::{
    mix_raw, ramp_step, EffectAnchor, EffectOperation, QuadTrailBuilder, QuadTrailFrame,
    QuadTrailRecipe, TrailQuad, TrailVertex,
};

use anyhow::Result;
use bevy::prelude::*;
use lifestream_battle::authoring::BATTLE_SCALE;
use std::sync::Arc;

/// Defines the ring capacity in points.
const RING: usize = 24;

/// Defines the raw RGB of the oldest segment edge and the cap.
const SEED: [u8; 3] = [4, 4, 4];

/// Defines the raw RGB of the trail tint that newer segments approach.
const TINT: [u8; 3] = [128, 128, 128];

/// Defines the last frame that a trail draws.
const LAST_FRAME: i32 = 30;

/// Stores a trail corner as a Bevy offset from the source anchor and a raw RGB triple.
type Corner = (Vec3, [u8; 3]);

/// Replays the precomputed quads of a spiral trail.
#[derive(Debug)]
pub(super) struct SpiralTrail {
    /// Quads of each drawn frame in frame order.
    frames: Vec<Vec<[Corner; 4]>>,
}

impl SpiralTrail {
    /// Builds the trail operation around the saved source anchor `anchor`.
    pub(super) fn start(self, anchor: EffectAnchor) -> EffectOperation {
        let frames = self.frames.len().clamp(1, 4096) as u16;
        EffectOperation::QuadTrail(QuadTrailRecipe::new(
            vec![anchor],
            1,
            frames,
            Arc::new(self),
        ))
    }
}

impl QuadTrailBuilder for SpiralTrail {
    fn build(&self, frame: &QuadTrailFrame, quads: &mut Vec<TrailQuad>) -> Result<bool> {
        let Some(origin) = frame.samples.first().and_then(|sample| sample.first()) else {
            return Ok(false);
        };
        let Some(corners) = self.frames.get(usize::from(frame.age)) else {
            return Ok(false);
        };
        for quad in corners {
            quads.push(TrailQuad((*quad).map(|(offset, rgb)| {
                TrailVertex::raw(origin.position + offset, rgb)
            })));
        }
        Ok(true)
    }
}

/// Stores the trail's ring of native points.
struct Ring {
    /// Slot that the next point writes.
    write: usize,
    /// Slot of the oldest point.
    oldest: usize,
    /// Number of points that the trail draws from.
    count: i32,
    /// Native points by slot.
    points: [IVec3; RING],
}

impl Ring {
    /// Writes a point and advances the cursors, dropping the oldest point on collision.
    fn insert(&mut self, point: IVec3) {
        if let Some(slot) = self.points.get_mut(self.write) {
            *slot = point;
        }
        self.write = (self.write + 1) % RING;
        self.count = (self.count + 1).min(RING as i32);
        if self.write == self.oldest {
            self.oldest = (self.oldest + 1) % RING;
            self.count = (self.count - 1).max(0);
        }
    }

    /// Returns the point `back` slots before the newest point.
    fn back(&self, back: usize) -> IVec3 {
        let slot = (self.write + 2 * RING - 1 - back % RING) % RING;
        self.points.get(slot).copied().unwrap_or(IVec3::ZERO)
    }
}

/// Returns the per-component average `(a + b) >> 1`, wrapped to 16-bit words.
fn average(a: IVec3, b: IVec3) -> IVec3 {
    let sum: IVec3 = a.wrapping_add(b) >> 1_i32;
    wrap(sum)
}

/// Runs a spiral trail's rules for every frame and returns its quads.
///
/// `source` is the native point of the anchor that the quads follow; `phase` is
/// the trail's starting phase in `0x1000` units per turn.
pub(super) fn spiral(path: &TrailPath, source: IVec3, phase: i32) -> SpiralTrail {
    let rotation = align(path.direction);
    // The cap sits native 400 ahead of the newest point: 400 * direction >> 12.
    let cap_offset = Q12Vec3(path.direction).scale(400);
    let mut ring = Ring {
        write: 0,
        oldest: 0,
        count: 0,
        points: [IVec3::ZERO; RING],
    };
    let mut frames = Vec::new();
    for age in 0..=LAST_FRAME {
        let (Some(previous), Some(current)) = (
            path.points.get(age as usize),
            path.points.get(age as usize + 1),
        ) else {
            break;
        };
        let middle = average(*current, *previous);
        ring.insert(average(middle, *previous));
        ring.insert(middle);
        ring.insert(average(middle, *current));
        ring.insert(*current);
        let segments = ring.count - 1;
        let cap = world(ring.back(0) + cap_offset - source);
        let mut edge = [(cap, SEED), (cap, SEED)];
        let mut quads = Vec::new();
        for k in 1..=segments.max(0) {
            let base = world(ring.back(k as usize) - source);
            let turn = phase - 300 * age + 96 * k;
            let radius = -32 * (k - 1);
            // Native Z rotation turns (0, r) to (-r sin a, r cos a); Bevy flips Y and Z.
            let side = |angle: i32| {
                let radians = Angle(angle).radians();
                let local = Vec3::new(
                    -radius as f32 * radians.sin(),
                    -(radius as f32 * radians.cos()),
                    400.0,
                ) * BATTLE_SCALE;
                base + rotation * local
            };
            let rgb = mix_raw(
                SEED,
                TINT,
                ramp_step((segments - k) as usize, segments as usize),
            );
            let far = [(side(turn + 8 * k), rgb), (side(turn - 8 * k), rgb)];
            let [near_first, near_second] = edge;
            let [far_first, far_second] = far;
            quads.push([far_first, far_second, near_first, near_second]);
            edge = far;
        }
        frames.push(quads);
        if age > 12 {
            ring.count -= 2;
        }
        if ring.count < 2 {
            break;
        }
    }
    SpiralTrail { frames }
}
