//! Defines `MAGIC/FAIGA3`, the grouped Firaga tree and item effect `0x1f`.
//!
//! [`Faiga3`] plays a flash, rising smoke, a red arena tint and an expanding
//! fire dome over a ground disk at the recipients' center. The center lies at
//! the recipients' ground X/Z with native Y forced to `-1792`, which is `1792`
//! native units above the ground. Magic dispatch selects this tree in place of
//! [`super::FIRAGA`] when a cast binds more than one result row; item dispatch
//! plays it for every cast.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0xa9` at the recipients; starts the flash and the red arena tint. |
//! | 2, 6 | Raises the white screen overlay over one frame. |
//! | 3, 7 | Lowers the overlay over two and four frames. |
//! | 3..=34 | Starts three smoke meshes within `2304` native units of the center on each age. |
//! | 32 | Starts the fire dome at the center and the disk on the ground, both for 25 frames. |
//! | 57 | Reveals every result. |
//! | 66 | Returns; the arena tint clears. |
//!
//! # Drawing
//!
//! - The flash and the smoke draw the `LIGHT_1` mesh and the disk draws the
//!   `LIGHT_2` mesh, all additive. Their raw control `c` (Q12) darkens the mesh
//!   colors by `min(c >> 4, 255) / 255`.
//! - The fire dome is compiled geometry ([`data::FIRE`]) with `EXPL_1`
//!   textured faces and vertex-colored faces, all additive. Its control `c`
//!   mixes every face color toward black by `min(c, 0x1000) / 0x1000`.
//! - The flash, the smoke and the dome face the camera; the flash and the
//!   smoke sit `scale >> 3` native units toward the camera along the view Z
//!   axis.
//!
//! # Differences
//!
//! - The smoke positions and sizes use Lifestream's random sequence
//!   (randomness details).

mod data;

use crate::native::world_float;
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::recipe::StageRamp;
use lifestream_fixed::Q12;

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_xyz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, LmdGeometry, LmdSource, MeshSource},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorSlot, ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, FrameHeading,
        FrameRecipe, FrameSlot, MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample,
        OverlayRamp, SoundPlacement, SoundRecipe,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_render::model::ModelDepth;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, num::NonZeroU8};

/// Declares the `LIGHT_1` and `LIGHT_2` meshes, the fire dome and the start entry.
pub(crate) static FAIGA3: EffectScript = EffectScript {
    name: "faiga3",
    assets: &[
        // Descriptor parameters 25 and 50 select the geometry multipliers.
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                LIGHT.0,
                "ff7/data/battle/magic/faiga3/light_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 50.0,
            ..MeshSource::new(
                DISK.0,
                "ff7/data/battle/magic/faiga3/light_2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        // The packed palette row 0x3ff0 >> 6 = 255 lies outside the single
        // palette of EXPL_1, so the faces draw palette row zero.
        EffectAsset::Lmd(LmdSource {
            asset: FIRE,
            mesh: LmdGeometry::Table(&data::FIRE),
            uv_size: None,
            held_quads: 0,
            texture: Some("ff7/data/battle/expl_1.tex"),
            shape: None,
            scale: 1.0,
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
            palette: 0,
        }),
    ],
    entries: &EffectScriptEntry::start(&Faiga3),
};

/// Plays the flash, smoke, fire dome and disk at the recipients' center and reveals every result on age 57.
#[derive(Clone, Copy)]
struct Faiga3;

/// Defines the `LIGHT_1` mesh of the flash and the smoke.
const LIGHT: MeshAssetId = MeshAssetId(0);

/// Defines the `LIGHT_2` disk mesh.
const DISK: MeshAssetId = MeshAssetId(1);

/// Defines the fire dome mesh.
const FIRE: MeshAssetId = MeshAssetId(2);

/// Defines the recipient branch that owns the saved placements.
const RECIPIENT: usize = 0;

/// Defines the slot of the recipients' ground center.
const GROUND: usize = 0;

/// Defines the frame slot whose origin is the raised center with world-aligned axes.
const CENTER: usize = 0;

/// Defines the native height of the center above the ground: native Y `-1792`.
const HEIGHT: i32 = 1792;

/// Defines the native effect size that scales the dome, the disk and the smoke.
const SIZE: i32 = 0x600;

/// Defines the first and last ages that start three smoke meshes.
const SMOKE_AGES: (u32, u32) = (3, 34);

/// Defines the age that starts the fire dome and the disk.
const FIRE_AGE: u32 = 32;

/// Defines the display duration of the fire dome and the disk in battle frames: they draw ages 0..=24.
const FIRE_TICKS: i32 = 25;

/// Defines the age that reveals the results.
const REVEAL_AGE: u32 = 57;

/// Defines the return age.
const RETURN_AGE: u32 = 66;

/// Raises the tint to Q12 `0xe00` in eight frames, holds and lowers it from age 58 by `0x255` per frame.
const TINT_RAMP: StageRamp = StageRamp {
    delay: 0,
    rise_step: 0x1c0 << 16,
    rise_frames: 8,
    hold: 0xe00,
    fall_age: 58,
    fall_from: 0xe00 << 16,
    fall_step: 0x255 << 16,
};

/// Builds a camera-facing `LIGHT_1` clip at `offset` from the center with the
/// Q12 scales and raw controls of its ages.
///
/// Each age sits `scale >> 3` native units toward the camera along the view Z
/// axis, which is camera-local Bevy +Z.
fn light(offset: Vec3, ages: impl Iterator<Item = (i32, i32)>) -> EffectOperation {
    let samples = ages
        .map(|(scale, control)| MeshSample {
            transform: Transform {
                translation: Vec3::Z * (scale >> 3) as f32 * BATTLE_SCALE,
                scale: Vec3::splat(Q12(scale).to_f32()),
                ..Transform::IDENTITY
            },
            display_mix: color::keep(color::inverse_level(control)),
            ..MeshSample::IDENTITY
        })
        .collect::<Vec<_>>();
    EffectOperation::Mesh(MeshRecipe {
        mesh: LIGHT,
        anchor: EffectAnchor::frame(CENTER, offset),
        animation: MeshAnimation::Samples(samples.into()),
        motion: Some(MeshMotion::Camera),
        ..MeshRecipe::DEFAULT
    })
}

impl Faiga3 {
    /// Builds the flash at the center for ages 0..=12.
    ///
    /// The Q12 scale starts at `0x2abd` and falls by `0x2abd >> 3` after each
    /// age, except that it resets to `0x2abd` after age 4 draws. The control is zero.
    fn flash() -> EffectOperation {
        const START: i32 = 0x2abd;
        let step = START >> 3;
        light(
            Vec3::ZERO,
            (0..13).map(|age| {
                let drops = if age <= 4 { age } else { age - 5 };
                (START - drops * step, 0)
            }),
        )
    }

    /// Builds a smoke mesh for ages 0..=5 with size seed `seed` near the center.
    ///
    /// Each native axis adds `random % 4608 - 2304`, where `2304 = 0x600 * 3 / 2`.
    /// The Q12 scale starts at `((seed + 0x800 + (random & 0xfff)) * trunc(0x600 * 4096 / 2000)) >> 12`
    /// and falls by a sixth of that value after each age. The control is `age * 0x2aa`.
    fn smoke(context: &mut EffectContext, seed: i32) -> EffectOperation {
        let random = &mut context.random;
        let reach = SIZE + SIZE / 2;
        let offset = IVec3::new(
            random.random_range(-reach..reach),
            random.random_range(-reach..reach),
            random.random_range(-reach..reach),
        );
        let factor = Q12::ratio(SIZE, 2000).0;
        let start = Q12(seed + 0x800 + random.random_range(0..0x1000)).mul(factor);
        let step = start / 6;
        light(
            world_float(offset),
            (0..6).map(|age| (start - age * step, age * 0x2aa)),
        )
    }

    /// Builds the camera-facing fire dome at the center for ages 0..=24.
    ///
    /// The Q12 scale starts at zero and grows by a step that starts at
    /// `trunc(0x600 * 4096 / 2600) = 2419` and loses an eighth (arithmetic
    /// shift) after each age. The control is zero through age 11, then
    /// `(age - 12) * 0x155`.
    fn dome() -> EffectOperation {
        let mut scale = 0;
        let mut step = Q12::ratio(SIZE, 2600).0;
        let samples = (0..FIRE_TICKS)
            .map(|age| {
                let control = if age < 12 { 0 } else { (age - 12) * 0x155 };
                let sample = MeshSample {
                    transform: Transform::from_scale(Vec3::splat(Q12(scale).to_f32())),
                    display_mix: Vec4::new(0.0, 0.0, 0.0, Q12(control.min(0x1000)).to_f32()),
                    ..MeshSample::IDENTITY
                };
                scale += step;
                step -= step >> 3;
                sample
            })
            .collect::<Vec<_>>();
        EffectOperation::Mesh(MeshRecipe {
            mesh: FIRE,
            anchor: EffectAnchor::frame(CENTER, Vec3::ZERO),
            animation: MeshAnimation::Samples(samples.into()),
            motion: Some(MeshMotion::Camera),
            ..MeshRecipe::DEFAULT
        })
    }

    /// Builds the disk on the ground below the center for ages 0..=24.
    ///
    /// The disk turns by the native X angle `-0x400` (a quarter turn). Its
    /// uniform Q12 scale is `age * trunc(0x600 * 4096 / 2900) = age * 2169`,
    /// kept in a signed 16-bit value: from age 16 the value wraps negative and
    /// the disk draws mirrored through its center at a smaller size. The
    /// control is `0x1000 - age * 0x255` through age 5, `0x200` through age 11,
    /// then `(age - 12) * 0x12a`.
    fn disk() -> EffectOperation {
        let step = Q12::ratio(SIZE, 2900).0;
        let rotation = euler_xyz(IVec3::new(-0x400, 0, 0));
        let samples = (0..FIRE_TICKS)
            .map(|age| {
                let scale = (age * step) as i16;
                let control = match age {
                    0..6 => 0x1000 - age * 0x255,
                    6..12 => 0x200,
                    _ => (age - 12) * 0x12a,
                };
                MeshSample {
                    transform: Transform {
                        translation: Vec3::ZERO,
                        rotation,
                        scale: Vec3::splat(Q12(i32::from(scale)).to_f32()),
                    },
                    display_mix: color::keep(color::inverse_level(control)),
                    ..MeshSample::IDENTITY
                }
            })
            .collect::<Vec<_>>();
        EffectOperation::Mesh(MeshRecipe {
            mesh: DISK,
            anchor: EffectAnchor::saved(GROUND),
            animation: MeshAnimation::Samples(samples.into()),
            ..MeshRecipe::DEFAULT
        })
    }
}

impl EffectBehavior for Faiga3 {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut operations = Vec::new();
        if age == 0 {
            operations.push(EffectOperation::sound(SoundRecipe {
                sound: 0xa9,
                placement: SoundPlacement::Recipients,
            }));
            operations.push(EffectOperation::CaptureAnchor {
                slot: AnchorSlot(GROUND),
                anchor: EffectAnchor::INVOCATION.ground(),
            });
            // A frame that faces world +Z keeps world axes, so frame-local
            // offsets of later births are world offsets from the center.
            operations.push(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(CENTER),
                origin: EffectAnchor::INVOCATION.ground(),
                axes: Vec3::ONE,
                heading: FrameHeading::Direction(Vec3::Z),
                offset: world_float(IVec3::new(0, -HEIGHT, 0)),
                reach: None,
                floor: false,
            }));
            operations.push(Self::flash());
            // The stage color (32, 0, 0) holds while the fade weight changes.
            operations.push(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(TINT_RAMP.weights(RETURN_AGE)),
                    color: Vec3::new(color::flat(32), 0.0, 0.0),
                },
                target: ArenaTarget::Modulate,
            });
        }
        match age {
            2 | 6 => operations.push(EffectOperation::ScreenOverlay(OverlayRamp::Rise {
                updates: NonZeroU8::MIN,
            })),
            3 => operations.push(EffectOperation::ScreenOverlay(OverlayRamp::Reverse {
                updates: NonZeroU8::new(2).context("overlay duration is zero")?,
            })),
            7 => operations.push(EffectOperation::ScreenOverlay(OverlayRamp::Reverse {
                updates: NonZeroU8::new(4).context("overlay duration is zero")?,
            })),
            _ => {}
        }
        if (SMOKE_AGES.0..=SMOKE_AGES.1).contains(&age) {
            // The size seed rises by 0x80 after each emission age.
            let seed = (age - SMOKE_AGES.0) as i32 * 0x80;
            for _ in 0..3 {
                operations.push(Self::smoke(context, seed));
            }
        }
        if age == FIRE_AGE {
            operations.push(Self::dome());
            operations.push(Self::disk());
        }
        let mut branch = context.branch(Some(RECIPIENT), 0);
        branch.start_all(operations)?;
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= RETURN_AGE))
    }
}
