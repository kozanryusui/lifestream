//! Builds Typhon's wind tube: 16 rings that bend and turn around the targets.
//!
//! [`tube`] simulates every ring of the tube's 185 battle frames at birth and
//! returns two quad trails at frame 0, one for each of the tube's images. The
//! trail controller rebuilds the quads of each frame from the simulation.
//!
//! # Geometry
//!
//! | Ages | Height | Radius | Bend | Profile angle | Gray |
//! | --- | --- | --- | --- | --- | --- |
//! | 0..=49 | `1000 + p * 19000 >> 12` | `1000 + p * 3000 >> 12` | `100 + p * 900 >> 12` | `0x800 - ((0x1000 - sin(q / 4)) * 0x800 >> 12)` | `age * 128 / 10` through age 9, then 128 |
//! | 50..=169 | 20000 | 4000 | 1000 | 0 | 128 |
//! | 170..=184 | 20000 | 4000 | 1000 | 0 | `128 - ((age - 170) * 0x1000 / 15) * 128 >> 12` |
//!
//! `p = (age << 12) / 50` and `q = 0x1000 - p`. Before each frame's draw the
//! rings update from ring 15 down to ring 0. With `t = (c << 12) / 15`:
//!
//! - Ring `c > 0` takes ring `c - 1`'s angles of the previous frame plus
//!   `(random & 0x1f) - 0x10` each. Ring 0 takes the head angles; three walk
//!   speeds then change by `(random & 0xff) - 0x80` and the head angles add
//!   `sin(speed) * 512 >> 12`.
//! - The ring center is `R * (bend * ((t * 0xe00 >> 12) + 0x200) >> 12, 0, 0)`
//!   with `R` the native Euler rotation (`Ry * Rx * Rz`) of the angles
//!   `sin(angle) * 512 >> 12`. Y divides by 16 and rises by `height * t >> 12`;
//!   Z adds 7000.
//! - The radius is `radius * (0x1000 - (sin(sin((t << 11 >> 12) + profile) / 4) << 11 >> 12)) >> 12`.
//!
//! Vertex `j` of ring `c` sits at angle `j * 0x100 + age * 128 - 64 * c` around
//! the ring center, at native offset `(r * sin >> 12, 0, r * cos >> 12)`.
//!
//! # Quads
//!
//! Band `b` joins ring `b + 1` (corners 0 and 1) to ring `b` (corners 2 and 3).
//! Bands 0..=6 sample `TUPON2R` and bands 7..=14 sample `TUPON1R`. With
//! `l = b % 8`, the upper ring maps to image V `128 - 16 * (l + 1)` and the
//! lower ring to `127 - 16 * l`. Sector `s = j % 8` spans U `16 * s` to
//! `16 * s + 15` for `s < 4` and `16 * (8 - s) - 1` to `16 * (7 - s)` for the
//! other sectors, so the image mirrors every four sectors. The gray multiplies
//! the image; 128 draws it unchanged. The quads draw additively, and a quad
//! with a corner at or behind the camera plane does not draw.

use crate::native::world;
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::{
    asset::{EffectAsset, TextureSource},
    recipe::{
        EffectAnchor, QuadTrailBuilder, QuadTrailFrame, QuadTrailRecipe, TextureAssetId, TrailQuad,
        TrailVertex,
    },
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};
use std::{ops::Range, sync::Arc};

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F32Trunc;

/// Identifies the `TUPON1R` image of bands 7..=14.
const TUPON1R: TextureAssetId = TextureAssetId(0);
/// Identifies the `TUPON2R` image of bands 0..=6.
const TUPON2R: TextureAssetId = TextureAssetId(1);

/// Declares the `TUPON1R` image; it has a single palette.
pub(super) const TUPON1R_IMAGE: EffectAsset = EffectAsset::Texture(TextureSource {
    asset: TUPON1R,
    texture: "ff7/data/battle/tupon1r.tex",
    palette: 0,
});

/// Declares the `TUPON2R` image; it has a single palette.
pub(super) const TUPON2R_IMAGE: EffectAsset = EffectAsset::Texture(TextureSource {
    asset: TUPON2R,
    texture: "ff7/data/battle/tupon2r.tex",
    palette: 0,
});

/// Defines the tube's lifetime in battle frames; age 185 retires it.
const TICKS: u16 = 185;
/// Defines the ring count.
const RINGS: usize = 16;
/// Defines the vertex count of a ring.
const SECTORS: usize = 16;
/// Defines the first band that samples `TUPON1R`.
const SPLIT: usize = 7;

/// Supplies the native height, radius, bend and profile angle of a tube age.
struct Shape {
    /// Native height of ring 15 above ring 0.
    height: i32,
    /// Native radius scale.
    radius: i32,
    /// Native bend length scale.
    bend: i32,
    /// Q12 angle added to the radius profile.
    profile: i32,
}

impl Shape {
    /// Returns the shape of a tube age in `0..185`.
    fn at(age: i32) -> Self {
        if age >= 50 {
            return Self {
                height: 20000,
                radius: 4000,
                bend: 1000,
                profile: 0,
            };
        }
        let p = Q12::ratio(age, 50).0;
        // A single quarter-turn sine eases the remaining progress; the division truncates.
        let eased = TRIG.sin(Angle((0x1000 - p) / 4));
        Self {
            height: Q12(p).mul(19000) + 1000,
            radius: Q12(p).mul(3000) + 1000,
            bend: Q12(p).mul(900) + 100,
            profile: Q12(Q12(eased.complement().0).mul(0x1000)).mul(-0x800) + 0x800,
        }
    }
}

/// Returns the raw gray of a tube age; 128 draws the image unchanged.
fn gray(age: i32) -> i32 {
    match age {
        0..10 => (age << 7) / 10,
        10..170 => 0x80,
        _ => Q12::ratio(age - 170, 15).mul(-0x80) + 0x80,
    }
}

/// Holds the simulated ring vertices of every tube age in native frame-local axes.
#[derive(Debug)]
struct Rings {
    /// Age-major vertices: age `a`, ring `c` and vertex `j` sit at `(a * 16 + c) * 16 + j`.
    vertices: Vec<IVec3>,
}

impl Rings {
    /// Simulates the ring centers, radii and spin of the 185 tube ages.
    fn simulate(random: &mut SmallRng) -> Self {
        let mut head = [0_i16; 3];
        let mut speed = [0_i16; 3];
        let mut angles = [[0_i16; 3]; RINGS];
        let mut vertices = Vec::with_capacity(usize::from(TICKS) * RINGS * SECTORS);
        for age in 0..i32::from(TICKS) {
            let shape = Shape::at(age);
            let mut rings = [(IVec3::ZERO, 0_i32); RINGS];
            for ring in (0..RINGS).rev() {
                let t = Q12::ratio(ring as i32, 15).0;
                if ring == 0 {
                    angles[0] = head;
                    for value in &mut speed {
                        *value = value.wrapping_add(random.random_range(0..0x100_i16) - 0x80);
                    }
                    for (angle, value) in head.iter_mut().zip(speed) {
                        *angle = angle.wrapping_add(TRIG.sin(Angle::from(value)).mul(0x200) as i16);
                    }
                } else {
                    for axis in 0..3 {
                        angles[ring][axis] = angles[ring - 1][axis]
                            .wrapping_add(random.random_range(0..0x20_i16) - 0x10);
                    }
                }
                let tilt = angles[ring].map(|angle| TRIG.sin(Angle::from(angle)).mul(0x200));
                let length = Q12(shape.bend).mul(Q12(t).mul(0xe00) + 0x200);
                let (sx, cx) = (tilt[0] as f32 * Angle::RADIANS_PER_UNIT).sin_cos();
                let (sy, cy) = (tilt[1] as f32 * Angle::RADIANS_PER_UNIT).sin_cos();
                let (sz, cz) = (tilt[2] as f32 * Angle::RADIANS_PER_UNIT).sin_cos();
                // Ry * Rx * Rz applied to (length, 0, 0) in native axes.
                let offset = Vec3::new(cy * cz + sy * sx * sz, cx * sz, cy * sx * sz - sy * cz)
                    * length as f32;
                let center = IVec3::new(
                    offset.x as i32,
                    ((offset.y as i32) >> 4) - Q12(shape.height).mul(t),
                    offset.z as i32 + 7000,
                );
                let waist = TRIG.sin(Angle(
                    TRIG.sin(Angle(Q12(0x800).mul(t) + shape.profile)).0 / 4,
                ));
                let radius = Q12(shape.radius).mul(0x1000 - Q12(0x800).mul(waist.0));
                if let Some(slot) = rings.get_mut(ring) {
                    *slot = (center, radius);
                }
            }
            for (ring, (center, radius)) in rings.iter().enumerate() {
                let phase = age * 128 - 64 * ring as i32;
                for vertex in 0..SECTORS {
                    let angle = vertex as i32 * 0x100 + phase;
                    vertices.push(
                        *center
                            + IVec3::new(
                                TRIG.sin(Angle(angle)).mul(*radius),
                                0,
                                TRIG.cos(Angle(angle)).mul(*radius),
                            ),
                    );
                }
            }
        }
        Self { vertices }
    }
}

/// Draws the tube bands that sample one of the two images.
#[derive(Debug)]
struct Bands {
    /// Birth-simulated ring vertices shared by both images' trails.
    rings: Arc<Rings>,
    /// Zero-based bands drawn by this trail.
    bands: Range<usize>,
}

impl QuadTrailBuilder for Bands {
    /// Draws this trail's bands of tube age `frame.age` at frame 0.
    ///
    /// Native `(x, y, z)` converts to frame-local Bevy `(x, -y, -z) * 0.01`,
    /// which the frame's birth rotation turns into world axes.
    fn build(&self, frame: &QuadTrailFrame, quads: &mut Vec<TrailQuad>) -> Result<bool> {
        let age = usize::from(frame.age);
        if age >= usize::from(TICKS) {
            return Ok(false);
        }
        let Some(origin) = frame.samples.first().and_then(|sample| sample.first()) else {
            return Ok(true);
        };
        let shade = color::modulation(gray(age as i32));
        let color = Vec4::new(shade, shade, shade, 1.0);
        let first = age * RINGS * SECTORS;
        let point = |ring: usize, vertex: usize| -> Result<Vec3> {
            let native = self
                .rings
                .vertices
                .get(first + ring * SECTORS + vertex % SECTORS)
                .context("Typhon wind tube vertex is absent")?;
            Ok(origin.position + origin.rotation * (world(*native)))
        };
        // The packet backend rejects a quad with a corner at or behind the camera plane.
        let visible = |position: &Vec3| {
            frame.view.as_ref().is_none_or(|view| {
                (view.rotation.inverse() * (*position - view.translation)).z < 0.0
            })
        };
        for band in self.bands.clone() {
            let row = (band % 8) as f32;
            let upper = 128.0 - 16.0 * (row + 1.0);
            let lower = 127.0 - 16.0 * row;
            for sector in 0..SECTORS {
                let step = (sector % 8) as f32;
                let (left, right) = if sector % 8 < 4 {
                    (step * 16.0, step * 16.0 + 15.0)
                } else {
                    ((8.0 - step) * 16.0 - 1.0, (7.0 - step) * 16.0)
                };
                let corners = [
                    (band + 1, sector, left, upper),
                    (band + 1, sector + 1, right, upper),
                    (band, sector, left, lower),
                    (band, sector + 1, right, lower),
                ];
                let mut vertices = Vec::with_capacity(4);
                for (ring, vertex, u, v) in corners {
                    vertices.push(TrailVertex {
                        position: point(ring, vertex)?,
                        color,
                        texel: Vec2::new(u, v),
                    });
                }
                if !vertices.iter().all(|vertex| visible(&vertex.position)) {
                    continue;
                }
                if let Ok(vertices) = <[TrailVertex; 4]>::try_from(vertices) {
                    quads.push(TrailQuad(vertices));
                }
            }
        }
        Ok(true)
    }
}

/// Builds the tube's two quad trails at `anchor`, simulated from `random` at birth.
///
/// The trails sample the anchor once and draw additively for 185 battle frames.
pub(super) fn tube(anchor: &EffectAnchor, random: &mut SmallRng) -> [QuadTrailRecipe; 2] {
    let rings = Arc::new(Rings::simulate(random));
    [(TUPON2R, 0..SPLIT), (TUPON1R, SPLIT..RINGS - 1)].map(|(texture, bands)| QuadTrailRecipe {
        texture: Some(texture),
        ..QuadTrailRecipe::new(
            vec![anchor.clone()],
            1,
            TICKS,
            Arc::new(Bands {
                rings: rings.clone(),
                bands,
            }),
        )
    })
}
