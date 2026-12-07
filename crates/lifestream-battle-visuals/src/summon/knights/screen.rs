//! Builds Knights of the Round's screen environment behind the stage and every model.
//!
//! Every element is camera-local geometry or a screen layer drawn in the
//! battle background pass at a raw screen depth, so the knights, the
//! recipients and their effects draw over it.
//!
//! | Main ages | Element | Raw depth |
//! | --- | --- | --- |
//! | 85, 201, 306, 429, 500 | Scrolling `CYLINDER` tubes, seven records | `0x3f7fbe77` |
//! | 306..=428 | Inward `BEAM_1` screen streaks | `0x3f7f3b64` |
//! | 392..=651 | Scrolling `BG_1` tiles | `0x3f7fbe77` |
//! | 500..=894 | `SENKOU` and `CIRCLE_1` pair | `0x3f7f3b64`, `0x3f7eb852` |
//! | 500, 544 | Turning `SPHERE_1` and `SPHERE_3` | `0x3f7fbe77` |
//! | 661..=864 | Outward `BEAM_1` screen streaks | `0x3f7f3b64` |
//!
//! # Coordinate space
//!
//! Camera-local native view positions `(x, y, z)` (X right, Y down, Z forward)
//! convert to Bevy camera-local `(x, -y, -z) * 0.01`. Native Euler angles and
//! Q12 scales apply in the mesh's own axes.
//!
//! # Scrolling tubes
//!
//! Each record draws `repeats` `CYLINDER` segments for `rise + hold + fall`
//! ticks with the battle projection center and focal length `0x100`. At
//! tick `t` the scroll is `u = t * speed + scroll`. Repeat `k` sits at the
//! mesh-local Z offset `depth + (u mod 2462) + 2462 * k` before the record's
//! Euler angles, Q12 scales and the view translation `(0, 0, 256)` apply; the
//! angles start at the record values and rise by the increments per tick.
//! Repeats alternate the texture's V between `v` and `0.98046875 - v`, and the
//! first repeat mirrors while `u mod 4924 >= 2462`. A segment that leaves the
//! last repeat therefore enters as the first one of the next half period, so
//! segment `m = k - floor(u / 2462)` moves smoothly by `u` and mirrors when `m`
//! is odd. The color is the record RGB scaled by `p = t * 0x1000 / rise` over
//! the rise and by `0x1000 - n * 0x1000 / fall` over the fall.
//!
//! # Tiles
//!
//! Three columns 256 pixels apart scroll right by four pixels per tick modulo
//! 256. Each column draws `BG_1` texels `0..256` at rows 0..256 and texels
//! `0..256 x 0..76` at rows 256..332. The gray rises to `0x80` over 37 ticks,
//! holds 115 and falls over 108.
//!
//! # Streaks
//!
//! An emitter adds its rate in Q8 per tick and starts a streak for each whole
//! unit. A streak lies at native view `(-r * sin(a), r * cos(a), 512)` with
//! roll `a`, X scale `0x20` and Y scale `0x100` times its envelope, where the
//! birth radius is `300..=499`. Inward streaks shrink toward the center by
//! `1 - ease(t / 10, 0x4e0)`; outward ones grow from it by `ease(t / 10, -0x4e0)`.

use super::super::bahamut::ease;
use crate::native::world;
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Q12Vec3, Q12};

use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    recipe::{
        MeshAnimation, MeshAssetId, MeshBackdrop, MeshMotion, MeshRecipe, MeshSample, MeshTexture,
        PolygonBlend, ScreenCorner, ScreenLayerRecipe, ScreenPlacement, ScreenQuad, TextureAssetId,
        ViewProjection,
    },
    BATTLE_SCALE,
};

use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};

/// Identifies the tube segment.
pub(super) const CYLINDER: MeshAssetId = MeshAssetId(10);

/// Identifies the tube segment with mirrored texture V.
pub(super) const CYLINDER_MIRROR: MeshAssetId = MeshAssetId(11);

/// Identifies the first turning sphere.
pub(super) const SPHERE_1: MeshAssetId = MeshAssetId(12);

/// Identifies the second turning sphere.
pub(super) const SPHERE_3: MeshAssetId = MeshAssetId(13);

/// Identifies the turning star burst of the environment pair.
pub(super) const SENKOU: MeshAssetId = MeshAssetId(14);

/// Identifies the streak mesh.
pub(super) const BEAM_1: MeshAssetId = MeshAssetId(15);

/// Identifies the tile page.
pub(super) const BG_1: TextureAssetId = TextureAssetId(0);

/// Defines the texture V pivot of mirrored segments, float bits `0x3f7b0000`.
pub(super) const MIRROR_PIVOT: f32 = 0.980_468_75;

/// Defines the raw depth of the tubes, tiles and spheres, float bits `0x3f7fbe77`.
const FAR_DEPTH: f32 = 0.999;

/// Defines the raw depth of the streaks and the star burst, float bits `0x3f7f3b64`.
const MIDDLE_DEPTH: f32 = 0.997;

/// Defines the raw depth of the light disc, float bits `0x3f7eb852`.
const NEAR_DEPTH: f32 = 0.995;

/// Defines the tube segment length in native mesh units: half the 4924-unit scroll period.
const SEGMENT: i32 = 2462;

/// Holds a scrolling tube record.
struct Tube {
    /// Main age of the first draw.
    start: u32,
    /// Raw RGB bytes at full strength.
    color: [i32; 3],
    /// Native Euler angles at the first draw, `0x1000` per turn.
    euler: IVec3,
    /// Native Euler angle increase per tick.
    increment: IVec3,
    /// Q12 X/Y/Z scales.
    scale: IVec3,
    /// Rise, hold and fall durations in ticks.
    envelope: [u32; 3],
    /// Scroll increase per tick in native mesh units.
    speed: i32,
    /// Mesh-local Z offset of the first repeat in native mesh units.
    depth: i32,
    /// Number of repeats.
    repeats: i32,
    /// Scroll at the first draw in native mesh units.
    scroll: i32,
    /// Whether the tube zooms to fill windows wider than 4:3.
    ///
    /// Tubes with native pitch or yaw `0x400` lie across the view beside the
    /// eye: the sides of the upright ones and the ends of the level ones
    /// project just outside the 4:3 view's left and right edges. The other
    /// tubes surround the eye and fill any window.
    cover: bool,
}

/// Lists the scrolling tube records in start order.
const TUBES: [Tube; 7] = [
    tube(
        85,
        [128, 64, 64],
        [0x400, 0, 0],
        [0, 0, 4],
        0x400,
        [84, 32, 27],
        60,
        -2462,
        2,
        0,
    ),
    tube(
        85,
        [255, 0, 0],
        [0x400, 0, 0],
        [0, 0, 16],
        0x400,
        [84, 32, 27],
        20,
        -2462,
        2,
        1231,
    ),
    tube(
        201,
        [0, 0, 255],
        [0, 0x400, 0],
        [0, 0, 4],
        0x400,
        [27, 78, 30],
        20,
        -2462,
        2,
        0,
    ),
    tube(
        201,
        [128, 0, 128],
        [0, 0x400, 0],
        [0, 0, 8],
        0x400,
        [27, 78, 30],
        60,
        -2462,
        2,
        1231,
    ),
    tube(
        306,
        [0, 64, 128],
        [0, 0, 0],
        [0, 0, 4],
        0x800,
        [30, 56, 37],
        25,
        -1231,
        2,
        0,
    ),
    tube(
        429,
        [0, 128, 0],
        [0, 0x800, 0],
        [0, 0, 4],
        0x800,
        [37, 34, 36],
        60,
        -3693,
        2,
        0,
    ),
    tube(
        500,
        [240, 128, 0],
        [0, 0x800, 0],
        [0, 0, -24],
        0x800,
        [36, 192, 51],
        0,
        -3693,
        3,
        0,
    ),
];

/// Declares a tube record; `depth_scale` is the Q12 Z scale beside the X/Y scale `0x800`.
///
/// Tubes with native pitch or yaw `0x400` zoom to fill windows wider than 4:3.
#[allow(clippy::too_many_arguments)]
const fn tube(
    start: u32,
    color: [i32; 3],
    euler: [i32; 3],
    increment: [i32; 3],
    depth_scale: i32,
    envelope: [u32; 3],
    speed: i32,
    depth: i32,
    repeats: i32,
    scroll: i32,
) -> Tube {
    let cover = euler[0] == 0x400 || euler[1] == 0x400;
    Tube {
        start,
        color,
        euler: IVec3::new(euler[0], euler[1], euler[2]),
        increment: IVec3::new(increment[0], increment[1], increment[2]),
        scale: IVec3::new(0x800, 0x800, depth_scale),
        envelope,
        speed,
        depth,
        repeats,
        scroll,
        cover,
    }
}

impl Tube {
    /// Returns the record's lifetime in ticks.
    fn life(&self) -> u32 {
        self.envelope[0] + self.envelope[1] + self.envelope[2]
    }

    /// Returns the scroll at tick `t`.
    fn scroll_at(&self, t: u32) -> i32 {
        t as i32 * self.speed + self.scroll
    }

    /// Returns the Q12 strength of the record color at tick `t`.
    fn strength(&self, t: u32) -> i32 {
        let [rise, hold, fall] = self.envelope;
        if t < rise {
            Q12::ratio(t as i32, rise as i32).0
        } else if t < rise + hold {
            0x1000
        } else {
            0x1000 - Q12::ratio((t - rise - hold) as i32, fall as i32).0
        }
    }

    /// Returns the segment indices drawn at tick `t`.
    fn segments(&self, t: u32) -> std::ops::Range<i32> {
        let first = -(self.scroll_at(t).div_euclid(SEGMENT));
        first..first + self.repeats
    }

    /// Builds segment `m` from tick `t` until it leaves the repeats or the record ends.
    fn segment(&self, m: i32, t: u32) -> MeshRecipe {
        let samples = (t..self.life())
            .take_while(|tick| self.segments(*tick).contains(&m))
            .map(|tick| {
                let euler = self.euler + self.increment * tick as i32;
                let rotation = euler_yxz(euler);
                let scale = Q12Vec3(self.scale).to_vec3();
                // The segment offset along native mesh-local Z converts to Bevy -Z at 0.01.
                let offset = (self.depth + self.scroll_at(tick) + SEGMENT * m) as f32;
                let local = Vec3::new(0.0, 0.0, -offset * BATTLE_SCALE);
                let strength = self.strength(tick);
                // The color mixes toward black by `0x1000 - strength`; mode 0xd then
                // multiplies the white vertex colors by the RGB bytes over 255.
                let color = Vec3::from_array(self.color.map(|channel| {
                    (channel - Q12(strength).complement().mul(channel)) as f32 / 255.0
                }));
                MeshSample {
                    transform: Transform {
                        // Native view (0, 0, 256) converts to Bevy camera-local (0, 0, -2.56).
                        translation: Vec3::new(0.0, 0.0, -256.0 * BATTLE_SCALE)
                            + rotation * (scale * local),
                        rotation,
                        scale,
                    },
                    display_mix: color.extend(1.0),
                    ..MeshSample::IDENTITY
                }
            })
            .collect::<Vec<_>>();
        MeshRecipe {
            mesh: if m.rem_euclid(2) == 1 {
                CYLINDER_MIRROR
            } else {
                CYLINDER
            },
            motion: Some(MeshMotion::Backdrop(MeshBackdrop {
                depth: FAR_DEPTH,
                // The far opening of the tubes lies at the view center, behind the
                // burst, as captures of the original show.
                projection: Some(ViewProjection {
                    center: Vec2::new(160.0, 120.0),
                    focal: 256.0,
                }),
                cover: self.cover,
            })),
            animation: MeshAnimation::Samples(samples.into()),
            ..MeshRecipe::DEFAULT
        }
    }
}

/// Returns the tube segments that start drawing at a main age.
fn tubes(age: u32) -> Vec<MeshRecipe> {
    let mut births = Vec::new();
    for tube in &TUBES {
        let Some(t) = age.checked_sub(tube.start) else {
            continue;
        };
        if t >= tube.life() {
            continue;
        }
        for m in tube.segments(t) {
            let entering = t == 0 || !tube.segments(t - 1).contains(&m);
            if entering {
                births.push(tube.segment(m, t));
            }
        }
    }
    births
}

/// Defines the main age of the first tile draw.
const TILE_AGE: u32 = 392;

/// Lists the tile rise, hold and fall durations in ticks.
const TILE_ENVELOPE: [u32; 3] = [37, 115, 108];

/// Builds the scrolling tiles over their 260 ticks.
fn tiles() -> ScreenLayerRecipe {
    let [rise, hold, fall] = TILE_ENVELOPE;
    let frames = (0..rise + hold + fall)
        .map(|t| {
            // Raw gray 0x80 shows the texture unmodulated.
            let gray = if t < rise {
                Q12::ratio(t as i32, rise as i32).mul(0x80)
            } else if t < rise + hold {
                0x80
            } else {
                0x80 - Q12::ratio((t - rise - hold) as i32, fall as i32).mul(0x80)
            };
            let color = Vec3::splat(color::modulation(gray));
            let scroll = (4 * t as i32) & 0xff;
            let mut quads = Vec::with_capacity(6);
            for column in 0..3 {
                let x = (scroll - 256 + 256 * column) as f32;
                for (top, height) in [(0.0, 256.0), (256.0, 76.0)] {
                    let corner = |dx: f32, dy: f32| ScreenCorner {
                        position: Vec2::new(x + dx, top + dy),
                        texel: Vec2::new(dx, dy),
                        color,
                        row: None,
                    };
                    quads.push(ScreenQuad {
                        corners: [
                            corner(0.0, 0.0),
                            corner(256.0, 0.0),
                            corner(0.0, height),
                            corner(256.0, height),
                        ],
                        scroll: None,
                    });
                }
            }
            quads
        })
        .collect::<Vec<_>>();
    ScreenLayerRecipe {
        texture: Some(BG_1),
        blend: PolygonBlend::Additive,
        depth: FAR_DEPTH,
        frames: frames.into(),
        placement: ScreenPlacement::Fixed,
    }
}

/// Returns a camera-local backdrop mesh at a native view translation.
///
/// A `cover` mesh fills the 320 by 240 view and zooms to fill wider windows.
fn backdrop(mesh: MeshAssetId, depth: f32, cover: bool, samples: Vec<MeshSample>) -> MeshRecipe {
    MeshRecipe {
        mesh,
        texture: MeshTexture::Source,
        motion: Some(MeshMotion::Backdrop(MeshBackdrop {
            depth,
            projection: None,
            cover,
        })),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds a turning sphere on the view axis at native depth 512.
///
/// The angles rise by `increment` per tick from zero at Q12 scale `0x300`; the
/// fade falls from `0x1000` over the rise, holds zero and rises to `0x1000`
/// over the fall.
fn sphere(mesh: MeshAssetId, increment: IVec3, envelope: [i32; 3]) -> MeshRecipe {
    let [rise, hold, fall] = envelope;
    let samples = (0..rise + hold + fall)
        .map(|t| {
            let fade = if t < rise {
                0x1000 - Q12::ratio(t, rise).0
            } else if t < rise + hold {
                0
            } else {
                Q12::ratio(t - rise - hold, fall).0
            };
            MeshSample {
                transform: Transform {
                    // The original places the spheres at native view (0, -74, 512); captures
                    // of the original show them centered on the view axis with the tubes, so
                    // they sit at (0, 0, 512), Bevy camera-local (0, 0, -5.12).
                    translation: Vec3::new(0.0, 0.0, -512.0) * BATTLE_SCALE,
                    rotation: euler_yxz(increment * t),
                    scale: Vec3::splat(Q12(0x300).to_f32()),
                },
                display_mix: color::keep(color::inverse_level(fade)),
                ..MeshSample::IDENTITY
            }
        })
        .collect();
    backdrop(mesh, FAR_DEPTH, true, samples)
}

/// Defines the lifetime of the environment pair in ticks.
const PAIR_TICKS: i32 = 395;

/// Builds the star burst and the light disc of the environment pair.
///
/// Before tick 36 the Q12 scale is `0x40` and the fade falls from `0x1000`.
/// Afterward, with `n = t - 36`, `p = n * 0x1000 / 359` and
/// `w = sin((n % 15) * 0x1000 / 15)`, the scale is
/// `((p << 4 >> 12) + 0x40) * ((((w + 0x1000) / 2 * 0x1800 >> 12) - 0x800) * p >> 12) + 0x1000) >> 12`
/// and the fade is zero until tick 365, then rises over 30 ticks. The star
/// burst turns by `(t << 7, t << 6, t << 5)`; the disc keeps its axes. Both sit
/// at native view `(0, 0, 512)`.
fn pair() -> [MeshRecipe; 2] {
    let mut burst = Vec::new();
    let mut disc = Vec::new();
    for t in 0..PAIR_TICKS {
        let (scale, fade) = if t < 36 {
            (0x40, 0x1000 - Q12::ratio(t, 36).0)
        } else {
            let n = t - 36;
            let p = Q12::ratio(n, 359).0;
            let angle = Q12::ratio(n % 15, 15).0 as f32 * Angle::RADIANS_PER_UNIT;
            let wave = Q12::from_f32_round(angle.sin()).0;
            let swing = Q12((wave + 0x1000) / 2).mul(0x1800) - 0x800;
            let scale = Q12(Q12(0x10).mul(p) + 0x40).mul(Q12(swing).mul(p) + 0x1000);
            let fade = if n < 329 {
                0
            } else {
                Q12::ratio(t - 365, 30).0
            };
            (scale, fade)
        };
        let sample = |rotation: Quat| MeshSample {
            transform: Transform {
                // Native view (0, 0, 512) converts to Bevy camera-local (0, 0, -5.12).
                translation: Vec3::new(0.0, 0.0, -512.0 * BATTLE_SCALE),
                rotation,
                scale: Vec3::splat(Q12(scale).to_f32()),
            },
            display_mix: color::keep(color::inverse_level(fade)),
            ..MeshSample::IDENTITY
        };
        burst.push(sample(euler_yxz(IVec3::new(t << 7, t << 6, t << 5))));
        disc.push(sample(Quat::IDENTITY));
    }
    [
        backdrop(SENKOU, MIDDLE_DEPTH, false, burst),
        backdrop(super::CIRCLE_1, NEAR_DEPTH, false, disc),
    ]
}

/// Holds the Q8 birth accumulators of the two streak emitters.
#[derive(Clone, Copy)]
pub(super) struct Streaks {
    /// Inward emitter accumulator in Q8 births.
    inward: i32,
    /// Outward emitter accumulator in Q8 births.
    outward: i32,
}

impl Streaks {
    /// Starts both accumulators at zero.
    pub(super) const NEW: Self = Self {
        inward: 0,
        outward: 0,
    };
}

/// Defines the main age of the inward streak emitter.
const INWARD_AGE: u32 = 306;

/// Defines the main age of the outward streak emitter.
const OUTWARD_AGE: u32 = 661;

/// Returns the Q8 birth rate of an emitter with peak `peak` at local tick `t`, or `None` after its fall.
fn rate(t: i32, [rise, hold, fall]: [i32; 3], peak: i32) -> Option<i32> {
    if t < rise {
        Some(Q12::ratio(t, rise).mul(peak))
    } else if t < rise + hold {
        Some(peak)
    } else if t < rise + hold + fall {
        Some(Q12::ratio(t - rise - hold, fall).mul(-peak) + peak)
    } else {
        None
    }
}

/// Builds a streak with birth radius `radius` and roll `angle` in Q12 turns.
fn streak(radius: i32, angle: i32, inward: bool) -> MeshRecipe {
    let roll = Angle(angle).radians();
    let (sin, cos) = (
        Q12::from_f32_round(roll.sin()).0,
        Q12::from_f32_round(roll.cos()).0,
    );
    let samples = (0..10)
        .map(|t| {
            let e =
                Q12::from_f32_trunc(ease(t as f32 / 10.0, if inward { 0x4e0 } else { -0x4e0 })).0;
            let (r, height) = if inward {
                (
                    Q12(e).complement().mul(radius),
                    Q12(e).complement().mul(0x100),
                )
            } else {
                (Q12(e).mul(radius), Q12(0x100).mul(e))
            };
            let x = -Q12(sin).mul(r);
            let y = Q12(cos).mul(r);
            MeshSample {
                transform: Transform {
                    // Native view (x, y, 512) converts to Bevy camera-local (x, -y, -512) * 0.01.
                    translation: world(IVec3::new(x, y, 512)),
                    rotation: euler_yxz(IVec3::new(0, 0, angle)),
                    // Native Z scale zero flattens the flat streak; the smallest Q12
                    // step 1 / 4096 keeps an invertible basis.
                    scale: Vec3::new(0x20 as f32, height as f32, 1.0) / 4096.0,
                },
                ..MeshSample::IDENTITY
            }
        })
        .collect();
    backdrop(BEAM_1, MIDDLE_DEPTH, false, samples)
}

impl Streaks {
    /// Returns the streaks that start at a main age and advances the accumulators.
    fn births(&mut self, age: u32, random: &mut SmallRng) -> Vec<MeshRecipe> {
        let mut births = Vec::new();
        for (start, envelope, peak, inward) in [
            (INWARD_AGE, [30, 56, 37], 0x400, true),
            (OUTWARD_AGE, [57, 132, 15], 0x300, false),
        ] {
            let Some(t) = age.checked_sub(start) else {
                continue;
            };
            let Some(rate) = rate(t as i32, envelope, peak) else {
                continue;
            };
            let accumulator = if inward {
                &mut self.inward
            } else {
                &mut self.outward
            };
            *accumulator += rate;
            while *accumulator > 0xff {
                *accumulator -= 0x100;
                let radius = random.random_range(0..200) + 300;
                let angle = random.random_range(0..4096);
                births.push(streak(radius, angle, inward));
            }
        }
        births
    }
}

/// Returns the screen environment operations that start at a main age.
pub(super) fn births(age: u32, streaks: &mut Streaks, random: &mut SmallRng) -> Vec<MeshRecipe> {
    let mut births = tubes(age);
    if age == 500 {
        births.extend(pair());
        births.push(sphere(SPHERE_1, IVec3::new(32, 16, 5), [36, 254, 75]));
    }
    if age == 544 {
        births.push(sphere(SPHERE_3, IVec3::new(136, 68, 17), [108, 198, 15]));
    }
    births.extend(streaks.births(age, random));
    births
}

/// Returns the tile layer when it starts at a main age.
pub(super) fn tile_layer(age: u32) -> Option<ScreenLayerRecipe> {
    (age == TILE_AGE).then(tiles)
}
