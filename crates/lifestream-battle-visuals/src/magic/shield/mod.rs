//! Defines Shield, whose shell assembles around the recipient before a mesh spins away.
//!
//! [`Shield`] plays at the first result recipient. It saves the recipient's
//! first attachment, sizes the parts from the recipient's native size and
//! starts a branch that the timeline below drives.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x16d` at the recipients; saves the recipient point. |
//! | 1..=12 | The 256 compiled shell triangles fly in along their normals and brighten. |
//! | 13..=15 | Draws the `SEALD` shell mesh. |
//! | 14 | Raises the white screen overlay over one battle frame. |
//! | 15..=39 | Draws the spinning `SEALD2` mesh; it fades from age 27. |
//! | 16 | Lowers the white screen overlay over three battle frames. |
//! | 32 | Reveals the results. |
//! | 44 | Returns. |
//!
//! # Sizes
//!
//! With native size `s`, `r = min(s + 0x120, 0x76c)`. The shell uses Q12 scale
//! `trunc(r * 0x1000 / 1000)` and the spinning mesh `trunc((r + 0x240) * 0x1000 / 0x1a9)`.
//!
//! # Shell triangles
//!
//! Each triangle moves by a native displacement `D` along its Q12 unit normal
//! `N = normalize((v1 - v2) x (v0 - v1))`, negated for the first 128
//! triangles. With a random magnitude `m` in `1000..=4999`, `D` starts at
//! `N * m >> 12` and loses `N * trunc(m / 12) >> 12` after each draw, so the
//! twelfth draw places the triangle near its compiled position. The textured
//! packets draw additively with raw gray `15 * a` on draws `a = 0..=7` and 128
//! after.
//!
//! # Colors
//!
//! The `SEALD` mesh uses control `0x80`, which keeps its source colors. The
//! spinning mesh draws with a black packed color and control `0` through its
//! age 11, then `(a - 12) * 0x155`; its source colors scale by
//! `255 - (control >> 4)` out of 255, which reaches zero on its last draw.
//!
//! # Packed color
//!
//! The `SEALD` mesh control `128` keeps all source colors, so the
//! [packed color](crate#packed-color) has no effect on it.
//!
//! # Differences
//!
//! - The game queues only the first recipient's result. Lifestream reveals
//!   every result at age 32, so a cast with more recipients cannot hold the
//!   action.

mod data;

use crate::native::world_float;
use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::rotation::euler_xyz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, LmdGeometry, LmdSource, MeshSource},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorSlot, EffectAnchor, EffectOperation, FragmentFace, FragmentFade, FragmentPath,
        FragmentPose, FragmentRecipe, FragmentSnapshot, MeshAnimation, MeshAssetId, MeshRecipe,
        MeshSample, OverlayRamp, PointSelection, SoundPlacement, SoundRecipe,
    },
    schema::{EffectScript, EffectScriptEntry},
    table::TexturedFace,
    BATTLE_SCALE,
};
use lifestream_fixed::{Q12Vec3, Q12};
use lifestream_render::model::ModelDepth;

use anyhow::{bail, ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};
use std::num::NonZeroU8;

/// Declares the compiled shell, the `SEALD` shell mesh and the spinning `SEALD2` mesh.
///
/// The shell triangles bind `SEALD.TIM` through texture page `0xac`, which
/// selects additive blending. Both meshes use descriptor flags `0xb1`, which
/// select additive blending, with native geometry multiplier 25.
pub(crate) static SHIELD: EffectScript = EffectScript {
    name: "seald",
    assets: &[
        EffectAsset::Lmd(LmdSource {
            asset: MeshAssetId(SHELL),
            mesh: LmdGeometry::Table(&data::SHELL),
            uv_size: None,
            held_quads: 0,
            texture: Some("ff7/data/battle/seald.tex"),
            shape: None,
            scale: 1.0,
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
            palette: 0,
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                SHELL_MESH,
                "ff7/data/battle/seald.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                SPINNER,
                "ff7/data/battle/seald2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&Shield),
};

/// Identifies the compiled shell.
const SHELL: usize = 0;

/// Identifies the `SEALD` shell mesh.
const SHELL_MESH: usize = 1;

/// Identifies the spinning `SEALD2` mesh.
const SPINNER: usize = 2;

/// Plays Shield at the first result recipient and reveals every result at age 32.
///
/// Action bindings must supply at least one result recipient with an attachment.
#[derive(Clone, Copy)]
struct Shield;

/// Identifies the saved recipient point.
const POINT: usize = 0;

/// Defines the number of compiled shell draws.
const SHELL_TICKS: u16 = 12;

/// Lists the shell intensity per draw from raw gray `15 * a` on draws 0..=7, then 128.
static SHELL_INTENSITY: [f32; SHELL_TICKS as usize] = [
    0.0,
    color::modulation(15),
    color::modulation(30),
    color::modulation(45),
    color::modulation(60),
    color::modulation(75),
    color::modulation(90),
    color::modulation(105),
    1.0,
    1.0,
    1.0,
    1.0,
];

/// Moves the compiled shell triangles along their normals.
#[derive(Debug)]
struct ShellFlight;

/// Supplies the shell flight path.
static SHELL_FLIGHT: ShellFlight = ShellFlight;

impl FragmentPath for ShellFlight {
    fn poses(
        &self,
        faces: &[FragmentFace],
        random: &mut SmallRng,
    ) -> Result<Vec<Vec<FragmentPose>>> {
        ensure!(
            faces.len() == data::SHELL.textured.len(),
            "Shield shell expects the compiled triangles"
        );
        let corner = |index: u16| -> Result<IVec3> {
            let [x, y, z] = data::SHELL_POSITIONS
                .get(usize::from(index))
                .context("Shield shell vertex is absent")?;
            Ok(IVec3::new(i32::from(*x), i32::from(*y), i32::from(*z)))
        };
        let mut poses = Vec::with_capacity(faces.len());
        for (index, face) in data::SHELL.textured.iter().enumerate() {
            let TexturedFace::Triangle { vertices, .. } = face else {
                bail!("Shield shell faces are triangles");
            };
            let [a, b, c] = *vertices;
            let (v0, v1, v2) = (corner(a)?, corner(b)?, corner(c)?);
            let cross = (v1 - v2).as_vec3().cross((v0 - v1).as_vec3());
            // The Q12 normalizer truncates each component.
            let mut normal = Q12Vec3::from_vec3_trunc(cross.normalize_or_zero()).0;
            if index < 0x80 {
                normal = -normal;
            }
            let magnitude = random.random_range(0..4000) + 1000;
            let mut offset = Q12Vec3(normal).scale(magnitude);
            let step = Q12Vec3(normal).scale(magnitude / 12);
            let mut face_poses = Vec::with_capacity(usize::from(SHELL_TICKS));
            for _ in 0..SHELL_TICKS {
                face_poses.push(FragmentPose {
                    translation: world_float(offset),
                    rotation: Quat::IDENTITY,
                    scale: Vec3::ONE,
                    darkness: 0.0,
                    texture_offset: Vec2::ZERO,
                });
                offset -= step;
            }
            poses.push(face_poses);
        }
        Ok(poses)
    }
}

/// Builds a mesh sample at the recipient point with a native Euler turn, a Q12 scale and the kept color factor in `0..=1`.
fn sample(angles: IVec3, scale: i32, kept: f32) -> MeshSample {
    MeshSample {
        transform: Transform {
            rotation: euler_xyz(angles),
            scale: Vec3::splat(Q12(scale).to_f32()),
            ..Transform::IDENTITY
        },
        display_mix: color::keep(kept),
        ..MeshSample::IDENTITY
    }
}

/// Builds a mesh clip at the recipient point.
fn clip(mesh: usize, samples: Vec<MeshSample>) -> EffectOperation {
    EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(mesh),
        anchor: EffectAnchor::saved(POINT),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

impl EffectBehavior for Shield {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        // The extent converts back from Bevy units to the native size.
        let radius = context
            .recipient_points
            .first()
            .and_then(Option::as_ref)
            .map(|point| ((point.extent / BATTLE_SCALE) as i32 + 0x120).min(0x76c))
            .context("shield requires the recipient's attachment")?;
        let shell_scale = Q12::ratio(radius, 1000).0;
        let spin_scale = Q12::ratio(radius + 0x240, 0x1a9).0;
        let mut operations = Vec::new();
        match age {
            0 => {
                operations.push(EffectOperation::sound(SoundRecipe {
                    sound: 0x16d,
                    placement: SoundPlacement::Recipients,
                }));
                operations.push(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(POINT),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                });
            }
            1 => {
                let mut shell = FragmentRecipe::new(SHELL, SHELL_TICKS);
                shell.snapshot = FragmentSnapshot::Geometry {
                    anchor: EffectAnchor::saved(POINT),
                    offset: Vec3::ZERO,
                    shape: 0.0,
                };
                shell.scale = Q12(shell_scale).to_f32();
                shell.motion.path = Some(&SHELL_FLIGHT);
                shell.release.mode = FragmentFade::Additive(&SHELL_INTENSITY);
                operations.push(EffectOperation::Fragments(shell));
            }
            13 => operations.push(clip(
                SHELL_MESH,
                (0..3)
                    .map(|_| sample(IVec3::ZERO, shell_scale, 1.0))
                    .collect(),
            )),
            14 => operations.push(EffectOperation::ScreenOverlay(OverlayRamp::Rise {
                updates: NonZeroU8::MIN,
            })),
            15 => {
                // Euler angles start at (0, 16, 4) and step by (42..=57, 8..=15, 32..=55) after each draw.
                let random = &mut context.random;
                let step = IVec3::new(
                    random.random_range(0..16) + 42,
                    random.random_range(0..8) + 8,
                    random.random_range(0..24) + 32,
                );
                operations.push(clip(
                    SPINNER,
                    (0..25)
                        .map(|draw| {
                            let control = if draw < 12 { 0 } else { (draw - 12) * 0x155 };
                            sample(
                                IVec3::new(0, 16, 4) + step * draw,
                                spin_scale,
                                color::inverse_level(control),
                            )
                        })
                        .collect(),
                ));
            }
            16 => operations.push(EffectOperation::ScreenOverlay(OverlayRamp::Reverse {
                updates: NonZeroU8::new(3).context("overlay duration is zero")?,
            })),
            _ => {}
        }
        let mut branch = context.branch(Some(0), 0);
        branch.start_all(operations)?;
        if age == 32 {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= 44))
    }
}
