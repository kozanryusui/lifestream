//! Builds screen-aligned light spikes for Bahamut ZERO, Neo Bahamut and Phoenix.
//!
//! A spike is an additive Gouraud triangle whose apex sits on a projected
//! anchor. Its base lies `length` logical viewport pixels from the apex along
//! screen Y (down) and is `2 * half_width` pixels wide, turned by a native roll
//! with `0x1000` units per turn: `x' = x cos r - y sin r`, `y' = x sin r + y cos r`
//! in screen axes, so a positive roll turns screen X toward screen Y. The
//! original draws every corner at a fixed view depth; [`pool`] passes that
//! depth as the polygon distance, so the spike keeps its pixel size at any
//! anchor distance.

use lifestream_battle::authoring::color;
use lifestream_battle::authoring::recipe::{
    EffectAnchor, EffectOperation, Polygon, PolygonRecipe, PolygonShape, PolygonSpace,
    PolygonVertex,
};
use lifestream_fixed::Angle;

use bevy::prelude::*;
use std::sync::Arc;

/// Supplies a spike's shape for a battle frame.
pub(super) struct SpikeFrame {
    /// Native roll in `0x1000` units per turn.
    pub roll: i32,
    /// Base half width in logical viewport pixels before the roll.
    pub half_width: f32,
    /// Signed apex-to-base distance in logical viewport pixels along screen Y (down) before the roll.
    pub length: f32,
}

/// Returns a spike's triangles for each drawn frame with raw apex and base colors.
///
/// Corner 0 is the apex; corners 1 and 2 are the base ends at `-half_width` and `+half_width`.
pub(super) fn spike(frames: &[SpikeFrame], apex: [u8; 3], base: [u8; 3]) -> Polygon {
    let color = |raw: [u8; 3]| color::flat_rgb(IVec3::from_array(raw.map(i32::from)));
    let (apex, base) = (color(apex), color(base));
    let shapes: Arc<[PolygonShape]> = frames
        .iter()
        .map(|frame| {
            let (sin, cos) = Angle(frame.roll).radians().sin_cos();
            let corner = |x: f32, y: f32, color: &Vec3| PolygonVertex {
                position: Vec3::ZERO,
                offset: Vec2::new(x * cos - y * sin, x * sin + y * cos),
                color: *color,
            };
            PolygonShape::Triangle([
                corner(0.0, 0.0, &apex),
                corner(-frame.half_width, frame.length, &base),
                corner(frame.half_width, frame.length, &base),
            ])
        })
        .collect();
    Polygon {
        delay: 0,
        frames: shapes,
    }
}

/// Starts additive spikes on `anchor` at view `distance` in Bevy world units.
///
/// Followed anchors move the apex on every battle frame.
pub(super) fn pool(
    anchor: EffectAnchor,
    follow: bool,
    distance: f32,
    polygons: Vec<Polygon>,
) -> EffectOperation {
    EffectOperation::Polygons(PolygonRecipe {
        space: PolygonSpace::Facing { anchor, follow },
        distance: Some(distance),
        ..PolygonRecipe::new(EffectAnchor::INVOCATION, polygons.into())
    })
}
