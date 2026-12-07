//! Defines the Greens items: a vegetable that the acting actor throws in front of each recipient.
//!
//! Item effects `0x3e..=0x45` (Sylkis, Reagan, Mimett, Curiel, Pahsana,
//! Tantal, Krakka and Gysahl Greens) select `YASAI_1..8`. [`Greens`] starts
//! every recipient branch on the first tick.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0..=14 | The vegetable flies from the acting actor's first attachment on a ballistic path. |
//! | 15 | Five flashes on the ground and sound `0xcc` at the vegetable; the vegetable bounces. |
//! | 15..=18 | The bounce: native gravity 30. |
//! | 19 | Five more flashes; the vegetable drops to the ground and rests. |
//! | 30..=39 | The vegetable draws additively and mixes toward black. |
//! | 39 | Reveals the recipient's result after the last draw. |
//! | 40 | Ends the branch; the root returns after the last branch ends. |
//!
//! # Motion
//!
//! Motion integrates in native integer units after each draw. The
//! destination `d` is the recipient's position moved toward its facing by
//! `extent + 300` at native Y zero. The start velocity is
//! `(trunc((d.x - s.x) / 16), -200, trunc((d.z - s.z) / 16))` from the start
//! point `s`, and gravity is `trunc((0xaf0 - s.y) * 2 / 196)`. At age 15 the
//! X/Z velocity divides by four toward zero and the Y velocity becomes -60.
//! A flash ring places five `SEFFECT1` flashes at Q12 scale `0x1000` at
//! native radius 100 around the vegetable on the ground, at the angles
//! `i * 0x1000 / 5 + random % 0x333`.
//!
//! # Meshes
//!
//! The vegetable keeps native Euler angles zero. Ages 0..=29 draw the
//! mesh with its own material blends. Ages
//! 30..=39 draw the additive mesh with the inverse control
//! `(age - 30) * 0x1000 / 10` written after the previous draw. The stage
//! shadow mesh draws below the vegetable at Q12 scale `0x400` on every age;
//! its black vertex colors do not change with the control.
//!
//! The original shares the mesh selection and the fade between the workers
//! of overlapping Greens actions; Lifestream keeps them per action (a
//! shared-buffer side effect between casts).

use crate::native::{native, world};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        ActorVisual, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe, FrameSlot,
        MeshAnimation, MeshAssetId, MeshRecipe, MeshSample, PointSelection, SoundRecipe,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;

/// Declares the Greens script of `YASAI_n`, its descriptor multiplier and its start entry.
macro_rules! greens {
    ($name:literal, $descriptor:literal, $scale:literal) => {
        EffectScript {
            name: $name,
            assets: &[
                // Descriptor flags 0x00b6 keep each loaded material's blend.
                EffectAsset::Mesh(MeshSource {
                    scale: $scale,
                    ..MeshSource::new(SOLID.0, $descriptor, MeshBlend::Source)
                }),
                // Descriptor flags 0x00b1 draw every material additively.
                EffectAsset::Mesh(MeshSource {
                    scale: $scale,
                    ..MeshSource::new(
                        FADING.0,
                        $descriptor,
                        MeshBlend::Fixed(EffectBlend::Additive),
                    )
                }),
                EffectAsset::Shadow(SHADOW),
            ],
            entries: &EffectScriptEntry::start(&GREENS_START),
        }
    };
}

/// Declares Sylkis Greens, item effect `0x3e`.
pub(crate) static SYLKIS: EffectScript =
    greens!("sylkis-greens", "ff7/data/battle/yasai_1.rsd", 10.0);

/// Declares Reagan Greens, item effect `0x3f`.
pub(crate) static REAGAN: EffectScript =
    greens!("reagan-greens", "ff7/data/battle/yasai_2.rsd", 10.0);

/// Declares Mimett Greens, item effect `0x40`.
pub(crate) static MIMETT: EffectScript =
    greens!("mimett-greens", "ff7/data/battle/yasai_3.rsd", 6.0);

/// Declares Curiel Greens, item effect `0x41`.
pub(crate) static CURIEL: EffectScript =
    greens!("curiel-greens", "ff7/data/battle/yasai_4.rsd", 5.0);

/// Declares Pahsana Greens, item effect `0x42`.
pub(crate) static PAHSANA: EffectScript =
    greens!("pahsana-greens", "ff7/data/battle/yasai_5.rsd", 5.0);

/// Declares Tantal Greens, item effect `0x43`.
pub(crate) static TANTAL: EffectScript =
    greens!("tantal-greens", "ff7/data/battle/yasai_6.rsd", 5.0);

/// Declares Krakka Greens, item effect `0x44`.
pub(crate) static KRAKKA: EffectScript =
    greens!("krakka-greens", "ff7/data/battle/yasai_7.rsd", 10.0);

/// Declares Gysahl Greens, item effect `0x45`.
pub(crate) static GYSAHL: EffectScript =
    greens!("gysahl-greens", "ff7/data/battle/yasai_8.rsd", 15.0);

/// Supplies the state cloned at each start.
static GREENS_START: Greens = Greens {
    pending: Vec::new(),
};

/// Throws the vegetable in front of each recipient and reveals its result at branch age 39.
#[derive(Clone)]
struct Greens {
    /// Operations that start on a later branch age.
    pending: Vec<Pending>,
}

/// Holds an operation that starts on a later branch age.
#[derive(Clone)]
struct Pending {
    /// Recipient branch of the operation.
    recipient: usize,
    /// Branch age in battle frames that starts the operation.
    age: u32,
    /// Operation to start.
    operation: EffectOperation,
}

/// Defines the vegetable drawn through age 29.
const SOLID: MeshAssetId = MeshAssetId(0);

/// Defines the additive vegetable drawn from age 30.
const FADING: MeshAssetId = MeshAssetId(1);

/// Defines the stage shadow mesh below the vegetable.
const SHADOW: MeshAssetId = MeshAssetId(2);

/// Identifies the world-aligned frame saved at the start point.
const START: usize = 0;

/// Defines the age of the first draw of the additive vegetable.
const FADE_AGE: i32 = 30;

/// Defines the number of draws: ages 0..=39.
const DRAWS: i32 = 40;

/// Defines the age of the first flash ring and the bounce.
const BOUNCE_AGE: i32 = 15;

/// Defines the age of the second flash ring and the landing.
const LANDING_AGE: i32 = 19;

/// Defines the branch age at which a branch ends.
const BRANCH_TICKS: u32 = DRAWS as u32;

/// Starts every recipient branch on the same tick.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(0);

impl EffectBehavior for Greens {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if age == 0 {
                self.throw(context, recipient)?;
            }
            let (due, rest): (Vec<_>, Vec<_>) = self
                .pending
                .drain(..)
                .partition(|item| item.recipient == recipient && item.age <= age);
            self.pending = rest;
            let mut branch = context.branch(Some(recipient), 0);
            for item in due {
                branch.start(item.operation)?;
            }
            if age == DRAWS as u32 - 1 {
                branch.start(EffectOperation::RevealRecipient)?;
            }
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}

impl Greens {
    /// Simulates the vegetable of `recipient` and starts its meshes, flashes and sound.
    fn throw(&mut self, context: &mut EffectContext, recipient: usize) -> Result<()> {
        let Some(source) = context.source.as_ref().map(|source| source.position) else {
            return Ok(());
        };
        let Some(target) = context
            .recipient_points
            .get(recipient)
            .and_then(|point| point.as_ref())
        else {
            return Ok(());
        };
        let start = native(source);
        // The facing turns native (0, 0, -0x1000), which is Bevy +Z, to native
        // (-sin, 0, -cos) of the yaw; native (x, y, z) is Bevy (x, -y, -z).
        let facing = target.rotation * Vec3::Z;
        let (sin, cos) = (
            Q12::from_f32_round(-facing.x).0,
            Q12::from_f32_round(facing.z).0,
        );
        let reach = (target.extent / BATTLE_SCALE).round() as i32 + 300;
        let placement = native(target.placement);
        let destination = IVec3::new(
            placement.x - Q12(sin).mul(reach),
            0,
            placement.z - Q12(cos).mul(reach),
        );
        let mut position = start;
        let mut velocity = IVec3::new(
            (destination.x - start.x) / 16,
            -200,
            (destination.z - start.z) / 16,
        );
        let gravity = (0xaf0 - start.y) * 2 / 196;
        let mut solid = Vec::new();
        let mut fading = Vec::new();
        let mut shadows = Vec::new();
        let mut events = Vec::new();
        let mut control = 0;
        for age in 0..DRAWS {
            let sample = MeshSample {
                transform: Transform::from_translation(world(position - start)),
                ..MeshSample::IDENTITY
            };
            if age < FADE_AGE {
                solid.push(sample);
            } else {
                // The vertex RGB keeps `255 - (control >> 4)` of 255.
                fading.push(MeshSample {
                    display_mix: color::keep(color::inverse_level(control)),
                    ..sample
                });
            }
            // The stage shadow sits on the ground at native Y zero, which the stage draws 10 units below.
            shadows.push(MeshSample {
                transform: Transform {
                    translation: world(IVec3::new(position.x, 0, position.z) - start),
                    rotation: Quat::IDENTITY,
                    scale: Vec3::splat(Q12(0x400).to_f32()),
                },
                ..MeshSample::IDENTITY
            });
            match age {
                0..BOUNCE_AGE => {
                    position += velocity;
                    velocity.y += gravity;
                }
                BOUNCE_AGE..LANDING_AGE => {
                    if age == BOUNCE_AGE {
                        velocity.x /= 4;
                        velocity.y = -60;
                        velocity.z /= 4;
                        events.push((age, position));
                    }
                    position += velocity;
                    velocity.y += 30;
                }
                LANDING_AGE..29 => {
                    if age == LANDING_AGE {
                        events.push((age, position));
                        position.y = 0;
                    }
                }
                _ => control = Q12::ratio(age - 29, 10).0,
            }
        }
        let anchor = EffectAnchor::frame(START, Vec3::ZERO);
        let operations = [
            EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(START),
                origin: EffectAnchor::source(PointSelection::Attachment(0)).unshifted(),
                axes: Vec3::ONE,
                // A Z heading keeps world axes.
                heading: FrameHeading::Direction(Vec3::Z),
                offset: Vec3::ZERO,
                reach: None,
                floor: false,
            }),
            EffectOperation::Mesh(MeshRecipe {
                mesh: SOLID,
                anchor: anchor.clone(),
                animation: MeshAnimation::Samples(solid.into()),
                ..MeshRecipe::DEFAULT
            }),
            EffectOperation::Mesh(MeshRecipe {
                mesh: SHADOW,
                anchor: anchor.clone(),
                animation: MeshAnimation::Samples(shadows.into()),
                ..MeshRecipe::DEFAULT
            }),
        ];
        let mut pending = vec![(
            FADE_AGE as u32,
            EffectOperation::Mesh(MeshRecipe {
                mesh: FADING,
                anchor: anchor.clone(),
                animation: MeshAnimation::Samples(fading.into()),
                ..MeshRecipe::DEFAULT
            }),
        )];
        for (age, point) in events {
            for index in 0..5 {
                let angle = Q12::ratio(index, 5).0 + context.random.random_range(0..0x333);
                let flash = IVec3::new(
                    point.x + Trig::F32Trunc.sin(Angle(angle)).mul(100),
                    0,
                    point.z + Trig::F32Trunc.sin(Angle(angle + 0x400)).mul(100),
                );
                pending.push((
                    age as u32,
                    EffectOperation::ActorVisual(ActorVisual::Spark {
                        anchor: anchor.clone(),
                        offset: world(flash - start),
                        scale: Vec2::ONE,
                    }),
                ));
            }
            if age == BOUNCE_AGE {
                pending.push((
                    age as u32,
                    EffectOperation::sound(SoundRecipe::at(
                        0xcc,
                        EffectAnchor::frame(START, world(point - start)),
                    )),
                ));
            }
        }
        let mut branch = context.branch(Some(recipient), 0);
        branch.start_all(operations)?;
        self.pending
            .extend(pending.into_iter().map(|(age, operation)| Pending {
                recipient,
                age,
                operation,
            }));
        Ok(())
    }
}
