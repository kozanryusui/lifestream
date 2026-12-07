//! Builds Alexander's energy paths, ground strips and black ground triangles.
//!
//! Age 215 starts two path emitters that run for 15 battle frames. On each
//! frame an emitter advances its path by two segments. Every segment births a
//! semitransparent triangle from a point at Alexander's chest to the segment
//! and a ground strip along the segment. Age 250 lays 100 opaque black
//! triangles around the target side for 41 battle frames.
//!
//! # Coordinate space
//!
//! Corners use native effect-local XYZ and convert to frame-local Bevy
//! `(x, -y, -z) * 0.01`. The target side sits at native Z 5000.

use super::FRAME;

use crate::random::{rand15, rand_mod};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    recipe::{EffectOperation, Polygon, PolygonBlend, PolygonRecipe, PolygonShape, PolygonVertex},
    BATTLE_SCALE,
};

use bevy::prelude::*;
use rand::rngs::SmallRng;
use std::sync::Arc;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F32Trunc;

/// Defines the battle frames that each path emitter runs.
const PATH_FRAMES: u16 = 15;

/// Holds the state of a path emitter in native units and Q12 angles.
struct PathEmitter {
    /// Frame-local Bevy chest point that the emitter's triangles start from.
    chest: Vec3,
    /// Native ellipse angle; `0x1000` is a turn.
    angle: i32,
    /// Native wave angle; `0x1000` is a turn.
    wave: i32,
    /// Native wave angle step per path point.
    wave_step: i32,
    /// Native yaw of the path ellipse; `0x1000` is a turn.
    yaw: i32,
    /// Native Z amplitude of the wave.
    amplitude: i32,
}

/// Defines the native ellipse angle step per path point.
const ANGLE_STEP: i32 = 0x77;

impl PathEmitter {
    /// Returns the frame-local Bevy position of the current path point.
    ///
    /// The native point is `(cos * 3000, 0, sin * 1000 + amplitude * sin(wave))`,
    /// turned by the native yaw and moved to native Z 5000.
    fn point(&self) -> Vec3 {
        let x = TRIG.cos(Angle(self.angle)).mul(3000);
        let z =
            TRIG.sin(Angle(self.angle)).mul(1000) + TRIG.sin(Angle(self.wave)).mul(self.amplitude);
        let turned = euler_yxz(IVec3::new(0, self.yaw, 0))
            * Vec3::new(x as f32, 0.0, -(z as f32))
            * BATTLE_SCALE;
        Vec3::new(turned.x, 0.0, turned.z - 5000.0 * BATTLE_SCALE)
    }
}

/// Returns the energy color of a Q12 progress as normalized RGB.
///
/// The color falls from gray through blue and dark red to black over three
/// equal intervals; progress `0xfff` and above is black. Byte arithmetic wraps.
fn ramp(progress: i32) -> Vec3 {
    let byte = |value: i32| f32::from(value as u8) / 255.0;
    if progress < 0x555 {
        return Vec3::new(
            byte(128 + Q12(progress).mul(-384)),
            byte(128 + Q12(progress).mul(-192)),
            byte(128),
        );
    }
    let middle = progress - 0x555;
    if middle < 0x555 {
        return Vec3::new(
            byte(Q12(middle).mul(96)),
            byte(64 + Q12(middle).mul(-192)),
            byte(128 + Q12(middle).mul(-192)),
        );
    }
    let last = progress - 0xaaa;
    if last > 0x554 {
        return Vec3::ZERO;
    }
    Vec3::new(
        byte(32 + Q12(last).mul(-96)),
        0.0,
        byte(64 + Q12(last).mul(-192)),
    )
}

/// Returns the strip half width in native units and the strip color at strip phase `phase`.
///
/// | Phase | Half width | Color bytes |
/// | --- | --- | --- |
/// | 0..=14 | 100 | `(128, 128, 128)` |
/// | 15..=29 | `100 + (t * 900 >> 12)` | `(128, 128 - (t * 128 >> 12), 128 - (t * 128 >> 12))` |
/// | 30.. | 1000 | `(128, 0, 0)` |
///
/// `t = (phase - 15) * 0x1000 / 15`.
fn strip(phase: i32) -> (i32, Vec3) {
    match phase {
        ..15 => (100, Vec3::splat(color::flat(128))),
        15..30 => {
            let t = Q12::ratio(phase - 15, 15).0;
            let fade = color::flat(Q12(t).mul(-128) + 128);
            (
                Q12(t).mul(900) + 100,
                Vec3::new(color::flat(128), fade, fade),
            )
        }
        _ => (1000, Vec3::new(color::flat(128), 0.0, 0.0)),
    }
}

/// Builds a polygon corner at a frame-local point.
fn corner(position: Vec3, color: Vec3) -> PolygonVertex {
    PolygonVertex {
        position,
        offset: Vec2::ZERO,
        color,
    }
}

/// Builds the energy triangle and ground strip pools of both path emitters.
///
/// Every child draws first in the battle frame of its birth, so a segment
/// born on emitter frame `k` uses delay `k`.
///
/// - A triangle joins the chest point, the segment's later point and its
///   earlier point. It draws three battle frames with local ages starting at
///   1 and 0 for the two segments of a frame and rising by 2. The chest and
///   later corners use [`ramp`] of `f1 + (0x1000 - f1) * (age * 0x1000 / 6)`,
///   the earlier corner `f0 + (0x1000 - f0) * ((age + 1) * 0x1000 / 6)`.
///   From emitter frame 10 on, segment `n = 2 * frame + i - 20` uses
///   `f0 = n * 0x1000 / 10` and `f1 = (n + 1) * 0x1000 / 10`; earlier
///   segments use zero.
/// - A strip draws two quads at native Y 0 from the segment to native Z
///   `-w` and `+w`, bright on the segment and black at the outer edge. Its
///   phase starts at the emitter frame and rises by one per battle frame; it
///   draws through phase 34. [`strip`] gives `w` and the color.
pub(super) fn paths(random: &mut SmallRng) -> [EffectOperation; 2] {
    let mut draw = || rand15(random);
    let first_angle = draw() & 0xfff;
    let mut emitters = [
        PathEmitter {
            // Native (-200, -4200, 2500) converts to Bevy (x, -y, -z) * 0.01.
            chest: Vec3::new(-2.0, 42.0, -25.0),
            angle: first_angle,
            wave: (draw() & 0x7ff) - 0x400,
            wave_step: -((draw() & 0x1fff) + 0x1000) / 30,
            yaw: (draw() & 0xff) + 0x180,
            amplitude: draw() % 1000 + 1000,
        },
        PathEmitter {
            // Native (200, -4200, 2500) converts to Bevy (x, -y, -z) * 0.01.
            chest: Vec3::new(2.0, 42.0, -25.0),
            angle: first_angle + 0x400 + (draw() & 0x7ff),
            wave: (draw() & 0x7ff) - 0x400,
            wave_step: ((draw() & 0x1fff) + 0x1000) / 30,
            yaw: -((draw() & 0xff) + 0x180),
            amplitude: draw() % 1000 + 1000,
        },
    ];
    let mut triangles = Vec::new();
    let mut strips = Vec::new();
    for frame in 0..PATH_FRAMES {
        for emitter in &mut emitters {
            for segment in 0..2 {
                let earlier = emitter.point();
                emitter.angle += ANGLE_STEP;
                emitter.wave += emitter.wave_step;
                let later = emitter.point();
                let (early_fade, late_fade) = if frame < 10 {
                    (0, 0)
                } else {
                    let index = segment + 2 * i32::from(frame) - 20;
                    (Q12::ratio(index, 10).0, Q12::ratio(index + 1, 10).0)
                };
                let start = 1 - segment;
                let frames: Vec<PolygonShape> = (0..3)
                    .map(|step| {
                        let age = start + 2 * step;
                        let late = ramp(late_fade + Q12::ratio(age, 6).mul(0x1000 - late_fade));
                        let early =
                            ramp(early_fade + Q12::ratio(age + 1, 6).mul(0x1000 - early_fade));
                        PolygonShape::Triangle([
                            corner(emitter.chest, late),
                            corner(later, late),
                            corner(earlier, early),
                        ])
                    })
                    .collect();
                triangles.push(Polygon {
                    delay: frame,
                    frames: frames.into(),
                });
                // Native strip offsets run along native Z, which is Bevy -Z.
                let (inner, outer): (Vec<_>, Vec<_>) = (i32::from(frame)..35)
                    .map(|phase| {
                        let (width, color) = strip(phase);
                        let shift = Vec3::new(0.0, 0.0, width as f32 * BATTLE_SCALE);
                        (
                            PolygonShape::Quad([
                                corner(later + shift, Vec3::ZERO),
                                corner(earlier + shift, Vec3::ZERO),
                                corner(later, color),
                                corner(earlier, color),
                            ]),
                            PolygonShape::Quad([
                                corner(later, color),
                                corner(earlier, color),
                                corner(later - shift, Vec3::ZERO),
                                corner(earlier - shift, Vec3::ZERO),
                            ]),
                        )
                    })
                    .unzip();
                strips.push(Polygon {
                    delay: frame,
                    frames: inner.into(),
                });
                strips.push(Polygon {
                    delay: frame,
                    frames: outer.into(),
                });
            }
        }
    }
    [
        EffectOperation::Polygons(PolygonRecipe::new(FRAME, triangles.into())),
        EffectOperation::Polygons(PolygonRecipe::new(FRAME, strips.into())),
    ]
}

/// Builds the 100 opaque black ground triangles around the target side.
///
/// Each triangle centers on a random native point at radius 500..=4999
/// around native `(0, 0, 5000)`. Its corners lie at radius 1000 around that
/// center, each turned by a further `0x200..=0x6ff` from the previous one.
/// The triangles hold their corners for 41 battle frames.
pub(super) fn ground(random: &mut SmallRng) -> EffectOperation {
    let polygons: Vec<Polygon> = (0..100)
        .map(|_| {
            let mut angle = rand15(random) & 0xfff;
            let radius = rand_mod(random, 4500) + 500;
            let x = TRIG.sin(Angle(angle)).mul(radius);
            let z = (TRIG.cos(Angle(angle)).mul(radius)) + 5000;
            let corners = [0; 3].map(|_| {
                angle += rand_mod(random, 0x500) + 0x200;
                let corner_x = x + TRIG.sin(Angle(angle)).mul(1000);
                let corner_z = z + TRIG.cos(Angle(angle)).mul(1000);
                corner(
                    Vec3::new(corner_x as f32, 0.0, -(corner_z as f32)) * BATTLE_SCALE,
                    Vec3::ZERO,
                )
            });
            Polygon {
                delay: 0,
                frames: Arc::from(vec![PolygonShape::Triangle(corners); 41]),
            }
        })
        .collect();
    EffectOperation::Polygons(PolygonRecipe {
        blend: PolygonBlend::Opaque,
        ..PolygonRecipe::new(FRAME, polygons.into())
    })
}
