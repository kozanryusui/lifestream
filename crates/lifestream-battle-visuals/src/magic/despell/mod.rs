//! Defines DeSpell, whose crystal turns toward the camera and breaks apart in front of each recipient.
//!
//! [`DeSpell`] runs a branch per result recipient, starting six ticks apart.
//! Every part faces the camera's horizontal direction from the recipient's
//! first attachment, which the branch reads from the camera on every battle
//! frame: the native turn `A` takes native `(0, 0, -1)` to the horizontal
//! direction from the point toward the eye. The parts sit native radius
//! `R = min(s + 0xe0, 0x4f2)` toward the camera, for native size `s`.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Saves the point; plays sound `0x86` there. |
//! | 0..=32 | Draws the `DETHP_2` crystal; it fades in over ages 0..=7 and turns by `0x30` per frame. |
//! | 0..=51 | Draws the `LIGHT_1` glow facing the camera. |
//! | 12, 16, 20, 24 | Starts a `DETHP_1` side mesh. |
//! | 31 | Raises the white screen overlay over one battle frame. |
//! | 32 | Lowers the white screen overlay over four battle frames. |
//! | 33..=53 | Draws the compiled polygons as they move apart in the crystal's pose. |
//! | 44 | Reveals the recipient's result. |
//! | 54 | Ends the branch. |
//!
//! # Parts
//!
//! | Part | Native pose | Q12 scale | Color |
//! | --- | --- | --- | --- |
//! | Crystal | Turn `A * Ry(spin)` at `point + A * (0, 0, -R)` | `0x400` | Control `0x80 - 16 * (8 - a)` before age 8, then `0x80` |
//! | Glow | Faces the camera at `point + A * (0, 0, -R)` | `0xbda` | Inverse control `(8 - a) * 0x200` before age 8, 0 through 42, then `(a - 43) * 0x200`, capped at `0x1000` |
//! | Side `i` | Turn `A * Rz(p)` at `point + A * Rz(p) * (0, -r, -R)` | `0x435` | Control `0x80 - 16 * (8 - a)` before age 8, `0x80 - 16 * (a - (L - 8))` from age `L - 8` |
//!
//! A side starts with phase `p = i * 0x400` and radius offset `r = 375` and
//! draws ages `0..=L` with `L = 50 - start`. From age `L - 17`, each draw
//! adds `0x80` to `p` and 62 to `r` afterward. Controls `c` below 128 scale the
//! source colors by `2 * c` out of 255; inverse controls by `255 - (c >> 4)`.
//!
//! # Breakup
//!
//! The 16 triangles and 8 quads keep the crystal's pose. Each moves along its
//! Q12 unit normal `normalize((v1 - v2) x (v0 - v1))` by `normal * 0x180 >> 12`
//! native units per draw, starting at zero. Their textured packets draw
//! additively with raw gray 128 on breakup ages 0..=3 and
//! `max(128 - 10 * (k - 4), 0)` from age 4.
//!
//! # Packed color
//!
//! The glow sets a black [packed color](crate#packed-color) before the crystal
//! and the sides draw, so their controls mix them toward black.

mod data;

use crate::native::world_float;
use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::rotation::euler_xyz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, LmdGeometry, LmdSource, MeshSource},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorSlot, ContinuityKey, EffectAnchor, EffectOperation, FragmentFace, FragmentFade,
        FragmentPath, FragmentPose, FragmentRecipe, FragmentSnapshot, FrameHeading, FrameRecipe,
        FrameSlot, MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample, OverlayRamp,
        PointSelection, SoundRecipe,
    },
    schema::{EffectScript, EffectScriptEntry},
    table::TexturedFace,
    BATTLE_SCALE,
};
use lifestream_fixed::{Q12Vec3, Q12};
use lifestream_render::model::ModelDepth;

use anyhow::{bail, ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use rand::rngs::SmallRng;
use std::{iter, num::NonZeroU8};

/// Declares the compiled polygons and the side, crystal and glow meshes.
///
/// The polygons bind `DETHPE_1.TIM` through texture page `0xac`, which selects
/// additive blending. The meshes use descriptor flags `0xb1`, which select
/// additive blending, with native geometry multipliers 75, 100 and 25.
pub(crate) static DESPELL: EffectScript = EffectScript {
    name: "dethper",
    assets: &[
        EffectAsset::Lmd(LmdSource {
            asset: MeshAssetId(SHARDS),
            mesh: LmdGeometry::Table(&data::SHARDS),
            uv_size: None,
            held_quads: 0,
            texture: Some("ff7/data/battle/dethpe_1.tex"),
            shape: None,
            scale: 1.0,
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
            palette: 0,
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 75.0,
            ..MeshSource::new(
                SIDE,
                "ff7/data/battle/dethp_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 100.0,
            ..MeshSource::new(
                CRYSTAL,
                "ff7/data/battle/dethp_2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                GLOW,
                "ff7/data/battle/magic/dethper/light_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&DeSpell {
        points: [None; MAX_RECIPIENTS],
    }),
};

/// Identifies the compiled polygons.
const SHARDS: usize = 0;

/// Identifies the `DETHP_1` side mesh.
const SIDE: usize = 1;

/// Identifies the `DETHP_2` crystal mesh.
const CRYSTAL: usize = 2;

/// Identifies the `LIGHT_1` glow mesh.
const GLOW: usize = 3;

/// Plays DeSpell at each recipient and reveals its result at branch age 44.
///
/// Action bindings must supply at least one result recipient with an
/// attachment, and the battle root must publish a camera.
#[derive(Clone)]
struct DeSpell {
    /// Invocation-owned recipient points saved on each branch's first tick, in Bevy world units.
    points: [Option<Vec3>; MAX_RECIPIENTS],
}

/// Defines the number of recipient points the behavior saves.
const MAX_RECIPIENTS: usize = 16;

/// Starts successive recipient branches six ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(6);

/// Identifies the saved recipient point.
const POINT: usize = 0;

/// Identifies the crystal frame captured on each breakup frame.
const FRAME: usize = 0;

/// Defines the branch age of the first breakup draw.
const BREAKUP_AGE: u32 = 33;

/// Defines the number of breakup draws.
const BREAKUP_TICKS: usize = 21;

/// Defines the branch age that ends the branch after the last breakup draw.
const END: u32 = 54;

/// Lists the side start ages.
const SIDE_STARTS: [u32; 4] = [12, 16, 20, 24];

/// Lists the breakup intensity per breakup age: raw gray 128, then 10 less per age from age 4.
static INTENSITY: [f32; BREAKUP_TICKS] = {
    let mut values = [1.0; BREAKUP_TICKS];
    let mut age = 4;
    while age < BREAKUP_TICKS {
        values[age] = color::modulation(128 - 10 * (age as i32 - 4));
        age += 1;
    }
    values
};

/// Places the compiled polygons at a breakup age.
#[derive(Debug)]
struct Breakup(
    /// Breakup age in battle frames, starting at zero.
    i32,
);

/// Supplies a breakup path per breakup age.
static BREAKUPS: [Breakup; BREAKUP_TICKS] = {
    let mut paths = [const { Breakup(0) }; BREAKUP_TICKS];
    let mut age = 0;
    while age < BREAKUP_TICKS {
        paths[age] = Breakup(age as i32);
        age += 1;
    }
    paths
};

impl FragmentPath for Breakup {
    fn poses(
        &self,
        faces: &[FragmentFace],
        _random: &mut SmallRng,
    ) -> Result<Vec<Vec<FragmentPose>>> {
        let polygons = data::SHARDS.textured;
        // Triangles split into one face each and quads into two.
        let mut owners = Vec::new();
        for (index, polygon) in polygons.iter().enumerate() {
            let halves = match polygon {
                TexturedFace::Triangle { .. } => 1,
                TexturedFace::Quad { .. } => 2,
            };
            owners.extend(iter::repeat_n(index, halves));
        }
        ensure!(
            faces.len() == owners.len(),
            "DeSpell breakup expects the compiled polygons"
        );
        let corner = |index: u16| -> Result<IVec3> {
            let [x, y, z] = data::SHARDS_POSITIONS
                .get(usize::from(index))
                .context("DeSpell vertex is absent")?;
            Ok(IVec3::new(i32::from(*x), i32::from(*y), i32::from(*z)))
        };
        owners
            .iter()
            .map(|owner| {
                let polygon = polygons.get(*owner).context("DeSpell polygon is absent")?;
                let vertices = match polygon {
                    TexturedFace::Triangle { vertices, .. } => &vertices[..],
                    TexturedFace::Quad { vertices, .. } => &vertices[..],
                };
                let [a, b, c, ..] = vertices else {
                    bail!("DeSpell polygon has fewer than three corners");
                };
                let (v0, v1, v2) = (corner(*a)?, corner(*b)?, corner(*c)?);
                let cross = (v1 - v2).as_vec3().cross((v0 - v1).as_vec3());
                // The Q12 normalizer truncates each component.
                let normal = Q12Vec3::from_vec3_trunc(cross.normalize_or_zero()).0;
                let step = Q12Vec3(normal).scale(0x180);
                Ok(vec![FragmentPose {
                    translation: world_float(step * self.0),
                    rotation: Quat::IDENTITY,
                    scale: Vec3::ONE,
                    darkness: 0.0,
                    texture_offset: Vec2::ZERO,
                }])
            })
            .collect()
    }
}

/// Builds a one-frame mesh clip at the saved point that keeps `kept` of the mesh colors.
///
/// The clip continues the previous frame's clip of continuity key `key`.
fn draw(
    key: u16,
    mesh: usize,
    transform: Transform,
    kept: f32,
    motion: Option<MeshMotion>,
) -> EffectOperation {
    EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(mesh),
        anchor: EffectAnchor::saved(POINT),
        animation: MeshAnimation::Samples(
            vec![MeshSample {
                transform,
                display_mix: color::keep(kept),
                ..MeshSample::IDENTITY
            }]
            .into(),
        ),
        motion,
        continuity: Some(ContinuityKey(key)),
        ..MeshRecipe::DEFAULT
    })
}

/// Returns the side's phase, radius offset and draw duration `L` at side age `age`.
fn side_state(index: usize, start: u32, age: u32) -> (i32, i32, u32) {
    let last = 50 - start;
    // Motion starts after the draw at age L - 17, so draw `age` sees the steps of ages L - 17..age.
    let moves = (age + 17).saturating_sub(last) as i32;
    (
        (index as i32) * 0x400 + 0x80 * moves,
        375 + 62 * moves,
        last,
    )
}

impl EffectBehavior for DeSpell {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let camera = context
            .camera
            .context("despell requires the battle camera")?;
        let view = camera.transform()?.rotation;
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let point = context
                .recipient_points
                .get(recipient)
                .and_then(Option::as_ref)
                .context("despell requires each recipient's attachment")?;
            // The extent converts back from Bevy units to the native size.
            let radius = ((point.extent / BATTLE_SCALE) as i32 + 0xe0).min(0x4f2);
            let saved = self
                .points
                .get_mut(recipient)
                .context("despell supports at most 16 recipients")?;
            if age == 0 {
                *saved = Some(point.position);
            }
            let captured = saved.context("despell saves the point on the first tick")?;
            let toward = Vec3::new(camera.eye.x - captured.x, 0.0, camera.eye.z - captured.z);
            // A takes native (0, 0, -1), Bevy +Z, to the horizontal direction toward the eye.
            let turn = toward.try_normalize().map_or(Quat::IDENTITY, |direction| {
                Quat::from_rotation_arc(Vec3::Z, direction)
            });
            // The native offset A * (0, 0, -R) is Bevy A * (0, 0, R).
            let front = turn * Vec3::new(0.0, 0.0, radius as f32 * BATTLE_SCALE);
            let spin = 0x30 * age as i32;
            let crystal = turn * euler_xyz(IVec3::new(0, spin, 0));
            let mut operations = Vec::new();
            if age == 0 {
                operations.push(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(POINT),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                });
                operations.push(EffectOperation::sound(SoundRecipe::at(
                    0x86,
                    EffectAnchor::recipient(PointSelection::Attachment(0)),
                )));
            }
            if age < BREAKUP_AGE {
                let control = 0x80 - 16 * (8 - age as i32).max(0);
                operations.push(draw(
                    0,
                    CRYSTAL,
                    Transform {
                        translation: front,
                        rotation: crystal,
                        scale: Vec3::splat(Q12(0x400).to_f32()),
                    },
                    color::modulation(control),
                    None,
                ));
            } else if age < END {
                let breakup = (age - BREAKUP_AGE) as usize;
                operations.push(EffectOperation::CaptureFrame(FrameRecipe {
                    slot: FrameSlot(FRAME),
                    origin: EffectAnchor::saved(POINT),
                    axes: Vec3::ONE,
                    heading: FrameHeading::Direction(crystal * Vec3::Z),
                    offset: Vec3::ZERO,
                    reach: None,
                    floor: false,
                }));
                let mut shards = FragmentRecipe::new(SHARDS, 1);
                shards.snapshot = FragmentSnapshot::Geometry {
                    anchor: EffectAnchor::frame(FRAME, Vec3::ZERO),
                    offset: crystal.inverse() * front,
                    shape: 0.0,
                };
                shards.scale = Q12(0x400).to_f32();
                shards.motion.path = Some(BREAKUPS.get(breakup).context("breakup age")?);
                shards.release.mode = FragmentFade::Additive(
                    INTENSITY
                        .get(breakup..=breakup)
                        .context("breakup intensity is absent")?,
                );
                operations.push(EffectOperation::Fragments(shards));
            }
            if age <= 51 {
                let control = match age {
                    0..=7 => (8 - age as i32) * 0x200,
                    8..=42 => 0,
                    _ => ((age as i32 - 43) * 0x200).min(0x1000),
                };
                // Camera-facing placement takes its offset in camera axes.
                operations.push(draw(
                    1,
                    GLOW,
                    Transform {
                        translation: view.inverse() * front,
                        scale: Vec3::splat(Q12(0xbda).to_f32()),
                        ..Transform::IDENTITY
                    },
                    color::inverse_level(control),
                    Some(MeshMotion::Camera),
                ));
            }
            for (index, start) in SIDE_STARTS.iter().enumerate() {
                let Some(side_age) = age.checked_sub(*start) else {
                    continue;
                };
                let (phase, offset, last) = side_state(index, *start, side_age);
                if side_age > last {
                    continue;
                }
                let tilt = euler_xyz(IVec3::new(0, 0, phase));
                let mut control = 0x80;
                if side_age < 8 {
                    control -= 16 * (8 - side_age as i32);
                } else if side_age + 8 >= last {
                    control -= 16 * (side_age as i32 - (last as i32 - 8));
                }
                // Native (0, -r, -R) is Bevy (0, r, R).
                let position =
                    turn * tilt * Vec3::new(0.0, offset as f32, radius as f32) * BATTLE_SCALE;
                operations.push(draw(
                    2 + index as u16,
                    SIDE,
                    Transform {
                        translation: position,
                        rotation: turn * tilt,
                        scale: Vec3::splat(Q12(0x435).to_f32()),
                    },
                    color::modulation(control),
                    None,
                ));
            }
            match age {
                31 => operations.push(EffectOperation::ScreenOverlay(OverlayRamp::Rise {
                    updates: NonZeroU8::MIN,
                })),
                32 => operations.push(EffectOperation::ScreenOverlay(OverlayRamp::Reverse {
                    updates: NonZeroU8::new(4).context("overlay duration is zero")?,
                })),
                _ => {}
            }
            let mut branch = context.branch(Some(recipient), 0);
            branch.start_all(operations)?;
            if age == 44 {
                branch.start(EffectOperation::RevealRecipient)?;
            }
        }
        Ok(Flow::until(context.recipients_done(&SPACING, END)?))
    }
}
