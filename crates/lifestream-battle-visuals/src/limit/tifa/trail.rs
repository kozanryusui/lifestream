//! Builds the fist ribbons of Beat Rush and the paired trails of Somersault, Waterkick and Final Heaven.
//!
//! The strike behaviors start these builders as quad trails. Each builder
//! records its points once per battle frame and rebuilds its quads from the
//! whole history, so a frame's geometry depends only on the samples.
//!
//! # Fist ribbon
//!
//! A [`FistRibbon`] samples three points in the frame of model point `0x20`
//! for its first `C` frames: the center at native local `(-170, 0, -80)` and
//! the sides at `(-110, -120, -80)` and `(-110, 120, -80)`. Frame 0 draws
//! nothing. Frame `a` draws the newest `a + 1` sections while `a < C`, then the
//! newest `2C - a`. Section `i` of `n` (0 is the oldest) has
//! `f = trunc(0x1000 / (n - 1)) * i / 0x1000`; the sides mix raw RGB `(0, 0, 6)`
//! toward `(16, 16, 32)` and the center mixes `(2, 2, 40)` toward `(88, 88, 120)`.
//! Each segment draws a quad from a side to the center on both sides.
//!
//! # Paired trail
//!
//! A [`PairedTrail`] samples an outer and an inner track point and a center on
//! each sampled frame. Each track appends its previous point, then
//! intermediates on the arc around the center at multiples of the angle step,
//! then its new point. With an angle of `n` steps between the old and the new
//! direction, a track adds `n - 1` intermediates when `n` is 2 or 3 and `n - 2`
//! when `n` is at least 4; the radius changes linearly over them.
//!
//! A straight trail appends its sampled points without intermediates.
//!
//! Frame 0 draws nothing. From the drain age on, every frame removes the drain
//! rate of points from the tail after its draw. With `m` outer points and the drain
//! `d`, the quads join outer points `i, i + 1` and inner points `i, i + 1` for
//! `i` in `d..=m - 2`. The grey step is `s = trunc(256 / (m - d))`; quad `q`
//! has outer raw grey `q * s` and `(q + 1) * s` and inner raw blue of the same
//! values.
//!
//! | Trail | Center | Outer track | Inner track | Step | Samples | Drain from | Rate |
//! | --- | --- | --- | --- | --- | --- | --- | --- |
//! | Somersault | point 1 | 600 native units from point 1 toward point `0x17` | 300 units | `0xc0` | frames 0..=5 | 6 | 4 |
//! | Waterkick | point `0x10` at native Y 0 | point `0x17` moved 300 units outward | point `0x17` at native Y `-60` | `0x80` | every frame | 7 | 4 |
//! | Final Heaven | none | point `0x20` local `(-170, 0, -130)` | point `0x20` local `(-110, -120, -130)` | straight | frames 0..=9 | 10 | 1 |
//!
//! Waterkick also ends after its frame-12 draw. Native `(x, y, z)` converts to
//! Bevy `(x, -y, -z) * 0.01`, also in a model point's frame.

use lifestream_battle::authoring::recipe::{
    mix_raw, ramp_step, QuadTrailBuilder, QuadTrailFrame, TrailPoint, TrailQuad, TrailVertex,
};
use lifestream_fixed::Angle;

use anyhow::Result;
use bevy::prelude::*;

/// Lists the raw RGB ramps of the fist ribbon's side and center tracks, oldest color first.
const FIST_COLORS: [[[u8; 3]; 2]; 2] = [[[0, 0, 6], [16, 16, 32]], [[2, 2, 40], [88, 88, 120]]];

/// Draws a Beat Rush fist ribbon over three sampled tracks.
///
/// Anchors are the negative side, the center and the positive side, in that order.
#[derive(Debug)]
pub(super) struct FistRibbon {
    /// Number of sampled frames `C`.
    pub capture: u16,
}

impl QuadTrailBuilder for FistRibbon {
    fn build(&self, frame: &QuadTrailFrame, quads: &mut Vec<TrailQuad>) -> Result<bool> {
        let age = usize::from(frame.age);
        let capture = usize::from(self.capture);
        if age >= 2 * capture {
            return Ok(false);
        }
        if age == 0 {
            return Ok(true);
        }
        let count = if age < capture {
            age + 1
        } else {
            2 * capture - age
        };
        let first = frame.samples.len().saturating_sub(count);
        let Some(window) = frame.samples.get(first..) else {
            return Ok(false);
        };
        let segments = window.len().saturating_sub(1);
        let sections: Vec<Vec<TrailVertex>> = window
            .iter()
            .enumerate()
            .map(|(index, sample)| {
                let fraction = ramp_step(index, segments);
                let side = mix_raw(FIST_COLORS[0][0], FIST_COLORS[0][1], fraction);
                let center = mix_raw(FIST_COLORS[1][0], FIST_COLORS[1][1], fraction);
                sample
                    .iter()
                    .zip([side, center, side])
                    .map(|(point, rgb)| TrailVertex::raw(point.position, rgb))
                    .collect()
            })
            .collect();
        for pair in sections.windows(2) {
            let [older, newer] = pair else {
                continue;
            };
            TrailQuad::strip(older, newer, false, quads);
        }
        Ok(true)
    }
}

/// Selects the track rule of a paired leg trail.
#[derive(Debug)]
pub(super) enum PairedTracks {
    /// Somersault: anchors are model points 1 and `0x17`.
    Somersault,
    /// Waterkick: anchors are model points `0x10` and `0x17`.
    Waterkick,
    /// Final Heaven: anchors are the outer and inner track points, appended without arc intermediates.
    Straight,
}

/// Draws a Somersault or Waterkick leg trail from two angularly subdivided tracks, or Final Heaven's straight fist trail.
#[derive(Debug)]
pub(super) struct PairedTrail {
    /// Track rule that turns the two anchors into the center and both track points.
    pub tracks: PairedTracks,
}

/// Holds a track's previous point and its output points.
#[derive(Default)]
struct Track {
    /// Last sampled track point.
    last: Option<Vec3>,
    /// Output points in drawing order.
    points: Vec<Vec3>,
}

impl Track {
    /// Appends the previous point, the arc intermediates and the new point `point` around `center`.
    ///
    /// `step` is the angle step in native units of `0x1000` per turn.
    fn push(&mut self, point: Vec3, center: Vec3, step: i32) {
        let Some(last) = self.last.replace(point) else {
            return;
        };
        self.points.push(last);
        let from = last - center;
        let to = point - center;
        if let (Some(u), Some(v)) = (from.try_normalize(), to.try_normalize()) {
            let cross = u.cross(v);
            // The angle in native units of 0x1000 per turn truncates like the original.
            let angle = Angle::units_from_radians(cross.length().atan2(u.dot(v))) as i32;
            let mut count = angle / step;
            if count > 1 {
                if count > 3 {
                    count -= 1;
                }
                let radius = from.length();
                let delta = (to.length() - radius) / count as f32;
                if let Some(axis) = cross.try_normalize() {
                    for index in 1..count {
                        let turn = Quat::from_axis_angle(axis, Angle(index * step).radians());
                        let distance = radius + delta * index as f32;
                        self.points.push(center + turn * u * distance);
                    }
                }
            }
        }
        self.points.push(point);
    }
}

impl PairedTrail {
    /// Returns the angle step, the first drain age, the points drained per frame and the last drawing age.
    ///
    /// A zero angle step appends each point without arc intermediates.
    fn rules(&self) -> (i32, usize, usize, Option<usize>) {
        match self.tracks {
            PairedTracks::Somersault => (0xc0, 6, 4, None),
            PairedTracks::Waterkick => (0x80, 7, 4, Some(12)),
            PairedTracks::Straight => (0, 10, 1, None),
        }
    }

    /// Returns the center, outer and inner track points of a sample.
    fn points(&self, sample: &[TrailPoint]) -> Option<[Vec3; 3]> {
        let [first, foot, ..] = sample else {
            return None;
        };
        match self.tracks {
            PairedTracks::Somersault => {
                let center = first.position;
                let direction = (foot.position - center).normalize_or_zero();
                // Native 600 and 300 units convert to 6 and 3 world units.
                Some([center, center + direction * 6.0, center + direction * 3.0])
            }
            PairedTracks::Waterkick => {
                let center = first.position * Vec3::new(1.0, 0.0, 1.0);
                let foot = foot.position;
                let outward = ((foot - center) * Vec3::new(1.0, 0.0, 1.0)).normalize_or_zero();
                // Native 300 units outward convert to 3 world units; native Y -60 is 0.6 above the ground.
                Some([center, foot + outward * 3.0, Vec3::new(foot.x, 0.6, foot.z)])
            }
            // Straight tracks have no arc center.
            PairedTracks::Straight => Some([Vec3::ZERO, first.position, foot.position]),
        }
    }
}

impl QuadTrailBuilder for PairedTrail {
    fn build(&self, frame: &QuadTrailFrame, quads: &mut Vec<TrailQuad>) -> Result<bool> {
        let age = usize::from(frame.age);
        let (step, drain_age, rate, last_age) = self.rules();
        if last_age.is_some_and(|last| age > last) {
            return Ok(false);
        }
        let mut outer = Track::default();
        let mut inner = Track::default();
        // Outer point count after each sample, for the retirement test of the previous frame.
        let mut counts = Vec::with_capacity(frame.samples.len());
        for sample in frame.samples {
            let Some([center, out, inside]) = self.points(sample) else {
                return Ok(false);
            };
            if step == 0 {
                outer.points.push(out);
                inner.points.push(inside);
            } else {
                outer.push(out, center, step);
                inner.push(inside, center, step);
            }
            counts.push(outer.points.len());
        }
        // The previous frame retires the trail when its drain reached its point count minus one.
        if age > drain_age {
            let drained = rate * (age - drain_age);
            let previous = counts
                .get(age.saturating_sub(1))
                .or(counts.last())
                .cloned()
                .unwrap_or(0);
            if drained + 1 >= previous {
                return Ok(false);
            }
        }
        if age == 0 {
            return Ok(true);
        }
        let drain = rate * age.saturating_sub(drain_age);
        let count = outer.points.len();
        if count < drain + 2 {
            return Ok(true);
        }
        let grey = 256 / (count - drain);
        // The original reads inner points by the outer count; missing inner points repeat the last one.
        let inside = |index: usize| inner.points.get(index).or(inner.points.last()).cloned();
        for (quad, index) in (drain..count - 1).enumerate() {
            let (Some(from), Some(to), Some(low), Some(high)) = (
                outer.points.get(index),
                outer.points.get(index + 1),
                inside(index),
                inside(index + 1),
            ) else {
                continue;
            };
            let near = (quad * grey).min(255) as u8;
            let far = ((quad + 1) * grey).min(255) as u8;
            quads.push(TrailQuad([
                TrailVertex::raw(*from, [near; 3]),
                TrailVertex::raw(*to, [far; 3]),
                TrailVertex::raw(low, [0, 0, near]),
                TrailVertex::raw(high, [0, 0, far]),
            ]));
        }
        Ok(true)
    }
}
