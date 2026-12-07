//! Defines DeBarrier, whose flash and compiled triangle disk break apart in front of each recipient.
//!
//! [`DeBarrier`] runs a branch per result recipient, starting three ticks
//! apart. A branch captures a frame at the recipient's first attachment with
//! the recipient's facing; both parts sit on the facing axis in front of the
//! recipient.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Captures the frame; plays sound `0x7f` at the recipient; starts the flash and the triangle disk. |
//! | 0..=3 | Draws the `LIGHT_1` flash facing the camera at half, full, full and half scale. |
//! | 1 | Raises the white screen overlay over one battle frame. |
//! | 2 | Lowers the white screen overlay over one battle frame. |
//! | 0..=30 | Draws the 64 compiled triangles as they break apart. |
//! | 22 | Reveals the recipient's result. |
//! | 31 | Ends the branch. |
//!
//! # Sizes
//!
//! With native size `s`, `R = min(s + 0xe0, 0x76c)` and `C = min(R, 0x4f2)`.
//! The disk sits at native radius `R` with Q12 scale `trunc(C * 0x1000 / 500)`;
//! the flash sits at radius `R + 250` with Q12 scale `trunc(C * 0x1000 / 375)`.
//!
//! # Triangles
//!
//! Each triangle has a native centroid `c` (each sum truncated by 3) and
//! `n = trunc(c.z * c.z / 25000)`. It draws from the disk age after
//! `10 - n`, for 18 draws. A draw places the triangle at its centroid moved by
//! the native Z offset before the draw. The draw then advances the Euler X and
//! Z angles, the Z offset and the triangle age, and turns the triangle by the
//! new angles (`Rx * Rz`, Z first). The random 15-bit value `r` gives the
//! steps:
//!
//! | Step | Value |
//! | --- | --- |
//! | Euler X | `(r & 7) * 12`, positive when `r & 0x800` |
//! | Euler Z | `((r >> 3) & 7) * 12`, positive when `r & 0x4080` |
//! | Z offset | `(n + 8) * ((r & 3) + 8)` |
//!
//! The source colors mix toward black by the Q12 weight of the new triangle
//! age in `[0x800, 0x400, 0, .., 0, 0x200, 0x200, 0x400, .., 0x1000]`.
//!
//! # Packed color
//!
//! The flash inverse control `0` keeps all source colors, so the
//! [packed color](crate#packed-color) has no effect on it.

mod data;

use crate::native::word;
use crate::random::rand15;
use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::{
    asset::{EffectAsset, LmdGeometry, LmdSource, MeshSource},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        EffectAnchor, EffectOperation, FragmentFace, FragmentFade, FragmentPath, FragmentPose,
        FragmentRecipe, FragmentSnapshot, FrameHeading, FrameRecipe, FrameSlot, MeshAnimation,
        MeshAssetId, MeshMotion, MeshRecipe, MeshSample, OverlayRamp, PointSelection, SoundRecipe,
    },
    schema::{EffectScript, EffectScriptEntry},
    table::ColoredFace,
    BATTLE_SCALE,
};
use lifestream_render::model::ModelDepth;

use anyhow::{bail, ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use rand::rngs::SmallRng;
use std::num::NonZeroU8;

/// Declares the compiled triangle disk and the `LIGHT_1` flash.
///
/// The triangles draw as blended Gouraud packets with group flags `0x20`,
/// which select additive blending. The flash uses descriptor flags `0xb1`,
/// which select additive blending, with native geometry multiplier 25.
pub(crate) static DEBARRIER: EffectScript = EffectScript {
    name: "debaria",
    assets: &[
        EffectAsset::Lmd(LmdSource {
            asset: MeshAssetId(DISK),
            mesh: LmdGeometry::Table(&data::SHARDS),
            uv_size: None,
            held_quads: 0,
            texture: None,
            shape: None,
            scale: 1.0,
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
            palette: 0,
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                FLASH,
                "ff7/data/battle/magic/debaria/light_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&DeBarrier),
};

/// Identifies the compiled triangle disk.
const DISK: usize = 0;

/// Identifies the `LIGHT_1` flash mesh.
const FLASH: usize = 1;

/// Plays DeBarrier at each recipient and reveals its result at branch age 22.
///
/// Action bindings must supply at least one result recipient with an attachment.
#[derive(Clone, Copy)]
struct DeBarrier;

/// Starts successive recipient branches three ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(3);

/// Identifies the recipient frame.
const FRAME: usize = 0;

/// Defines the number of disk draws.
const DISK_TICKS: u16 = 31;

/// Defines the branch age that reveals the recipient's result.
const REVEAL: u32 = 22;

/// Lists the Q12 weights toward black by triangle age.
const DARKEN: [i32; 19] = [
    0x800, 0x400, 0, 0, 0, 0, 0, 0, 0, 0, 0x200, 0x200, 0x400, 0x600, 0x800, 0xa00, 0xc00, 0xe00,
    0x1000,
];

/// Breaks the compiled triangles apart.
#[derive(Debug)]
struct Breakup;

/// Supplies the breakup path.
static BREAKUP: Breakup = Breakup;

impl FragmentPath for Breakup {
    fn poses(
        &self,
        faces: &[FragmentFace],
        random: &mut SmallRng,
    ) -> Result<Vec<Vec<FragmentPose>>> {
        ensure!(
            faces.len() == data::SHARDS.colored.len(),
            "DeBarrier disk expects the compiled triangles"
        );
        let depth = |index: u16| -> Result<i32> {
            let [_, _, z] = data::SHARDS_POSITIONS
                .get(usize::from(index))
                .context("DeBarrier vertex is absent")?;
            Ok(i32::from(*z))
        };
        let hidden = FragmentPose {
            translation: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            scale: Vec3::ZERO,
            darkness: 0.0,
            texture_offset: Vec2::ZERO,
        };
        let mut poses = Vec::with_capacity(faces.len());
        for face in data::SHARDS.colored {
            let ColoredFace::Triangle { vertices, .. } = face else {
                bail!("DeBarrier faces are triangles");
            };
            let [a, b, c] = *vertices;
            let centroid = (depth(a)? + depth(b)? + depth(c)?) / 3;
            let near = word(centroid * centroid / 25000);
            let threshold = 10 - near;
            let r = rand15(random);
            let step_x = (r & 7) * 12 * if r & 0x800 != 0 { 1 } else { -1 };
            let step_z = ((r >> 3) & 7) * 12 * if r & 0x4080 != 0 { 1 } else { -1 };
            let step_offset = (near + 8) * ((r & 3) + 8);
            let (mut x, mut z, mut offset, mut age) = (0, 0, 0, 0usize);
            let mut face_poses = Vec::with_capacity(usize::from(DISK_TICKS));
            for disk_age in 0..i32::from(DISK_TICKS) {
                if age >= 18 || threshold >= disk_age {
                    face_poses.push(hidden.clone());
                    continue;
                }
                // Native Z converts to Bevy -Z at the battle scale.
                let translation = Vec3::new(0.0, 0.0, -(offset as f32) * BATTLE_SCALE);
                x = word(x + step_x);
                z = word(z + step_z);
                offset = word(offset + step_offset);
                age += 1;
                // Native Rx(x) * Rz(z) converts to Bevy Rx(x) * Rz(-z).
                let rotation = Quat::from_rotation_x(Angle(x).radians())
                    * Quat::from_rotation_z(-Angle(z).radians());
                let weight = DARKEN.get(age).copied().unwrap_or(0x1000);
                face_poses.push(FragmentPose {
                    translation,
                    rotation,
                    scale: Vec3::ONE,
                    darkness: Q12(weight).to_f32().min(1.0),
                    texture_offset: Vec2::ZERO,
                });
            }
            poses.push(face_poses);
        }
        Ok(poses)
    }
}

impl EffectBehavior for DeBarrier {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            // The extent converts back from Bevy units to the native size.
            let radius = context
                .recipient_points
                .get(recipient)
                .and_then(Option::as_ref)
                .map(|point| ((point.extent / BATTLE_SCALE) as i32 + 0xe0).min(0x76c))
                .context("debarrier requires each recipient's attachment")?;
            let capped = radius.min(0x4f2);
            let mut operations = Vec::new();
            match age {
                0 => {
                    operations.push(EffectOperation::CaptureFrame(FrameRecipe {
                        slot: FrameSlot(FRAME),
                        origin: EffectAnchor::recipient(PointSelection::Attachment(0)),
                        axes: Vec3::ONE,
                        heading: FrameHeading::Facing,
                        offset: Vec3::ZERO,
                        reach: None,
                        floor: false,
                    }));
                    operations.push(EffectOperation::sound(SoundRecipe::at(
                        0x7f,
                        EffectAnchor::frame(FRAME, Vec3::ZERO),
                    )));
                    // The native offset Ry(yaw) * (0, 0, -r) is the frame-local Bevy offset (0, 0, r).
                    let flash = Q12::ratio(capped, 375).0;
                    operations.push(EffectOperation::Mesh(MeshRecipe {
                        mesh: MeshAssetId(FLASH),
                        anchor: EffectAnchor::frame(
                            FRAME,
                            Vec3::new(0.0, 0.0, (radius + 250) as f32 * BATTLE_SCALE),
                        ),
                        animation: MeshAnimation::Samples(
                            [flash >> 1, flash, flash, flash >> 1]
                                .map(|scale| MeshSample::scaled(Q12(scale).to_f32()))
                                .to_vec()
                                .into(),
                        ),
                        motion: Some(MeshMotion::Camera),
                        ..MeshRecipe::DEFAULT
                    }));
                    let mut disk = FragmentRecipe::new(DISK, DISK_TICKS);
                    disk.snapshot = FragmentSnapshot::Geometry {
                        anchor: EffectAnchor::frame(FRAME, Vec3::ZERO),
                        offset: Vec3::new(0.0, 0.0, radius as f32 * BATTLE_SCALE),
                        shape: 0.0,
                    };
                    disk.scale = Q12::ratio(capped, 500).to_f32();
                    disk.motion.path = Some(&BREAKUP);
                    disk.release.mode = FragmentFade::Constant;
                    operations.push(EffectOperation::Fragments(disk));
                }
                1 => operations.push(EffectOperation::ScreenOverlay(OverlayRamp::Rise {
                    updates: NonZeroU8::MIN,
                })),
                2 => operations.push(EffectOperation::ScreenOverlay(OverlayRamp::Reverse {
                    updates: NonZeroU8::MIN,
                })),
                _ => {}
            }
            let mut branch = context.branch(Some(recipient), 0);
            branch.start_all(operations)?;
            if age == REVEAL {
                branch.start(EffectOperation::RevealRecipient)?;
            }
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, u32::from(DISK_TICKS))?,
        ))
    }
}
