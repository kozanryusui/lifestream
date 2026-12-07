//! Defines Slow (`MAGIC/SLOU`), whose clock flies from beside the camera to the recipients and expands.
//!
//! [`Slow`] runs a single clock for every recipient. It starts on the camera
//! plane beside the view, moves to a point 1000 native units above the
//! recipients' center while it deforms, turns to face the camera, and then
//! expands and fades while it spins.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x41` at the recipients (dispatch mode `0x20`); picks the start point and the step. |
//! | 0..=29 | Moves the clock by its step before each draw and morphs it toward the first shape. |
//! | 30..=44 | Holds the clock and turns its basis toward the camera axes. |
//! | 45 | Reveals every result. |
//! | 45..=59 | Draws the additive clock and hand, which expand, fade and spin. |
//! | 60 | Ends. |
//!
//! # Placement
//!
//! The recipients' center is the invocation placement: the midpoint of their
//! base placement X/Z bounds on the ground. With the center at native view `c`, the start point lies at
//! native view `(x, y, 0)` with `x = 2000` when `c.x < 0` and `-2000`
//! otherwise and `y = 1000` when `c.y < 0` and `-1000` otherwise: on the
//! camera plane on the far side of the view. The step is
//! `trunc((target - start) / 30)` per axis with the target at the center's
//! X/Z and native Y `-1000`. The step's direction `d` gives the clock basis
//! `[t, normalize(d x t), d]` with `t = normalize(d.z, 0, -d.x)`.
//!
//! # Basis
//!
//! Let `M` be the battle view composed with the clock basis, in native view
//! axes. On ages 30..=44, with `k = age - 30`, the clock draws with:
//!
//! 1. column 0: `((k * 0x1000 + m00 * (15 - k)) / 15, m10 * (15 - k) / 15, m20 * (15 - k) / 15)`, normalized;
//! 2. column 1: `(m01 * (15 - k) / 15, m11, m21)`, normalized;
//! 3. column 2: the normalized cross product of the two columns.
//!
//! Columns 0 and 1 are not perpendicular, so the basis shears; the clip draws
//! it through its linear map. From age 45 column 0 is `(0x1000, 0, 0)`,
//! column 1 `normalize(0, m11, m21)`, column 2 their cross product, and the
//! basis turns by native Euler angles `((k + 1) * 0x104, (k + 1) * 0x87, 0)`
//! with `k = age - 45`. The view part follows the camera on every frame.
//!
//! # Meshes
//!
//! | Ages | Clock and hand | Request | Uniform Q12 scale |
//! | --- | --- | --- | --- |
//! | 0..=44 | Unblended `SLOU1` and `HARI` | Inverse control 0 | `0x1000` |
//! | 45..=59 | Additive `SLOU1` and `HARI` | Inverse control `trunc(k * 0x1000 / 15)` | `0x1000 + trunc(k * 0x3000 / 15)` |
//!
//! The original sets the renderer color black before each draw, so the
//! inverse control mixes the meshes toward black by `(control >> 4) / 255`.
//! The hand turns by native Z `-0x100 * age` inside the clock basis.
//!
//! The clock's positions morph by shape index: on ages 0..=29 they move
//! linearly from the archive positions toward the first shape, reaching it on
//! age 29 (weight `(age + 1) / 30`). The additive clock replays the original's
//! update on its own mutable positions, starting from the archive positions:
//! frame `k` is `a + (b - p) * (k + 1) / 15` with `a` and `b` the two shapes
//! and `p` the previous frame ([`expansion`]).
//!
//! # Differences
//!
//! - The original's integer Q12 normalization and products run in floating
//!   point; the basis entries differ by less than `1 / 0x1000`.
//! - A paused age 45 can read the rotation that an earlier cast left (a
//!   shared-state side effect between casts); Lifestream starts from zero.
//! - The additive clock's mutable positions start from the archive positions;
//!   the original keeps the positions that an earlier cast left (a
//!   shared-state side effect between casts).

mod data;

use crate::native::{native, world};
use lifestream_battle::authoring::color;
use lifestream_fixed::Q12;

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshMorph, MeshSource},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ContinuityKey, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe, FrameSlot,
        MeshAnimation, MeshAssetId, MeshRecipe, MeshSample, SoundPlacement, SoundRecipe,
    },
    schema::{EffectScript, EffectScriptEntry},
    CameraPose,
};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;

/// Declares the unblended and additive clock and hand meshes and the dispatch entry.
pub(crate) static SLOW: EffectScript = EffectScript {
    name: "slou",
    assets: &[
        // Descriptor flags 0x00b4 draw the mesh opaque.
        EffectAsset::Mesh(MeshSource {
            scale: 50.0,
            morph: Some(MeshMorph::Positions(&data::SHAPE_A)),
            ..MeshSource::new(
                CLOCK.0,
                "ff7/data/battle/slou1.rsd",
                MeshBlend::Fixed(EffectBlend::Opaque),
            )
        }),
        // Descriptor flags 0x00b1 draw additively.
        EffectAsset::Mesh(MeshSource {
            scale: 50.0,
            morph: Some(MeshMorph::Computed(expansion)),
            ..MeshSource::new(
                FADING_CLOCK.0,
                "ff7/data/battle/slou1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 50.0,
            ..MeshSource::new(
                HAND.0,
                "ff7/data/battle/magic/slou/hari.rsd",
                MeshBlend::Fixed(EffectBlend::Opaque),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 50.0,
            ..MeshSource::new(
                FADING_HAND.0,
                "ff7/data/battle/magic/slou/hari.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&SLOW_START),
};

/// Supplies the state cloned at each invocation.
static SLOW_START: Slow = Slow {
    position: IVec3::ZERO,
    step: IVec3::ZERO,
    basis: Mat3::IDENTITY,
};

/// Flies, deforms, aligns and expands the clock, and reveals every result at age 45.
#[derive(Clone)]
struct Slow {
    /// Native clock position, moved by [`Slow::step`] before each draw on ages 0..=29.
    position: IVec3,
    /// Native step per battle frame toward the target above the center.
    step: IVec3,
    /// Native clock basis built from the step direction, columns in native world axes.
    basis: Mat3,
}

/// Defines the unblended clock mesh.
const CLOCK: MeshAssetId = MeshAssetId(0);

/// Defines the additive clock mesh of the expansion.
const FADING_CLOCK: MeshAssetId = MeshAssetId(1);

/// Defines the unblended hand mesh.
const HAND: MeshAssetId = MeshAssetId(2);

/// Defines the additive hand mesh of the expansion.
const FADING_HAND: MeshAssetId = MeshAssetId(3);

/// Defines the frame slot on the invocation's ground placement with world axes.
const ORIGIN: usize = 0;

/// Defines the number of frames that move the clock.
const FLIGHT_TICKS: u32 = 30;

/// Defines the age that starts the expansion and reveals the results.
const EXPANSION_AGE: u32 = 45;

/// Defines the age that ends the effect before drawing.
const END_AGE: u32 = 60;

/// Converts between native axes and Bevy axes; the matrix is its own inverse.
const AXES: Mat3 = Mat3::from_diagonal(Vec3::new(1.0, -1.0, -1.0));

/// Converts a Bevy rotation to a native matrix: `C * R * C` with `C = diag(1, -1, -1)`.
fn native_rotation(rotation: Quat) -> Mat3 {
    AXES * Mat3::from_quat(rotation) * AXES
}

/// Replays the expansion's position update on the additive clock's own positions.
///
/// `source` holds the archive positions in Bevy mesh-local units, one per
/// shape index. Frame `k` is `a + (b - p) * (k + 1) / 15`, with `p` the
/// previous frame and the archive positions before frame 0. The update is
/// linear, so it runs in Bevy axes as well as in native axes.
fn expansion(source: &[Vec3]) -> Result<Vec<Vec<Vec3>>> {
    ensure!(
        source.len() == data::SHAPE_A.len() && source.len() == data::SHAPE_B.len(),
        "slow clock shape count differs from its shape tables"
    );
    let shape = |table: &[[i16; 3]; 274]| -> Vec<Vec3> {
        table
            .iter()
            .map(|[x, y, z]| world(IVec3::new(i32::from(*x), i32::from(*y), i32::from(*z))))
            .collect()
    };
    let (first, second) = (shape(&data::SHAPE_A), shape(&data::SHAPE_B));
    let mut previous = source.to_vec();
    let mut frames = Vec::with_capacity(15);
    for frame in 0..15 {
        let weight = (frame + 1) as f32 / 15.0;
        let next = first
            .iter()
            .zip(&second)
            .zip(&previous)
            .map(|((a, b), p)| *a + (*b - *p) * weight)
            .collect::<Vec<_>>();
        previous = next.clone();
        frames.push(next);
    }
    Ok(frames)
}

/// Returns the native battle view rotation of the camera, mapping native world axes to native view axes.
///
/// Bevy camera-local axes are native view axes with Y and Z negated, so the
/// native view is `C * Q^-1 * C` for the camera rotation `Q`.
fn view(camera: &CameraPose) -> Result<Mat3> {
    Ok(native_rotation(camera.transform()?.rotation.inverse()))
}

/// Builds the clock basis from a native direction: columns `t`, `normalize(d x t)` and `d`.
fn direction_basis(direction: IVec3) -> Result<Mat3> {
    let direction = direction
        .as_vec3()
        .try_normalize()
        .context("slow clock step is zero")?;
    let side = Vec3::new(direction.z, 0.0, -direction.x)
        .try_normalize()
        .context("slow clock step is vertical")?;
    let up = direction
        .cross(side)
        .try_normalize()
        .context("slow clock basis is degenerate")?;
    Ok(Mat3::from_cols(side, up, direction))
}

/// Returns the clock basis in native view axes on `age`, before the uniform scale.
///
/// `composed` is the battle view composed with the clock basis.
fn aligned(composed: Mat3, age: u32) -> Result<Mat3> {
    // Q12 words keep the original's integer blend.
    let q12 = |value: f32| Q12::from_f32_round(value).0;
    let unit = |vector: IVec3| -> Result<Vec3> {
        vector
            .as_vec3()
            .try_normalize()
            .context("slow clock column is degenerate")
    };
    let [m00, m10, m20] = composed.x_axis.to_array().map(q12);
    let [m01, m11, m21] = composed.y_axis.to_array().map(q12);
    if age < FLIGHT_TICKS {
        return Ok(composed);
    }
    let (first, second) = if age < EXPANSION_AGE {
        let k = (age - FLIGHT_TICKS) as i32;
        (
            unit(IVec3::new(
                (k * 0x1000 + m00 * (15 - k)) / 15,
                m10 * (15 - k) / 15,
                m20 * (15 - k) / 15,
            ))?,
            unit(IVec3::new(m01 * (15 - k) / 15, m11, m21))?,
        )
    } else {
        (Vec3::X, unit(IVec3::new(0, m11, m21))?)
    };
    let third = first
        .cross(second)
        .try_normalize()
        .context("slow clock columns are parallel")?;
    let basis = Mat3::from_cols(first, second, third);
    Ok(if age < EXPANSION_AGE {
        basis
    } else {
        let k = (age - EXPANSION_AGE) as i32 + 1;
        basis * native_rotation(euler_yxz(IVec3::new(k * 0x104, k * 0x87, 0)))
    })
}

impl Slow {
    /// Picks the start point and step from the camera and the recipients' center.
    fn start(&mut self, context: &EffectContext) -> Result<()> {
        let camera = context
            .camera
            .as_ref()
            .context("slow requires the battle camera")?;
        let view = view(camera)?;
        let eye = native(camera.eye);
        // The invocation placement is the original's target-mask center.
        let center = native(context.origin);
        let local = view * (center - eye).as_vec3();
        let start = IVec3::new(
            if local.x < 0.0 { 2000 } else { -2000 },
            if local.y < 0.0 { 1000 } else { -1000 },
            0,
        );
        // The view rotation is orthonormal, so its transpose maps view axes back to world axes.
        self.position = (view.transpose() * start.as_vec3()).as_ivec3() + eye;
        // Each axis divides toward zero, as the original's integer step does.
        self.step = (center + IVec3::new(0, -1000, 0) - self.position) / FLIGHT_TICKS as i32;
        self.basis = direction_basis(self.step)?;
        Ok(())
    }

    /// Builds the one-frame clock and hand clips of `age`.
    fn draw(&self, context: &EffectContext, age: u32) -> Result<[EffectOperation; 2]> {
        let camera = context
            .camera
            .as_ref()
            .context("slow requires the battle camera")?;
        let view = view(camera)?;
        let composed = aligned(view * self.basis, age)?;
        let expansion = age.checked_sub(EXPANSION_AGE).map(|k| k as i32);
        let scale = Q12(expansion.map_or(0x1000, |k| 0x1000 + k * 0x3000 / 15)).to_f32();
        let control = expansion.map_or(0, |k| Q12::ratio(k, 15).0);
        let mix = color::keep(color::inverse_level(control));
        // Native world basis is the view transpose times the view-axis basis; Bevy axes
        // conjugate it by `C`.
        let clock = AXES * view.transpose() * composed * AXES * scale;
        let hand = clock * Mat3::from_quat(euler_yxz(IVec3::new(0, 0, -0x100 * age as i32)));
        let origin = context.origin * Vec3::new(1.0, 0.0, 1.0);
        let translation = world(self.position) - origin;
        let (shape, clock_mesh, hand_mesh) = match expansion {
            Some(k) => (k as f32, FADING_CLOCK, FADING_HAND),
            None => (
                (age + 1).min(FLIGHT_TICKS) as f32 / FLIGHT_TICKS as f32,
                CLOCK,
                HAND,
            ),
        };
        // The clock and the hand continue their clips of the previous frame.
        let clip = |mesh: MeshAssetId, linear: Mat3, shape: f32, key: u16| {
            EffectOperation::Mesh(MeshRecipe {
                mesh,
                anchor: EffectAnchor::frame(ORIGIN, Vec3::ZERO),
                animation: MeshAnimation::Samples(
                    vec![MeshSample {
                        transform: Transform::from_translation(translation),
                        display_mix: mix,
                        shape,
                        linear,
                        ..MeshSample::IDENTITY
                    }]
                    .into(),
                ),
                continuity: Some(ContinuityKey(key)),
                ..MeshRecipe::DEFAULT
            })
        };
        Ok([
            clip(clock_mesh, clock, shape, 0),
            clip(hand_mesh, hand, 0.0, 1),
        ])
    }
}

impl EffectBehavior for Slow {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age >= END_AGE {
            return Ok(Flow::Return);
        }
        if age == 0 {
            self.start(context)?;
            let mut branch = context.branch(None, 0);
            branch.start(EffectOperation::sound(SoundRecipe {
                sound: 0x41,
                placement: SoundPlacement::Recipients,
            }))?;
            // A frame that faces world +Z keeps world axes, so frame-local
            // points of later births are world offsets from the ground placement.
            branch.start(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(ORIGIN),
                origin: EffectAnchor::INVOCATION.ground(),
                axes: Vec3::ONE,
                heading: FrameHeading::Direction(Vec3::Z),
                offset: Vec3::ZERO,
                reach: None,
                floor: false,
            }))?;
        }
        if age < FLIGHT_TICKS {
            self.position += self.step;
        }
        if age == EXPANSION_AGE {
            context.reveal_recipients()?;
        }
        let operations = self.draw(context, age)?;
        context.branch(None, 0).start_all(operations)?;
        Ok(Flow::Running)
    }
}
