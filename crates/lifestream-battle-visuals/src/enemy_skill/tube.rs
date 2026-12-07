//! Draws the history of a Laser or Matra projectile as a four-sided tube.
//!
//! The definitions compute every projectile point at age 0 and start a
//! [`TubeTrail`] at the projectile's birth. The trail draws the window of the
//! newest points on each battle frame; the window drains one point per frame
//! after the last point.
//!
//! # Window
//!
//! With `m` points and a window of `H` points, frame `a` draws points
//! `max(0, a - H + 1)..=a` while `a < m`. Afterwards frame `a = m - 1 + d`
//! draws points `max(0, m - H) + d..=m - 1`. A window needs two points.
//!
//! # Sections
//!
//! Section `k` of the `N + 1` window points is a square around point `P_k`.
//! The square's native local corners `(0, -r, 0)`, `(r, 0, 0)`, `(0, r, 0)` and
//! `(-r, 0, 0)` turn by the shortest arc from native `(0, 0, -1)` to the
//! section direction. Native `(x, y, z)` converts to Bevy `(x, -y, -z) * 0.01`,
//! so the arc starts at Bevy `+Z` and the corners are `(0, r, 0)`, `(r, 0, 0)`,
//! `(0, -r, 0)` and `(-r, 0, 0)`.
//!
//! | Section | Radius | Direction |
//! | --- | --- | --- |
//! | `k = 0` | `12` | native `(1, 1, 1)`, from a predecessor at `P_0 - (100, 100, 100)` |
//! | `k = 1..=N` | `48` | `P_k - P_{k - 1}` |
//! | Laser cap | `26` | the direction of section `N` |
//!
//! The Laser cap sits a quarter of the last segment's length beyond `P_N`.
//! Section `k` has raw RGB `round(seed * (1 - f) + tint * f)` with
//! `f = min(trunc(0x1000 / N) * k, 0x1000) / 0x1000`; section 0 has the seed.
//! The cap ring takes the color of section `N - 1` and section `N` keeps its
//! own. Side quads are untextured, Gouraud and additive.

use lifestream_battle::authoring::recipe::{
    mix_raw, ramp_step, EffectAnchor, EffectOperation, QuadTrailBuilder, QuadTrailFrame,
    QuadTrailRecipe, TrailQuad, TrailVertex,
};

use anyhow::Result;
use bevy::prelude::*;
use lifestream_battle::authoring::BATTLE_SCALE;
use std::sync::Arc;

/// Defines the oldest section's radius: native 12 converts to 0.12 world units.
const TAIL_RADIUS: f32 = 0.12;

/// Defines the section radius: native 48 converts to 0.48 world units.
const RADIUS: f32 = 0.48;

/// Defines the Laser cap radius: native 26 converts to 0.26 world units.
const CAP_RADIUS: f32 = 0.26;

/// Defines a projectile tube's points, window, colors and end.
#[derive(Debug)]
pub(super) struct TubeTrail {
    /// Birth-computed point offsets from the trail's anchor, one per frame, in Bevy world units.
    pub offsets: Arc<[Vec3]>,
    /// Window length in points: 23 for Laser and 5 for Matra.
    pub window: usize,
    /// Raw RGB of the oldest section.
    pub seed: [u8; 3],
    /// Raw RGB that the newest section reaches.
    pub tint: [u8; 3],
    /// Draws the Laser cap beyond the newest point.
    pub cap: bool,
    /// Last frame that draws, after which the trail ends; Matra ends after frame 55.
    pub last: Option<u16>,
}

impl TubeTrail {
    /// Builds the tube operation around the saved anchor `anchor`.
    pub(super) fn start(self, anchor: EffectAnchor) -> EffectOperation {
        // Drawing ends when the drained window holds a single point.
        let frames = (2 * self.offsets.len()).clamp(1, 4096) as u16;
        EffectOperation::QuadTrail(QuadTrailRecipe::new(
            vec![anchor],
            1,
            frames,
            Arc::new(self),
        ))
    }
}

/// Builds the four corners of a square section of `radius` around `center`.
pub(super) fn ring(center: Vec3, direction: Vec3, radius: f32, rgb: [u8; 3]) -> [TrailVertex; 4] {
    // A zero direction keeps the identity basis, as the original's zero axis does.
    let rotation = match direction.try_normalize() {
        Some(direction) => Quat::from_rotation_arc(Vec3::Z, direction),
        None => Quat::IDENTITY,
    };
    [
        Vec3::new(0.0, radius, 0.0),
        Vec3::new(radius, 0.0, 0.0),
        Vec3::new(0.0, -radius, 0.0),
        Vec3::new(-radius, 0.0, 0.0),
    ]
    .map(|corner| TrailVertex::raw(center + rotation * corner, rgb))
}

impl QuadTrailBuilder for TubeTrail {
    fn build(&self, frame: &QuadTrailFrame, quads: &mut Vec<TrailQuad>) -> Result<bool> {
        let age = usize::from(frame.age);
        if self.last.is_some_and(|last| frame.age > last) {
            return Ok(false);
        }
        let Some(origin) = frame.samples.first().and_then(|sample| sample.first()) else {
            return Ok(false);
        };
        let count = self.offsets.len();
        let (first, last) = if age < count {
            ((age + 1).saturating_sub(self.window), age)
        } else {
            (
                count.saturating_sub(self.window) + age + 1 - count,
                count.saturating_sub(1),
            )
        };
        if first >= last {
            // A single point draws nothing; a drained window ends the trail.
            return Ok(age < count);
        }
        let Some(points) = self.offsets.get(first..=last) else {
            return Ok(false);
        };
        let points: Vec<Vec3> = points
            .iter()
            .map(|offset| origin.position + *offset)
            .collect();
        let segments = points.len() - 1;
        let color = |section: usize| match section {
            0 => self.seed,
            _ => mix_raw(self.seed, self.tint, ramp_step(section, segments)),
        };
        let Some(tail) = points.first() else {
            return Ok(false);
        };
        // Native (1, 1, 1) converts to Bevy (1, -1, -1).
        let mut previous = ring(*tail, Vec3::new(1.0, -1.0, -1.0), TAIL_RADIUS, color(0));
        let mut head = (*tail, Vec3::ZERO);
        for (index, pair) in points.windows(2).enumerate() {
            let [older, newer] = pair else {
                continue;
            };
            let direction = *newer - *older;
            let current = ring(*newer, direction, RADIUS, color(index + 1));
            TrailQuad::strip(&previous, &current, true, quads);
            previous = current;
            head = (*newer, direction);
        }
        if self.cap {
            let (point, direction) = head;
            // The cap sits trunc(trunc(|d|) / 4) native units beyond the head along the last direction.
            let length = (direction.length() / BATTLE_SCALE).trunc();
            let reach = (length / 4.0).trunc() * BATTLE_SCALE;
            let center = point + direction.normalize_or_zero() * reach;
            let cap = ring(center, direction, CAP_RADIUS, color(segments - 1));
            TrailQuad::strip(&previous, &cap, true, quads);
        }
        Ok(true)
    }
}
