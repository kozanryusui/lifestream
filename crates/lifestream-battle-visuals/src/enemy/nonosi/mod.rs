//! Defines NONOSI, spinning letter meshes from the acting enemy that burst into red debris, with sparks and a ring at each recipient.
//!
//! Bad Mouth and Gimme play [`NONOSI`](crate::enemy::nonosi::NONOSI) (enemy effect `0x0a`).
//! [`Nonosi`] runs a branch for each result recipient, starting four ticks apart. The branches
//! share a stop latch and the debris displacement bank, as the original does.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x121` at attacker selector 8 and rolls the debris velocities. |
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Saves attacker selector 8 and the recipient's selector 0 point. |
//! | 0, 3, 6, 9, 12 | Starts `MOZI1..5` (variant `v = age / 3`) and a `HASSYA1` sprite near the saved attacker point. |
//! | 41..=47 | Starts two `JO_C04` sprites near the recipient's current selector 0 point. |
//! | 50 | Starts the `WA` ring at the saved recipient point and reveals the result. |
//! | 80 | Ends the branch. |
//!
//! # Letters
//!
//! A letter keeps a base point that starts at the saved attacker point. At
//! letter age `a` it draws at the base plus native `(sin(256 * a) * r >>
//! 12, 0, cos(256 * a) * r >> 12)`, turned by native Euler `(p, 256 * a,
//! 0)` at uniform Q12 scale `s`. After the draws on ages 0..=19 the base moves
//! by the native difference to the recipient divided by 20 (truncated per
//! axis), `s` grows by 192 from `0x400`, `p` grows by 190 from zero and `r`
//! becomes `sin(60 * a) * 1000 >> 12`. After the draws on ages 20..=40 `r`
//! falls by 30.
//!
//! The first branch's `MOZI5` letter, at its age 40, starts the debris and
//! sets the stop latch. Every letter ends after the draw that sees the latch.
//! Letters that run before that letter on the latch tick draw once more. The
//! latch therefore also ends the letters of later branches, which start no
//! debris.
//!
//! # Debris
//!
//! The debris draws the executable mesh [`data::DEBRIS`] additively at uniform
//! scale 3, at the `MOZI5` base point lowered by native 200, for 20 ticks.
//! Each face turns about its centroid by native X angle `512 * a` and moves by
//! its record of the displacement bank. The effect start sets every record to
//! zero with native velocity `(0, -200 + 2 * n, 0)` for `n` in `0..50`, turned
//! by native Euler `(x, 0, z)` for `x, z` in `[-400, 399]`. After each draw a
//! record adds its velocity, its Y velocity gains 20 and a positive Y
//! displacement clamps to zero and reverses the Y velocity. The face colors
//! mix toward black by `min(200 * a / 4096, 1)`.
//!
//! # Other parts
//!
//! | Part | Placement | Q12 scale | Image |
//! | --- | --- | --- | --- |
//! | `HASSYA1` | native offsets in `[-200, 199]`, rising 20 native units per tick | `0x1800` | 8 groups, palette row 0 (`0x7808 >> 6 = 480`) |
//! | `JO_C04` | native offsets in `[-500, 499]` | `0x1000` | 6 groups of stage page `seffect3`, palette row 20 (`0x7d07 >> 6 = 500`) |
//! | `WA` | saved recipient point | `1600 * a` for `a` in `0..20` | kept color `2 * (128 - 6 * a)` of 255, 255 at age 0 |
//!
//! The `MOZI` meshes use the descriptor multiplier 25 and the loaded material.
//! `WA` uses the multiplier 60 and draws additively.
//!
//! # Differences
//!
//! - The `JO_C04` sprites read the recipient model point through the selector
//!   byte of the battle's current result actor. The definition uses the
//!   recipient's own selector 0. Category: shared-buffer side effects.
//! - Tasks run in registration order. The original runs them in pool slot
//!   order, which depends on the slots that other tasks leave free.

mod data;

use crate::native::{native, world_vec};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{
        EffectAsset, LmdGeometry, LmdSource, MeshSource, SpriteFrames, SpriteSource, SpriteTextures,
    },
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorSlot, EffectAnchor, EffectOperation, FragmentFace, FragmentFade, FragmentPath,
        FragmentPose, FragmentRecipe, FragmentSnapshot, FragmentSource, FragmentSources,
        MeshAnimation, MeshAssetId, MeshRecipe, MeshSample, ParticleDistribution,
        ParticleIntegrator, ParticleRecipe, PointSelection, SoundRecipe, SpriteAssetId,
        SpriteChoice, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};
use lifestream_render::model::ModelDepth;

use anyhow::{bail, ensure, Result};
use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};
use std::sync::Arc;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F32Trunc;

/// Declares NONOSI's meshes, sprite banks and its dispatch entry.
pub(crate) static NONOSI: EffectScript = EffectScript {
    name: "nonosi",
    assets: &[
        letter(0, "ff7/data/battle/mozi1.rsd"),
        letter(1, "ff7/data/battle/mozi2.rsd"),
        letter(2, "ff7/data/battle/mozi3.rsd"),
        letter(3, "ff7/data/battle/mozi4.rsd"),
        letter(4, "ff7/data/battle/mozi5.rsd"),
        // Descriptor flags 0x00b1 draw additively.
        EffectAsset::Mesh(MeshSource {
            scale: 60.0,
            // `WA.TIM` sits in the battle directory.
            texture_directory: Some("ff7/data/battle"),
            ..MeshSource::new(
                RING.0,
                "ff7/data/battle/special/nonosi/wa.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Lmd(LmdSource {
            asset: DEBRIS,
            mesh: LmdGeometry::Table(&data::DEBRIS),
            uv_size: None,
            held_quads: 0,
            texture: None,
            shape: None,
            scale: 1.0,
            // The debris packets route through the additive stream.
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
            palette: 0,
        }),
        EffectAsset::Sprite(SpriteSource::new(
            LAUNCH.0,
            "ff7/data/battle/special/nonosi/hassya1.s",
            SpriteTextures::Single("ff7/data/battle/hassya1.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource {
            palette: SPARK_PALETTE,
            ..SpriteSource::new(
                SPARK.0,
                "ff7/data/battle/special/nonosi/jo_c04.s",
                SpriteTextures::Single("ff7/data/battle/seffect3.tex"),
                SpriteFrames::Range { start: 0, end: 6 },
                EffectBlend::Additive,
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Declares a `MOZI` letter mesh with the descriptor multiplier 25.
///
/// Descriptor flags `0x00b4` draw the mesh opaque.
const fn letter(asset: usize, descriptor: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        ..MeshSource::new(asset, descriptor, MeshBlend::Fixed(EffectBlend::Opaque))
    })
}

/// Selects the `WA` ring mesh.
const RING: MeshAssetId = MeshAssetId(5);
/// Selects the debris table mesh.
const DEBRIS: MeshAssetId = MeshAssetId(6);
/// Selects the `HASSYA1` bank.
const LAUNCH: SpriteAssetId = SpriteAssetId(0);
/// Selects the `JO_C04` bank.
const SPARK: SpriteAssetId = SpriteAssetId(1);
/// Selects the `JO_C04` palette row of `seffect3`.
const SPARK_PALETTE: u8 = 20;

/// Identifies a branch's saved attacker point.
const SOURCE: usize = 0;
/// Identifies a branch's saved recipient point.
const TARGET: usize = 1;

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);
/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 80;
/// Defines the invocation tick on which the first branch's `MOZI5` sets the latch: birth 12 plus age 40.
const LATCH_TICK: u32 = 52;
/// Defines the debris lifetime in ticks.
const DEBRIS_TICKS: u16 = 20;
/// Defines the number of debris faces, one displacement record each.
const FACES: usize = 116;
/// Defines the `WA` lifetime in ticks.
const RING_TICKS: i32 = 20;

/// Plays the letters, debris, sprites and rings.
#[derive(Clone)]
struct Nonosi {
    /// Native debris displacements, break age major, computed at the effect start.
    debris: Option<Arc<[Vec3]>>,
    /// Native step of the first branch's `MOZI5` letter, saved at its birth.
    pending: Option<IVec3>,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Nonosi = Nonosi {
    debris: None,
    pending: None,
};

/// Returns the native displacements of every debris face for each debris age.
///
/// The velocities roll in the original's order: magnitude, X angle, Z angle.
fn debris_bank(context: &mut EffectContext) -> Arc<[Vec3]> {
    let mut velocities: Vec<IVec3> = (0..FACES)
        .map(|_| {
            let magnitude = -200 + 2 * context.random.random_range(0..50);
            let x = context.random.random_range(-400..400);
            let z = context.random.random_range(-400..400);
            // Native (0, m, 0) is Bevy (0, -m, 0); the turned vector converts back with (x, -y, -z).
            let turned = euler_yxz(IVec3::new(x, 0, z)) * Vec3::new(0.0, -magnitude as f32, 0.0);
            IVec3::new(turned.x as i32, -turned.y as i32, -turned.z as i32)
        })
        .collect();
    let mut displacements = vec![IVec3::ZERO; FACES];
    let mut bank = Vec::with_capacity(FACES * usize::from(DEBRIS_TICKS));
    for _ in 0..DEBRIS_TICKS {
        bank.extend(displacements.iter().map(|value| value.as_vec3()));
        for (displacement, velocity) in displacements.iter_mut().zip(velocities.iter_mut()) {
            *displacement += *velocity;
            velocity.y += 20;
            if displacement.y > 0 {
                displacement.y = 0;
                velocity.y = -velocity.y;
            }
        }
    }
    Arc::from(bank)
}

/// Returns the number of draws of a letter born on invocation tick `birth`.
///
/// Letters born before the first branch's `MOZI5` run before it on the latch
/// tick and draw once more; the others end on the latch tick, or on their
/// birth tick when they start after it.
fn letter_draws(birth: u32) -> u32 {
    let last = if birth < 12 {
        LATCH_TICK + 1
    } else {
        LATCH_TICK.max(birth)
    };
    last - birth + 1
}

/// Builds a letter of variant `variant` with `draws` draws that moves by the native step `step`.
fn letter_mesh(variant: usize, draws: u32, step: IVec3) -> EffectOperation {
    let mut base = IVec3::ZERO;
    let mut scale = 0x400;
    let mut pitch = 0;
    let mut radius = 0;
    let samples: Vec<MeshSample> = (0..draws as i32)
        .map(|age| {
            let angle = 256 * age;
            let offset = Vec3::new(
                (base.x + TRIG.sin(Angle(angle)).mul(radius)) as f32,
                base.y as f32,
                (base.z + TRIG.cos(Angle(angle)).mul(radius)) as f32,
            );
            let sample = MeshSample {
                transform: Transform {
                    translation: world_vec(offset),
                    rotation: euler_yxz(IVec3::new(pitch, angle, 0)),
                    scale: Vec3::splat(Q12(scale).to_f32()),
                },
                ..MeshSample::IDENTITY
            };
            if age < 20 {
                base += step;
                scale += 192;
                radius = TRIG.sin(Angle(age * 60)).mul(1000);
                pitch += 190;
            } else {
                radius -= 30;
            }
            sample
        })
        .collect();
    EffectOperation::Mesh(MeshRecipe {
        anchor: EffectAnchor::saved(SOURCE).unshifted(),
        mesh: MeshAssetId(variant),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds the `WA` ring at the saved recipient point.
fn ring() -> EffectOperation {
    let samples: Vec<MeshSample> = (0..RING_TICKS)
        .map(|age| MeshSample {
            transform: Transform::from_scale(Vec3::splat(Q12(1600 * age).to_f32())),
            display_mix: color::keep(color::modulation(128 - 6 * age)),
            ..MeshSample::IDENTITY
        })
        .collect();
    EffectOperation::Mesh(MeshRecipe {
        anchor: EffectAnchor::saved(TARGET).unshifted(),
        mesh: RING,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds the debris at Bevy offset `offset` from the saved attacker point.
fn debris(bank: Arc<[Vec3]>, offset: Vec3) -> EffectOperation {
    let mut split = FragmentRecipe::new(DEBRIS.0, DEBRIS_TICKS);
    split.snapshot = FragmentSnapshot::Geometry {
        anchor: EffectAnchor::saved(SOURCE).unshifted(),
        offset,
        shape: 0.0,
    };
    split.scale = 3.0;
    split.motion.path = Some(&BURST);
    split.sources = Some(FragmentSources::Values(bank));
    split.release.mode = FragmentFade::Constant;
    EffectOperation::Fragments(split)
}

/// Moves the debris faces by the displacement bank.
#[derive(Debug)]
struct Burst;

/// Supplies the debris path.
static BURST: Burst = Burst;

impl FragmentPath for Burst {
    fn poses(
        &self,
        _faces: &[FragmentFace],
        _random: &mut SmallRng,
    ) -> Result<Vec<Vec<FragmentPose>>> {
        bail!("NONOSI debris requires the displacement bank")
    }

    fn poses_from(
        &self,
        faces: &[FragmentFace],
        sources: &[FragmentSource],
        _random: &mut SmallRng,
    ) -> Result<Vec<Vec<FragmentPose>>> {
        ensure!(faces.len() == FACES, "NONOSI debris expects 116 faces");
        ensure!(
            sources.len() == FACES * usize::from(DEBRIS_TICKS),
            "NONOSI debris expects a displacement for each face and age"
        );
        let mut poses = (0..FACES)
            .map(|_| Vec::with_capacity(usize::from(DEBRIS_TICKS)))
            .collect::<Vec<_>>();
        for (age, displacements) in sources.chunks(FACES).enumerate() {
            for (face, displacement) in poses.iter_mut().zip(displacements) {
                face.push(FragmentPose {
                    translation: world_vec(displacement.position),
                    // Native X turns keep their sign in Bevy axes, because (x, -y, -z) is a half turn about X.
                    rotation: Quat::from_rotation_x((512 * age) as f32 * Angle::RADIANS_PER_UNIT),
                    scale: Vec3::ONE,
                    // The colors mix toward the black tint by min(200 * age / 4096, 1).
                    darkness: Q12((200 * age) as i32).to_f32().min(1.0),
                    texture_offset: Vec2::ZERO,
                });
            }
        }
        Ok(poses)
    }
}

/// Builds the `HASSYA1` launch sprite near the saved attacker point.
fn launch(context: &mut EffectContext) -> EffectOperation {
    let mut offset = || context.random.random_range(-200..200) as f32;
    let start = world_vec(Vec3::new(offset(), offset(), offset()));
    // Native Y falls by 20 per tick, which is Bevy +0.2.
    let path: Vec<Vec3> = (0..8)
        .map(|age| start + Vec3::Y * 0.2 * age as f32)
        .collect();
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::saved(SOURCE).unshifted(),
            assets: SpriteChoice::Fixed(LAUNCH),
            // Native Q12 scale 0x1800 is 1.5.
            scale: SpriteScale::uniform(1.5),
            ..SpriteRecipe::DEFAULT
        },
        count: 1,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: start },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::Path(Arc::from(path)),
        ..ParticleRecipe::DEFAULT
    })
}

/// Builds two `JO_C04` sprites near the recipient's current selector 0 point.
fn sparks() -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::recipient(PointSelection::Attachment(0)).unshifted(),
            assets: SpriteChoice::Fixed(SPARK),
            palettes: SpriteChoice::Fixed(SPARK_PALETTE),
            ..SpriteRecipe::DEFAULT
        },
        count: 2,
        distribution: ParticleDistribution::Independent {
            // Native offsets [-500, 499] per axis become world units at 0.01, with Y and Z negated.
            position: VectorSpread::BoxRange {
                min: Vec3::new(-5.0, -4.99, -4.99),
                max: Vec3::new(4.99, 5.0, 5.0),
            },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    })
}

impl EffectBehavior for Nonosi {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let now = context.age;
        if now == 0 {
            self.debris = Some(debris_bank(context));
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe::at(
                    0x121,
                    EffectAnchor::source(PointSelection::Attachment(8)),
                )))?;
        }
        let source = context
            .source
            .as_ref()
            .and_then(|source| source.attachments.get(8).cloned().flatten());
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let mut operations = Vec::new();
            if age == 0 {
                operations.push(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(SOURCE),
                    anchor: EffectAnchor::source(PointSelection::Attachment(8)),
                });
                operations.push(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(TARGET),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                });
            }
            if age % 3 == 0 && age <= 12 {
                let target = context
                    .recipient_points
                    .get(recipient)
                    .and_then(|point| point.as_ref())
                    .map(|point| point.position);
                let step = source
                    .zip(target)
                    .map(|(source, target)| (native(target) - native(source)) / 20)
                    .unwrap_or(IVec3::ZERO);
                let variant = (age / 3) as usize;
                operations.push(letter_mesh(variant, letter_draws(now), step));
                operations.push(launch(context));
                if recipient == 0 && variant == 4 {
                    self.pending = Some(step);
                }
            }
            if (41..48).contains(&age) {
                operations.push(sparks());
            }
            if age == 50 {
                operations.push(ring());
                operations.push(EffectOperation::RevealRecipient);
            }
            if recipient == 0 && now == LATCH_TICK {
                if let (Some(bank), Some(step)) = (self.debris.clone(), self.pending) {
                    // The base holds after 20 steps; native Y +200 is Bevy -2.0.
                    let offset = world_vec((step * 20).as_vec3()) + Vec3::new(0.0, -2.0, 0.0);
                    operations.push(debris(bank, offset));
                }
            }
            let mut branch = context.branch(Some(recipient), 0);
            branch.start_all(operations)?;
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}
