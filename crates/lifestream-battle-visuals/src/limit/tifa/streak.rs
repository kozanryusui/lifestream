//! Builds the additive triangle streaks of Somersault and Final Heaven.
//!
//! A streak is a Gouraud triangle with a bright corner at the center `C`, a
//! radial corner `A = C + R * d` and a tangent corner `B = A + L * t`. The
//! center is raw `(0x80, 0x80, 0xa0)`; `A` and `B` are raw `0x04` gray. After
//! each draw the tangent length `L` grows by its step through the first half of
//! the lifetime and then shrinks, `R` grows by its step and the tangent `t`
//! turns about `d` by `30..=89` native angle units. Streaks with tilt also turn
//! `d` toward the new tangent: `d = normalize_q12(R * d + k * t).0`. A streak draws
//! ages `0..=lifetime`, starting on its birth frame.
//!
//! Directions are Q12 integer vectors in native axes; the corners convert to
//! Bevy `(x, -y, -z)` at [`BATTLE_SCALE`].

use crate::native::{turn_axis_q12, world_float};
use lifestream_battle::authoring::color;
use lifestream_fixed::vector::normalize_exact;
use lifestream_fixed::{Q12Vec3, Q12};

use lifestream_battle::authoring::recipe::{
    EffectAnchor, EffectOperation, Polygon, PolygonRecipe, PolygonShape, PolygonSpace,
    PolygonVertex,
};

use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};
use std::sync::Arc;

/// Selects the per-streak values that differ between the Limits.
pub(super) struct StreakKind {
    /// Draw age after which the streak retires.
    pub lifetime: u16,
    /// Native radial distance at age 0.
    pub radius: Radius,
    /// Native range `start..end` of the tangent length step; the length starts at the step.
    pub length: (i32, i32),
    /// Divisor applied to the sampled length step.
    pub divisor: i32,
    /// Native range `start..end` of the tilt factor `k`.
    pub tilt: (i32, i32),
    /// Whether `d` turns toward the tangent after each draw.
    pub tilts: bool,
}

/// Selects the radial distance of a streak.
pub(super) enum Radius {
    /// Starts at a random step in native range `start..end` and grows by it after each draw.
    Growing(i32, i32),
    /// Holds a native distance.
    Fixed(i32),
}

/// Builds the corners of a streak for every drawn age.
fn streak(random: &mut SmallRng, kind: &StreakKind) -> Vec<PolygonShape> {
    let lane = |random: &mut SmallRng| random.random_range(0..0x1000i32) - 0x800;
    let source = IVec3::new(lane(random), lane(random), lane(random));
    let mut direction = normalize_exact(source).0;
    let tilt = random.random_range(kind.tilt.0..kind.tilt.1);
    let step = random.random_range(kind.length.0..kind.length.1) / kind.divisor;
    let (mut radius, radius_step) = match kind.radius {
        Radius::Growing(start, end) => {
            let step = random.random_range(start..end);
            (step, step)
        }
        Radius::Fixed(radius) => (radius, 0),
    };
    let d = direction;
    let mut tangent = turn_axis_q12(
        normalize_exact(IVec3::new(-d.z - d.y, d.x - d.z, d.x + d.y)).0,
        direction,
        random.random_range(0..0x1000),
    );
    let mut length = step;
    let center = color::flat_rgb(IVec3::new(0x80, 0x80, 0xa0));
    let edge = Vec3::splat(color::flat(4));
    let mut frames = Vec::new();
    for age in 0..=kind.lifetime {
        let radial: IVec3 = Q12Vec3(direction).scale(radius);
        let tip: IVec3 = radial + Q12Vec3(tangent).scale(length);
        let corner = |position: Vec3, color: &Vec3| PolygonVertex {
            position,
            offset: Vec2::ZERO,
            color: *color,
        };
        frames.push(PolygonShape::Triangle([
            corner(Vec3::ZERO, &center),
            corner(world_float(radial), &edge),
            corner(world_float(tip), &edge),
        ]));
        if age < kind.lifetime >> 1 {
            length += step;
        } else {
            length -= step;
        }
        radius += radius_step;
        tangent = turn_axis_q12(tangent, direction, random.random_range(30..90));
        if kind.tilts {
            let tilted: IVec3 = Q12(tilt).mul_ivec3(tangent);
            direction = normalize_exact(radial + tilted).0;
        }
    }
    frames
}

/// Builds the drawn ages of `count` streaks born on the same frame.
pub(super) fn streaks(
    random: &mut SmallRng,
    kind: &StreakKind,
    count: usize,
) -> Vec<Vec<PolygonShape>> {
    (0..count).map(|_| streak(random, kind)).collect()
}

/// Starts additive streak polygons around `anchor`; followed anchors move the center on each frame.
pub(super) fn pool(anchor: EffectAnchor, follow: bool, polygons: Vec<Polygon>) -> EffectOperation {
    EffectOperation::Polygons(PolygonRecipe {
        space: PolygonSpace::Anchor { anchor, follow },
        ..PolygonRecipe::new(EffectAnchor::INVOCATION, polygons.into())
    })
}

/// Returns a polygon that draws `frames` from `delay` frames after its pool's birth.
pub(super) fn polygon(delay: u16, frames: &[PolygonShape]) -> Polygon {
    Polygon {
        delay,
        frames: Arc::from(frames),
    }
}
