//! Builds Typhon's arena image, the arena fragments and the black ring quads.
//!
//! | Element | Births | Motion |
//! | --- | --- | --- |
//! | Arena image | Age 154; receivers bind it from age 155 through 405 | Top-down view of stage mesh 1 around frame 0 |
//! | Short fragments | Two per battle frame on ages 170..=219 (100) | 15 draws, rising and turning |
//! | Late fragments | Five per battle frame on ages 310..=359 (250), each drawing from the next frame | Rise into the sky, bounce once, fall back and rise again |
//! | Ring quads | Five hexagons per battle frame on ages 310..=354 | Black and opaque on the floor below each late fragment |
//!
//! The fragments are three compiled meshes of 12 vertices and 20 textured
//! triangles that sample the arena image opaquely, each triangle with its own
//! gray. The original releases the image at age 405, after which a late
//! fragment that still flies draws nothing; its impact puffs still draw.
//!
//! # Coordinate space
//!
//! Native frame-local `(x, y, z)` converts to frame-local Bevy `(x, -y, -z)`
//! at 0.01. Native Y points down, so a negative velocity rises. Angle bytes
//! times 16 are Q12 angles of the `Ry * Rx * Rz` builder; Q12 scales divide by
//! `0x1000`.

use super::{data, smoke, FRAME};
use crate::native::world_float;

use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, LmdGeometry, LmdSource},
    recipe::{
        CaptureRecipe, CaptureSlot, CaptureSubject, CaptureView, EffectOperation, MeshAnimation,
        MeshAssetId, MeshRecipe, MeshSample, MeshTexture, Polygon, PolygonBlend, PolygonRecipe,
        PolygonShape, PolygonVertex, SpriteRecipe,
    },
    table::MeshTable,
};
use lifestream_render::model::ModelDepth;

use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};
use std::sync::Arc;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F32Trunc;

/// Identifies the first fragment mesh; the three meshes use consecutive identities.
const FRAGMENT: usize = 4;

/// Defines the width and height of the arena image in pixels, which the fragment UVs address.
const IMAGE: UVec2 = UVec2::new(256, 256);

/// Declares fragment mesh `index` in `0..3`, which binds the arena image at birth.
///
/// Indices above 2 declare the third mesh.
pub(super) const fn mesh(index: usize) -> EffectAsset {
    let table: &'static MeshTable = match index {
        0 => &data::FRAGMENT_0,
        1 => &data::FRAGMENT_1,
        _ => &data::FRAGMENT_2,
    };
    EffectAsset::Lmd(LmdSource {
        asset: MeshAssetId(FRAGMENT + index),
        mesh: LmdGeometry::Table(table),
        uv_size: Some(IMAGE),
        held_quads: 0,
        texture: None,
        shape: None,
        scale: 1.0,
        blend: EffectBlend::Opaque,
        depth: ModelDepth::Automatic,
        palette: 0,
    })
}

/// Defines the invocation age that captures the arena image.
pub(super) const CAPTURE_AGE: u32 = 154;

/// Defines the last invocation age that draws captured fragments.
const RELEASE_AGE: u32 = 405;

/// Defines the top-down arena image of stage mesh 1 around frame 0.
///
/// The original composes the fixed transform with Q12 rows `(-0x200, 0, 0)`,
/// `(0, 0, 0x200)`, `(0, 0x200, 0)` and translation `(0, -875, 8192)` after the
/// frame transform, so `view = (-x / 8, z / 8, y / 8) + (0, -875, 8192)` for a
/// native frame-local point. The 256 x 256 image is the graphics-mode-2 size
/// whose pixels the compiled UVs address; it uses the battle projection, focal
/// length `0x200`: field of view `2 * atan(120 / 512)`.
pub(super) fn capture() -> CaptureRecipe {
    CaptureRecipe {
        slot: CaptureSlot(0),
        view: CaptureView::Native {
            anchor: FRAME,
            matrix: Mat3::from_cols(
                Vec3::new(-0.125, 0.0, 0.0),
                Vec3::new(0.0, 0.0, 0.125),
                Vec3::new(0.0, 0.125, 0.0),
            ),
            translation: Vec3::new(0.0, -875.0, 8192.0),
            fov: 2.0 * (120.0_f32 / 512.0).atan(),
        },
        subject: CaptureSubject::Arena(0),
        key: false,
        size: IMAGE,
        // Fragments stop drawing the image after RELEASE_AGE, but the effect
        // drains later: the return waits up to 15 ticks of camera tail and the
        // overlay reverse ramp runs 5 more ticks. The cap covers both, so it
        // ends on age RELEASE_AGE + 15 + 5.
        ticks: (RELEASE_AGE + 20 - CAPTURE_AGE + 1) as u16,
    }
}

/// Holds a fragment's birth state in native frame-local units.
struct Fragment {
    /// Zero-based fragment mesh, `random % 3`.
    mesh: usize,
    /// Native position.
    position: IVec3,
    /// Native Y velocity per battle frame; negative rises.
    velocity: i32,
    /// X, Y and Z angle bytes; the 15-bit random source leaves the Z byte zero.
    angles: [u8; 3],
    /// Q12 uniform scale.
    scale: i32,
}

impl Fragment {
    /// Draws the mesh, a ground position at `distance` around native `(0, 0, 7000)`, the angles and the scale order of a fragment birth.
    fn new(random: &mut SmallRng, distance: (i32, i32)) -> Self {
        let mesh = random.random_range(0..3);
        let angle = random.random_range(0..0x1000);
        let radius = random.random_range(0..distance.0) + distance.1;
        Self {
            mesh,
            position: IVec3::new(
                TRIG.sin(Angle(angle)).mul(radius),
                0,
                TRIG.sin(Angle(angle + 0x400)).mul(radius) + 7000,
            ),
            velocity: 0,
            angles: [0, 0, 0],
            scale: 0,
        }
    }

    /// Draws the angle bytes from a 15-bit random value.
    fn turn(&mut self, random: &mut SmallRng) {
        let value: u16 = random.random_range(0..0x8000);
        self.angles = [(value & 0xff) as u8, (value >> 8) as u8, 0];
    }

    /// Returns the frame-local Bevy pose of the current state.
    fn pose(&self) -> MeshSample {
        let [x, y, z] = self.angles.map(|angle| f32::from(angle) * 16.0);
        MeshSample {
            transform: Transform {
                translation: world_float(self.position),
                rotation: euler_yxz(Vec3::new(x, y, z)),
                scale: Vec3::splat(Q12(self.scale).to_f32()),
            },
            ..MeshSample::IDENTITY
        }
    }

    /// Adds wrapping steps to the angle bytes.
    fn step(&mut self, steps: [u8; 3]) {
        for (angle, step) in self.angles.iter_mut().zip(steps) {
            *angle = angle.wrapping_add(step);
        }
    }

    /// Returns a mesh clip of the given poses at frame 0.
    fn clip(&self, poses: Vec<MeshSample>) -> MeshRecipe {
        MeshRecipe {
            mesh: MeshAssetId(FRAGMENT + self.mesh),
            anchor: FRAME,
            texture: MeshTexture::Capture(CaptureSlot(0)),
            animation: MeshAnimation::Samples(poses.into()),
            ..MeshRecipe::DEFAULT
        }
    }
}

/// Builds a short fragment born on the current battle frame.
///
/// It starts at native distance `random % 4000 + 1000` around `(0, 0, 7000)`
/// with Y velocity `-(random % 200 + 400)` and Q12 scale `random % 0x180 + 0x80`.
/// It draws 15 times; after each of the first 14 draws Y adds the velocity and
/// the angle bytes add `(1, 16, 32)`.
pub(super) fn short(random: &mut SmallRng) -> MeshRecipe {
    let mut fragment = Fragment::new(random, (4000, 1000));
    fragment.velocity = -(random.random_range(0..200) + 400);
    fragment.turn(random);
    fragment.scale = random.random_range(0..0x180) + 0x80;
    let mut poses = Vec::with_capacity(15);
    for draw in 0..15 {
        poses.push(fragment.pose());
        if draw < 14 {
            fragment.position.y += fragment.velocity;
            fragment.step([1, 16, 32]);
        }
    }
    fragment.clip(poses)
}

/// Holds a late fragment's birth and its ring hexagon.
pub(super) struct Late {
    /// Invocation age of the birth; the fragment draws from the next battle frame.
    birth: u32,
    /// Birth state of the fragment.
    fragment: Fragment,
    /// Native frame-local ring points on the floor around the fragment.
    ring: [IVec3; 6],
}

impl Late {
    /// Draws a late fragment born at invocation age `birth`.
    ///
    /// It starts at native distance `random % 7000 + 3000` around
    /// `(0, 0, 7000)` with zero velocity and Q12 scale `random % 0x600 + 0x100`.
    /// Its ring has six points at native radius `scale * 5000 >> 12` around the
    /// fragment; point `i` lies at angle `i * 0x2aa + (random & 0x1ff)`.
    pub(super) fn new(birth: u32, random: &mut SmallRng) -> Self {
        let mut fragment = Fragment::new(random, (7000, 3000));
        fragment.turn(random);
        fragment.scale = random.random_range(0..0x600) + 0x100;
        let radius = Q12(fragment.scale).mul(5000);
        let center = fragment.position;
        let ring = std::array::from_fn(|index| {
            let angle = index as i32 * 0x2aa + random.random_range(0..0x200);
            IVec3::new(
                center.x + TRIG.sin(Angle(angle)).mul(radius),
                0,
                center.z + TRIG.sin(Angle(angle + 0x400)).mul(radius),
            )
        });
        Self {
            birth,
            fragment,
            ring,
        }
    }

    /// Returns the fragment clip and its impact puffs with their invocation ages.
    ///
    /// Each draw comes first. Then Y adds the velocity. A Y below native -19999
    /// starts a puff at native `(x, -20000, z)`; the first crossing clamps Y to
    /// -20000 and sets the velocity to `random % 200 + 100`, the second retires
    /// the fragment. Otherwise the velocity becomes `(v * 0xf80 >> 12) - 50` and
    /// the angle bytes add `(1, 8, 16)`. Draws after age 405 do not show.
    pub(super) fn flight(
        mut self,
        random: &mut SmallRng,
    ) -> (Option<MeshRecipe>, Vec<(u32, SpriteRecipe)>) {
        let mut poses = Vec::new();
        let mut impacts = Vec::new();
        let mut crossings = 0;
        // The second crossing comes within about 46 draws; the bound only guards the loop.
        for draw in 0..256 {
            let age = self.birth + 1 + draw;
            if age <= RELEASE_AGE {
                poses.push(self.fragment.pose());
            }
            self.fragment.position.y += self.fragment.velocity;
            if self.fragment.position.y < -19999 {
                let point = world_float(self.fragment.position.with_y(-20000));
                impacts.push((age, smoke::impact(point, random)));
                crossings += 1;
                if crossings > 1 {
                    break;
                }
                self.fragment.position.y = -20000;
                self.fragment.velocity = random.random_range(0..200) + 100;
            } else {
                self.fragment.velocity = Q12(self.fragment.velocity).mul(0xf80) - 50;
                self.fragment.step([1, 8, 16]);
            }
        }
        let clip = (!poses.is_empty()).then(|| self.fragment.clip(poses));
        (clip, impacts)
    }

    /// Returns the ring's black quads, drawn from its birth through age 354.
    ///
    /// Two opaque quads, `(p1, p2, p0, p3)` and `(p0, p3, p5, p4)`, fill the
    /// hexagon at native Y 0. Births after age 354 draw no ring.
    pub(super) fn ring(&self) -> Option<EffectOperation> {
        let frames = 355_u32
            .checked_sub(self.birth)
            .filter(|frames| *frames > 0)?;
        let corner = |index: usize| PolygonVertex {
            position: self
                .ring
                .get(index)
                .map_or(Vec3::ZERO, |point| world_float(*point)),
            offset: Vec2::ZERO,
            color: Vec3::ZERO,
        };
        let polygons = [[1, 2, 0, 3], [0, 3, 5, 4]].map(|order| Polygon {
            delay: 0,
            frames: Arc::from(vec![PolygonShape::Quad(order.map(corner)); frames as usize]),
        });
        Some(EffectOperation::Polygons(PolygonRecipe {
            blend: PolygonBlend::Opaque,
            ..PolygonRecipe::new(FRAME, Arc::from(polygons))
        }))
    }
}
