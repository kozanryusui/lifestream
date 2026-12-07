//! Defines Hammerblow's punch flash, sonic rings, impact sparks and Death flight.
//!
//! [`Hammerblow`] runs a branch for each result recipient, all starting together.
//! At branch age 15 the branch captures a frame on the ground below the acting
//! actor's first attachment point, facing along the actor's facing. Every
//! visual uses that frame; the actor stream owns the punch motion.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 15 | Captures the frame and plays sound `0x163`; reveals the result, or starts the flight of a killed recipient. |
//! | 15..=29 | Draws the turning `BLOW` flash at native `(0, -500, -500)` in the frame. |
//! | 15, 18, 21 | Starts a ten-frame `HABSONIC` ring, each 300 native units further forward. |
//! | 15..=19 | Births two `ANG_M2` spark sheets on a circle around the flash, tilted back in the frame. |
//! | 15..=33 | Flies a killed recipient away from the acting actor ([`flight`]). |
//! | 34 | Removes a killed recipient from display and commits its result without presentation. |
//! | 60 | Ends the branch. |
//!
//! # Death flight
//!
//! A recipient whose occurrence kills it (final Death) gets no target event.
//! Its flight moves the first attachment point by native `(0, -500, -500)` per
//! frame in the frame, with native gravity `+30` per frame on the vertical
//! speed. The actor rolls by native `0x200` per frame about that point and
//! shrinks by a twentieth of its scale per frame. The ordinary shadow gives way
//! to a shadow below the flight path in world axes. After the nineteenth frame
//! the actor returns to its placement and leaves the display without a
//! disappearance.
//!
//! # Differences from the original
//!
//! - The original rolls about a pseudo-local point offset whose X component is
//!   the world X difference times the sine of the recipient's yaw; recipients
//!   that do not face along native Z therefore turn about a slightly different
//!   point. Lifestream turns about the attachment point itself (AGENTS.md
//!   exempts such quirks).
//! - The original children born at age 15 draw their first frame with the base
//!   frame of the previous action (shared state between casts). Lifestream uses
//!   the new frame from age 15.

use crate::sprite_euler;

use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};

use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        ActorLease, ActorLeaseKind, BasisFrame, EffectAnchor, EffectOperation, FrameHeading,
        FrameRecipe, FrameSlot, MeshAnimation, MeshAssetId, MeshRecipe, MeshSample, PointSelection,
        ScalarCurve, SoundRecipe, SpriteAssetId, SpriteBasis, SpriteChoice, SpriteOrientation,
        SpriteRecipe, SpriteScale, StageCenter, StageCoincident, StageFollow, StageHinge,
        StageOrigin, StagePhase, StageRecipe, StageSelection, StageShadow, StageSpin, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::borrow::Cow;

/// Declares the flash and ring meshes, the spark bank and the dispatch entry.
pub(crate) static HAMMERBLOW: EffectScript = EffectScript {
    name: "hammerblow",
    assets: &[
        // Both native descriptor multipliers are 200 and precede world-unit conversion.
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            cull: false,
            ..MeshSource::new(
                0,
                "ff7/data/battle/blow.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            cull: false,
            ..MeshSource::new(
                1,
                "ff7/data/battle/habsonic.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Sprite(SpriteSource::new(
            0,
            "ff7/data/battle/ang_m2.s",
            SpriteTextures::Single("ff7/data/battle/h_blow01.tex"),
            SpriteFrames::Range { start: 0, end: 10 },
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&Hammerblow),
};

/// Plays the flash, the rings and the sparks in front of the acting actor.
#[derive(Clone, Copy)]
struct Hammerblow;

/// Starts every recipient branch on the same tick.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(0);

/// Defines the age that captures the frame, starts the visuals and reveals the result.
const STRIKE_AGE: u32 = 15;

/// Defines the number of spark birth frames.
const SPARK_TICKS: u32 = 5;

/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 60;

/// Defines the number of flight frames; the flight ends on branch age `15 + 19 = 34`.
const FLIGHT_TICKS: u16 = 19;

/// Identifies the frame below the acting actor.
const FRAME: usize = 0;

/// Defines the flash center: native `(0, -500, -500)` converts to Bevy `(0, 5, 5)` in the frame.
const FLASH: Vec3 = Vec3::new(0.0, 500.0 * BATTLE_SCALE, 500.0 * BATTLE_SCALE);

impl EffectBehavior for Hammerblow {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            // A killed recipient flies instead of showing its result.
            let killed = context
                .outcomes
                .get(recipient)
                .is_some_and(|outcome| outcome.killed);
            if age == STRIKE_AGE {
                let mut branch = context.branch(Some(recipient), 0);
                branch.start(EffectOperation::CaptureFrame(FrameRecipe {
                    slot: FrameSlot(FRAME),
                    origin: EffectAnchor::source(PointSelection::Attachment(0)).ground(),
                    axes: Vec3::ONE,
                    heading: FrameHeading::Facing,
                    offset: Vec3::ZERO,
                    reach: None,
                    floor: false,
                }))?;
                branch.start(EffectOperation::sound(SoundRecipe::at(
                    0x163,
                    EffectAnchor::source(PointSelection::Attachment(0)),
                )))?;
                branch.start(if killed {
                    EffectOperation::StageActors(flight())
                } else {
                    EffectOperation::RevealRecipient
                })?;
                // The flash scale is age * 512 / 15 and its black mix is age * 0x1000 / 15.
                // It turns by 0x20 native units of roll per frame, a Bevy roll in the opposite direction.
                let samples: Vec<_> = (0..15u32)
                    .map(|age| {
                        let progress = Q12::ratio(age as i32, 15).0;
                        MeshSample {
                            transform: Transform {
                                rotation: Quat::from_rotation_z(
                                    -((0x20 * age) as f32) * Angle::RADIANS_PER_UNIT,
                                ),
                                scale: Vec3::splat(Q12(Q12(0x200).mul(progress)).to_f32()),
                                ..Transform::IDENTITY
                            },
                            display_mix: Vec4::new(0.0, 0.0, 0.0, Q12(progress).to_f32()),
                            ..MeshSample::IDENTITY
                        }
                    })
                    .collect();
                branch.start(EffectOperation::Mesh(MeshRecipe {
                    mesh: MeshAssetId(0),
                    anchor: EffectAnchor::frame(FRAME, FLASH),
                    animation: MeshAnimation::Samples(samples.into()),
                    ..MeshRecipe::DEFAULT
                }))?;
            }
            if killed && age == STRIKE_AGE + u32::from(FLIGHT_TICKS) {
                let mut branch = context.branch(Some(recipient), 0);
                branch.start(EffectOperation::RetireRecipient)?;
                // Delivery clears display eligibility on a later fixed update; the
                // lease keeps the restored placement hidden until then.
                branch.start(EffectOperation::LeaseActors {
                    kind: ActorLeaseKind::Hide,
                    lease: ActorLease {
                        selection: StageSelection::Recipient,
                        coincident: StageCoincident::Exclude,
                        ticks: 4,
                    },
                })?;
            }
            if let Some(ring) = age
                .checked_sub(STRIKE_AGE)
                .filter(|offset| offset % 3 == 0 && *offset / 3 < 3)
                .map(|offset| offset / 3)
            {
                // The ring scale applies the Q12 sine of a quarter of the progress twice,
                // then multiplies 0x200. Its black mix is age * 0x1000 / 10.
                let samples: Vec<_> = (0..10i32)
                    .map(|age| {
                        let progress = Q12::ratio(age, 10).0;
                        let eased = Trig::F32Trunc
                            .sin(Angle(Trig::F32Trunc.sin(Angle(progress / 4)).0 / 4));
                        MeshSample {
                            transform: Transform::from_scale(Vec3::splat(
                                Q12(eased.mul(0x200)).to_f32(),
                            )),
                            display_mix: Vec4::new(0.0, 0.0, 0.0, Q12(progress).to_f32()),
                            ..MeshSample::IDENTITY
                        }
                    })
                    .collect();
                // Ring n sits at native local Z -500 - 300 * n, which is Bevy Z 5 + 3 * n.
                context
                    .branch(Some(recipient), 0)
                    .start(EffectOperation::Mesh(MeshRecipe {
                        mesh: MeshAssetId(1),
                        anchor: EffectAnchor::frame(
                            FRAME,
                            FLASH + Vec3::new(0.0, 0.0, 300.0 * BATTLE_SCALE * ring as f32),
                        ),
                        animation: MeshAnimation::Samples(samples.into()),
                        ..MeshRecipe::DEFAULT
                    }))?;
            }
            if (STRIKE_AGE..STRIKE_AGE + SPARK_TICKS).contains(&age) {
                for _ in 0..2 {
                    let roll = context.random.random_range(0..0x1000);
                    // The native pitch `(random & 0x7f) - 0x240` tilts the sheet back by about 45 degrees.
                    let pitch = context.random.random_range(0..0x80) - 0x240;
                    let angle = Angle(roll).radians();
                    // Native circle point (100 sin, 100 cos - 500, -500) converts to Bevy
                    // (sin, 5 - cos, 5) in the frame.
                    let point = FLASH + Vec3::new(angle.sin(), -angle.cos(), 0.0);
                    context
                        .branch(Some(recipient), 0)
                        .start(EffectOperation::Sprite(SpriteRecipe {
                            assets: SpriteChoice::Fixed(SpriteAssetId(0)),
                            anchor: EffectAnchor::frame(FRAME, point).unshifted(),
                            // Native Q12 scale 0x2000 is 2.0.
                            scale: SpriteScale::uniform(2.0),
                            // The sheet turns by native Euler (pitch, 0, roll) in the frame's axes.
                            orientation: SpriteOrientation::Euler {
                                basis: SpriteBasis::Frame(BasisFrame::Anchor),
                                angles: VectorSpread::Fixed {
                                    value: sprite_euler(Vec3::new(pitch as f32, 0.0, roll as f32)),
                                },
                                rates: VectorSpread::Fixed { value: Vec3::ZERO },
                            },
                            ..SpriteRecipe::DEFAULT
                        }))?;
                }
            }
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}

/// Defines the flight of a killed recipient over branch ages 15..=33.
///
/// Flight frame `a` runs from 1 through 19, so the first pose already moved
/// once. With native speed `(0, -500, -500)` and gravity `+30`, the point has
/// moved native `500a` forward and `500a - 15a(a - 1)` up; Bevy units are 0.01
/// of those. The native roll `0x200 * a` becomes Bevy roll `-a * pi / 4`. Scale
/// is `1 - floor(a * 0x1000 / 20) / 0x1000` for a native Q12 scale of `0x1000`.
fn flight() -> StageRecipe {
    let phases = (1..=FLIGHT_TICKS)
        .map(|frame| {
            let a = f32::from(frame);
            let constant = |start| ScalarCurve {
                start,
                ..ScalarCurve::ZERO
            };
            StagePhase {
                slide: constant(500.0 * a * BATTLE_SCALE),
                rise: constant((500.0 * a - 15.0 * a * (a - 1.0)) * BATTLE_SCALE),
                spin: StageSpin {
                    roll: constant(-Angle(0x200 * i32::from(frame)).radians()),
                    ..StageSpin::NONE
                },
                scale: constant(1.0 - Q12::ratio(i32::from(frame), 20).to_f32()),
                shadow: StageShadow::Path,
                center: StageCenter::Attachment(0),
                ..StagePhase::HOLD
            }
        })
        .collect();
    StageRecipe {
        selection: StageSelection::Recipient,
        coincident: StageCoincident::Exclude,
        anchor: EffectAnchor::frame(FRAME, Vec3::ZERO),
        origin: StageOrigin::Birth,
        rotation: Quat::IDENTITY,
        // Frame +Z is the acting actor's forward direction.
        hinge: StageHinge {
            slide_axis: Vec3::Z,
            ..StageHinge::DEFAULT
        },
        follow: StageFollow::Off,
        phases: Cow::Owned(phases),
    }
}
