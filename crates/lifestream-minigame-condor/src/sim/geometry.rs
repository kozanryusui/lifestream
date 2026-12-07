//! Provides the step vectors, angles and the walkmesh tests of the battle.
//!
//! Units move by step vectors with 8-bit fractions: the major axis of a move
//! gets `0x100` per tick and the minor axis the matching share. Angles use
//! `0x1000` units per turn; the module converts step vectors and angles
//! through eight linear sectors instead of trigonometry.
//!
//! # Coordinate space
//!
//! Step vectors and angles use map pixel axes with Y pointing down; angle
//! `0` points along +Y. Walkmesh tests use walk coordinates: map pixels
//! minus `(0x100, 0x200)`.

use lifestream_fixed::{Angle, Trig};
use lifestream_formats::minigame::condor::WalkTriangle;

/// Offset that the walkmesh bounds and the angle tests add to walk
/// coordinates.
pub(crate) const BOUNDS_OFFSET: i32 = 0x4000;
/// Unit step of the major axis: one pixel.
pub(crate) const STEP: i32 = 0x100;

/// Returns the step vector from `from` to `to`.
///
/// The major axis gets [`STEP`]; the minor axis gets `0x100 * minor /
/// major`, at least `1`. Both carry the signs of the move.
pub(crate) fn line_step(from: [i32; 2], to: [i32; 2]) -> [i32; 2] {
    let dx = to[0] - from[0];
    let dy = to[1] - from[1];
    let (ax, ay) = (dx.abs(), dy.abs());
    let (mut x, mut y) = if ax < ay {
        let minor = if ax << 8 == 0 { 1 } else { (ax << 8) / ay };
        (minor.max(1), STEP)
    } else {
        let minor = if ay << 8 == 0 { 1 } else { (ay << 8) / ax };
        (STEP, minor.max(1))
    };
    if dx < 0 {
        x = -x;
    }
    if dy < 0 {
        y = -y;
    }
    [x, y]
}

/// Returns the angle of a step vector in eight linear sectors.
pub(crate) fn step_to_angle(step: [i16; 2]) -> u16 {
    let mut x = i32::from(step[0]);
    let mut y = i32::from(step[1]);
    let mut sector = 0;
    if x < 0 {
        x = -x;
        sector |= 1;
    }
    if y < 0 {
        y = -y;
        sector |= 2;
    }
    let angle = match sector {
        0 if x == STEP => y * 2 + 0xc00,
        0 => 0x1000 - x * 2,
        1 if y == STEP => x * 2,
        1 => 0x400 - y * 2,
        2 if y == STEP => x * 2 + 0x800,
        2 => 0xc00 - y * 2,
        _ if x == STEP => y * 2 + 0x400,
        _ => 0x800 - x * 2,
    };
    angle as u16
}

/// Returns the step vector of an angle in eight linear sectors.
pub(crate) fn angle_to_step(angle: u16) -> [i32; 2] {
    let fraction = i32::from((angle & 0x1ff) as i16) >> 1;
    match angle & 0xe00 {
        0x000 => [-fraction, STEP],
        0x200 => [-STEP, 0xff - fraction],
        0x400 => [-STEP, -fraction],
        0x600 => [-(0xff - fraction), -STEP],
        0x800 => [fraction, -STEP],
        0xa00 => [STEP, -(0xff - fraction)],
        0xc00 => [STEP, fraction],
        _ => [0xff - fraction, STEP],
    }
}

/// Returns the vector of length `radius` at `angle` through the sine of the
/// angle within its quarter turn and a swap per quarter.
pub(crate) fn polar_step(angle: u16, radius: i32) -> [i32; 2] {
    let quarter = i32::from(angle & 0x3ff);
    let sin = Trig::F64Trunc.sin(Angle(quarter)).mul(radius);
    let cos = Trig::F64Trunc.cos(Angle(quarter)).mul(radius);
    match angle & 0xc00 {
        0x000 => [-sin, cos],
        0x400 => [-cos, -sin],
        0x800 => [sin, -cos],
        _ => [cos, sin],
    }
}

/// Returns the angle from `from` to `to`, both in walk coordinates.
fn angle_between(from: [i32; 2], to: [i32; 2]) -> u16 {
    let step = line_step(
        [from[0] + BOUNDS_OFFSET, from[1] + BOUNDS_OFFSET],
        [to[0] + BOUNDS_OFFSET, to[1] + BOUNDS_OFFSET],
    );
    step_to_angle([step[0] as i16, step[1] as i16])
}

/// Returns whether `angle` lies outside the arc between `first` and
/// `second`; arcs of half a turn or more take the other side.
fn angle_outside(angle: i16, first: i16, second: i16) -> bool {
    let (high, low) = if first < second {
        (second, first)
    } else {
        (first, second)
    };
    if i32::from(high) - i32::from(low) < 0x800 {
        high < angle || angle < low
    } else {
        angle < high && low < angle
    }
}

/// Returns whether `point` lies outside the triangle: the angle toward the
/// point leaves the corner arc of the first or the second corner.
fn point_outside(triangle: &WalkTriangle, point: [i32; 2]) -> bool {
    let corners = triangle.corners.map(|[x, y]| [i32::from(x), i32::from(y)]);
    let test = |corner: usize, next: usize, other: usize, bias: i16| {
        let toward = angle_between(corners[corner], point) as i16;
        let first = angle_between(corners[corner], corners[next]) as i16;
        let second = (angle_between(corners[corner], corners[other]) as i16).wrapping_add(bias);
        angle_outside(toward, first, second)
    };
    // The first corner widens its far edge angle by 8 units.
    test(0, 1, 2, 8) || test(1, 2, 0, 0)
}

/// Returns whether `point` lies in the bounds and inside the triangle.
pub(crate) fn inside(triangle: &WalkTriangle, point: [i32; 2]) -> bool {
    let [x, y] = [point[0] + BOUNDS_OFFSET, point[1] + BOUNDS_OFFSET];
    let [min_x, max_x, min_y, max_y] = triangle.bounds.map(i32::from);
    // Bounds compare as 16-bit values like the walk position words.
    let x = i32::from(x as i16);
    let y = i32::from(y as i16);
    (min_x..=max_x).contains(&x) && (min_y..=max_y).contains(&y) && !point_outside(triangle, point)
}

/// Returns the first triangle that holds `point`.
pub(crate) fn find_triangle(triangles: &[WalkTriangle], point: [i32; 2]) -> Option<usize> {
    triangles
        .iter()
        .position(|triangle| inside(triangle, point))
}

/// Returns the triangle that holds `point`: a neighbor of `current` in edge
/// order, then a search of all triangles.
pub(crate) fn find_near_triangle(
    triangles: &[WalkTriangle],
    current: usize,
    point: [i32; 2],
) -> Option<usize> {
    let triangle = triangles.get(current)?;
    for neighbor in triangle.neighbors {
        let Ok(neighbor) = usize::try_from(neighbor) else {
            continue;
        };
        if triangles
            .get(neighbor)
            .is_some_and(|triangle| inside(triangle, point))
        {
            return Some(neighbor);
        }
    }
    find_triangle(triangles, point)
}

/// Returns the angle of the border edge of a triangle: the first edge
/// without a neighbor, from its first to its second corner.
pub(crate) fn border_angle(triangle: &WalkTriangle) -> Option<u16> {
    let corners = triangle.corners.map(|[x, y]| [i32::from(x), i32::from(y)]);
    let edge = triangle
        .neighbors
        .iter()
        .position(|neighbor| *neighbor == -1)?;
    let (from, to) = match edge {
        0 => (corners[0], corners[1]),
        1 => (corners[1], corners[2]),
        _ => (corners[2], corners[0]),
    };
    Some(angle_between(from, to))
}
