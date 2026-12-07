//! Defines Catastrophe's jump, sweeping beam, ground hits and camera program.
//!
//! [`Catastrophe`] runs a single timeline for the whole recipient group. The
//! acting actor rises into the air, fires a beam from its weapon and sweeps the
//! beam's ground point across the actors that the results bind, then lands.
//! Three typed camera programs follow the acting actor, hold a wide view of the
//! sweep and follow the landing.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Modulates the arena by raw RGB `(64, 16, 0)` to stage fade `0x500` over ten frames and starts the first camera program. |
//! | 30..=64 | Starts the loop of sound `0x18c` at age 30 and births four rising `SMOKE_2` puffs per frame at the weapon. |
//! | 53..=206 | Raises the acting actor on a native Y arc, holds it and lowers it. |
//! | 53..=56, 207..=210 | Births two `SEFFECT1` ground sparks per frame within 500 native units of the acting actor, 100 native units below its height. |
//! | 131..=196 | Holds the acting actor's motion frame; its actor stream waits on frames 132..=196. |
//! | 83 | Starts the loop of sound `0x182`, which ends sound `0x18c` on channel 1, and starts the eight-frame `BEAM_2` flash at the weapon. |
//! | 83..=97 | Grows the `BEAM_1` beam along the weapon's down axis; starts `BEAM_3A` rings at 83, 88 and 93. |
//! | 97 | Starts the second camera program. |
//! | 98..=197 | Sweeps the beam's ground point across the recipients ([`Sweep`]), shakes the camera and births three `HIT_1` and two `SMOKE_1` sprites per frame there. |
//! | 83..=190 | Births five white streaks along the beam per frame; each draws on its next five frames, growing and then shrinking. |
//! | 102 + 9k, k < 10 | Reveals the k-th occurrence in ascending actor identity order. |
//! | 197 | Starts the third camera program. |
//! | 198..=203 | Raises the white overlay over four frames, clears the arena modulation at 202 and fades the overlay over five frames. |
//! | 208 | Plays sound `0x38`, which ends sound `0x182` on channel 1. |
//! | 218 | Ends the effect. |
//!
//! # Coordinate space
//!
//! The camera programs use an effect frame that the original turns by native
//! yaw `0x800` when the recipients' center lies on the far side of the acting
//! actor along native Z. Native offset `(x, y, z)` then converts to Bevy
//! `(-x, -y, z) * 0.01`, and otherwise to `(x, -y, -z) * 0.01`.
//!
//! # Differences from the original
//!

use super::{charged_shot::native_path, satellite_beam::by_identity};
use crate::native::{native_trunc, world};
use lifestream_battle::authoring::{color, BATTLE_RATE};
use lifestream_fixed::{Angle, Q12Vec2, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};

use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{Branch, EffectBehavior, EffectContext, Flow},
    recipe::{
        ActorLease, ActorLeaseKind, ActorVisual, AnchorSlot, ArenaFadeRecipe, ArenaTarget,
        CameraCommand, CameraMotion, CameraProgramSource, ContinuityKey, EffectAnchor,
        EffectOperation, FrameHeading, FrameRecipe, FrameSlot, LineBlend, LinePath, LineRecipe,
        LineSegment, LineSpace, LineVertex, LockRelease, MeshAnimation, MeshAssetId, MeshMotion,
        MeshRecipe, MeshSample, OverlayRamp, ParticleDistribution, ParticleIntegrator,
        ParticleRecipe, PointSelection, ScalarCurve, ShakeRecipe, SoundRecipe, SoundVoice,
        SpanAxis, SpanRecipe, SpanRoll, SpriteAssetId, SpriteChoice, SpriteRecipe, SpriteScale,
        StageCoincident, StageFollow, StageHinge, StageOrigin, StagePhase, StageRecipe,
        StageSelection, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::battle::CameraWordEasing;
use rand::RngExt;
use std::{borrow::Cow, num::NonZeroU8, sync::Arc};

const TRAIL_SOUND: u16 = 0x18c;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F32Trunc;

/// Declares the beam meshes, the sprite banks and the dispatch entry.
pub(crate) static CATASTROPHE: EffectScript = EffectScript {
    name: "catastrophe",
    assets: &[
        // Every native descriptor multiplier is 200 and precedes world-unit conversion.
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            ..MeshSource::new(
                0,
                "ff7/data/battle/limit/catastro/beam_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            ..MeshSource::new(
                1,
                "ff7/data/battle/beam_2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            ..MeshSource::new(
                2,
                "ff7/data/battle/beam_3a.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Sprite(SpriteSource::new(
            0,
            "ff7/data/battle/limit/catastro/hit_1.s",
            SpriteTextures::Single("ff7/data/battle/limit/catastro/hit_1.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            1,
            "ff7/data/battle/limit/catastro/smoke_1.s",
            SpriteTextures::Single("ff7/data/battle/limit/catastro/smoke_1.tex"),
            SpriteFrames::Range { start: 0, end: 12 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            2,
            "ff7/data/battle/limit/catastro/smoke_2.s",
            SpriteTextures::Single("ff7/data/battle/limit/catastro/smoke_1.tex"),
            SpriteFrames::Range { start: 0, end: 12 },
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&CATASTROPHE_START),
};

/// Supplies the state cloned at each Catastrophe invocation.
static CATASTROPHE_START: Catastrophe = Catastrophe {
    sweep: None,
    streaks: Vec::new(),
};

/// Plays the jump, the beam sweep and the camera programs and reveals the results.
#[derive(Clone)]
struct Catastrophe {
    /// Lists the beam streaks born so far, oldest first.
    streaks: Vec<Streak>,
    /// Holds the ground point's traversal state from the sweep's first frame.
    sweep: Option<Sweep>,
}

/// Holds the ground point's traversal of the recipients in native units.
///
/// The point starts within 1000 native units of the first recipient (in
/// ascending identity order) in X and Z. Each leg lasts `90 / n` frames for
/// `n` recipients: the first part moves straight toward the leg's actor; over
/// the second part the direction and speed blend toward the next actor with
/// the eased weight `ease(counter / second_part)`. After the last actor the
/// point continues along its last direction.
#[derive(Clone)]
struct Sweep {
    /// Native ground X/Z of the point.
    position: IVec2,
    /// Index of the next actor in ascending identity order; absent after the last one.
    next: Option<usize>,
    /// Remaining frames of the current leg.
    counter: i32,
    /// Q12 unit direction of the current leg in native X/Z.
    direction: IVec2,
    /// Native units per frame of the current leg.
    speed: i32,
}

/// Holds a white streak in the beam's local plane.
#[derive(Clone, Copy)]
struct Streak {
    /// Beam age of the birth frame.
    birth: u32,
    /// Native offset across the beam, `-1500..1500`.
    x: i32,
    /// Native distance of the streak's start along the beam, `1000..11500 - length`.
    start: i32,
    /// Native streak length along the beam, `500..2000`.
    length: i32,
}

impl Streak {
    /// Returns the native start and end distances along the beam drawn at streak age `age`.
    ///
    /// Ages 0..=2 grow from the start by thirds; ages 3..=5 keep the end and
    /// shrink from the start. Ages 0 and 3 have zero length and draw nothing.
    fn span(&self, age: u32) -> Option<(i32, i32)> {
        let at = |fraction: i32| self.start + Q12(self.length).mul(fraction);
        let (from, to) = match age {
            1 | 2 => (self.start, at(Q12::ratio(age as i32, 3).0)),
            4 | 5 => (
                at(0x1000 - Q12::ratio(age as i32 - 3, 3).0),
                self.start + self.length,
            ),
            _ => return None,
        };
        Some((from, to))
    }
}

/// Defines the last beam age that births streaks: the beam's next age `0x6c` stays below `0x6d`.
const STREAK_END: u32 = 0x6b;

/// Defines the age that starts the trail smoke and its sound.
const TRAIL_AGE: u32 = 30;

/// Defines the number of trail smoke birth frames.
const TRAIL_TICKS: u32 = 35;

/// Defines the age that starts the actor's jump.
const JUMP_AGE: u32 = 53;

/// Defines the age that lands the acting actor and starts the landing dust.
const LANDING_AGE: u32 = 207;

/// Returns the acting actor's native Y on jump frame `frame` (0..=9): `100 * j^2 - 2000 * j`.
///
/// Native Y points down, so negative values lie above the ground.
fn jump_height(frame: u32) -> i32 {
    let frame = frame as i32;
    frame * frame * 200 / 2 - 2000 * frame
}

/// Defines the age that holds the acting actor's motion; the hold clears at 196.
const HOLD_AGE: u32 = 131;

/// Defines the motion hold lease: actor steps 132 through 196 are held, `196 - 131 + 1` ticks.
const HOLD_TICKS: u16 = 66;

/// Defines the age that starts the beam.
const BEAM_AGE: u32 = 83;

/// Defines the beam age that starts the ground sweep.
const SWEEP_AGE: u32 = 15;

/// Defines the number of beam frames, ages 0 through 114.
const BEAM_TICKS: u32 = 115;

/// Defines the age of the first result reveal.
const REVEAL_AGE: u32 = 102;

/// Defines the age that starts the overlay cleanup.
const CLEANUP_AGE: u32 = 198;

/// Defines the age that ends the effect.
const RETURN_AGE: u32 = 218;

/// Defines the peak stage fade, Q12.
const STAGE_FADE: u32 = 0x500;

/// Defines the stage color: raw RGB `(64, 16, 0)`.
const STAGE_COLOR: Vec3 = color::flat_rgb(IVec3::new(64, 16, 0));

/// Defines the weapon point: native weapon-local `(0, 0, -150)` converts to Bevy `(0, 0, 1.5)`.
const MUZZLE: Vec3 = Vec3::new(0.0, 0.0, 150.0 * BATTLE_SCALE);

/// Defines the beam width: native Q12 scale `0xd00`.
const BEAM_WIDTH: f32 = Q12(0xd00).to_f32();

/// Defines `BEAM_1`'s mesh-local length in world units: native 65.5 * 200 * 0.01.
const BEAM_LENGTH: f32 = 131.0;

/// Defines the sweep beam's reference length: native `12500` units, so the beam overshoots its ground point.
const SWEEP_LENGTH: f32 = 125.0;

/// Identifies the weapon frame slot.
const WEAPON_FRAME: usize = 0;

/// Identifies the frame slot of the sweep's ground point.
const SWEEP_FRAME: usize = 1;

/// Identifies the frame slot of the second camera program.
const CAMERA_FRAME: usize = 2;

/// Identifies the trail's current weapon point slot.
const TRAIL: usize = 20;

/// Identifies the slot of the previous frame's last trail puff.
const TRAIL_LAST: usize = 21;

/// Defines a trail puff's display lifetime: the `SMOKE_2` bank's twelve groups.
const TRAIL_DRAWS: usize = 12;

/// Converts a native camera offset to Bevy units in the effect frame.
///
/// `$x` and `$z` are the frame's signs for native X and Z.
macro_rules! offset {
    ($x:expr, $z:expr, $nx:expr, $ny:expr, $nz:expr) => {
        Vec3::new(
            -($nx as f32) * BATTLE_SCALE,
            -($ny as f32) * BATTLE_SCALE,
            -($nz as f32) * BATTLE_SCALE,
        )
    };
}

/// Declares the three camera programs for a frame orientation.
macro_rules! cameras {
    ($x:expr, $z:expr) => {
        [
            CameraProgramSource {
                anchor: EffectAnchor::source(PointSelection::Placement),
                follow: true,
                ticks: 97,
                commands: &[
                    CameraCommand::focus(CameraMotion::Set(offset!($x, $z, 0, -800, 0))),
                    CameraCommand::eye(CameraMotion::Set(offset!($x, $z, 0, -800, 1000))),
                    CameraCommand::focus(CameraMotion::Hold(10)),
                    CameraCommand::eye(CameraMotion::Hold(10)),
                    CameraCommand::focus(CameraMotion::Interpolate {
                        ticks: 43,
                        target: offset!($x, $z, 0, 0, 0),
                        easing: CameraWordEasing::Shape(1279),
                    }),
                    CameraCommand::eye(CameraMotion::Interpolate {
                        ticks: 43,
                        target: offset!($x, $z, 0, -800, 8000),
                        easing: CameraWordEasing::Shape(1279),
                    }),
                    CameraCommand::focus(CameraMotion::Linear {
                        ticks: 24,
                        target: offset!($x, $z, 0, -700, 0),
                    }),
                    CameraCommand::eye(CameraMotion::Linear {
                        ticks: 24,
                        target: offset!($x, $z, 300, -1200, 1000),
                    }),
                    CameraCommand::focus(CameraMotion::Hold(5)),
                    CameraCommand::eye(CameraMotion::Hold(5)),
                    CameraCommand::focus(CameraMotion::Linear {
                        ticks: 15,
                        target: offset!($x, $z, 0, 0, 0),
                    }),
                    CameraCommand::eye(CameraMotion::Interpolate {
                        ticks: 15,
                        target: offset!($x, $z, 8000, -2000, 8000),
                        easing: CameraWordEasing::Shape(511),
                    }),
                    CameraCommand::End,
                ],
            },
            CameraProgramSource {
                anchor: EffectAnchor::frame(CAMERA_FRAME, Vec3::ZERO),
                follow: false,
                ticks: 100,
                commands: &[
                    CameraCommand::focus(CameraMotion::Set(offset!($x, $z, 0, 0, -1000))),
                    CameraCommand::eye(CameraMotion::Set(offset!($x, $z, -5000, -8000, -8000))),
                    CameraCommand::focus(CameraMotion::Hold(100)),
                    CameraCommand::eye(CameraMotion::Distance {
                        ticks: 100,
                        target: offset!($x, $z, 0, -15000, -10000),
                    }),
                    CameraCommand::End,
                ],
            },
            CameraProgramSource {
                anchor: EffectAnchor::source(PointSelection::Placement),
                follow: true,
                ticks: 21,
                commands: &[
                    CameraCommand::focus(CameraMotion::Set(offset!($x, $z, 0, 0, 0))),
                    CameraCommand::eye(CameraMotion::Set(offset!($x, $z, -3000, -500, 3000))),
                    CameraCommand::focus(CameraMotion::Hold(20)),
                    CameraCommand::eye(CameraMotion::Linear {
                        ticks: 20,
                        target: offset!($x, $z, -3000, -2000, 3000),
                    }),
                    CameraCommand::End,
                ],
            },
        ]
    };
}

/// Defines the camera programs when the effect frame turns by native yaw `0x800`.
static TURNED_CAMERAS: [CameraProgramSource; 3] = cameras!(-1.0, 1.0);

/// Defines the camera programs when the effect frame keeps native yaw zero.
static CAMERAS: [CameraProgramSource; 3] = cameras!(1.0, -1.0);

/// Defines the jump: native Y `100 * j * j - 2000 * j` for j in 0..10, a hold at
/// j = 9, then `100 * j * j - 10000` for j in 0..10.
///
/// The slide runs along Bevy -Y, so a negative slide raises the actor; native Y
/// converts to Bevy `-y * 0.01`, giving slides `j * j - 20 * j`, `-99` and
/// `j * j - 100`.
static JUMP: [StagePhase; 3] = [
    StagePhase {
        ticks: 10,
        angle: ScalarCurve::ZERO,
        slide: ScalarCurve {
            start: 0.0,
            linear: -20.0,
            quadratic: 1.0,
        },
        ..StagePhase::HOLD
    },
    StagePhase {
        ticks: 134,
        angle: ScalarCurve::ZERO,
        slide: ScalarCurve {
            start: -99.0,
            linear: 0.0,
            quadratic: 0.0,
        },
        ..StagePhase::HOLD
    },
    StagePhase {
        ticks: 10,
        angle: ScalarCurve::ZERO,
        slide: ScalarCurve {
            start: -100.0,
            linear: 0.0,
            quadratic: 1.0,
        },
        ..StagePhase::HOLD
    },
];

impl EffectBehavior for Catastrophe {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        // Bevy facing +Z means the recipients lie at larger Bevy Z, the far side along native -Z.
        let turned = context
            .source
            .as_ref()
            .is_some_and(|source| (source.rotation * Vec3::Z).z > 0.0);
        let cameras = if turned { &TURNED_CAMERAS } else { &CAMERAS };
        let mut effect = context.branch(None, 0);
        match age {
            0 => {
                // The completion guard clears the battle lock when no other worker remains.
                effect.start(EffectOperation::LockBattle(LockRelease::Drained {
                    tail: 0,
                }))?;
                effect.start(EffectOperation::ArenaFade {
                    recipe: ArenaFadeRecipe {
                        // The stage fade ramps over ten frames and holds until the cleanup
                        // clears it at 202.
                        samples: Cow::Owned(
                            (0..CLEANUP_AGE + 4)
                                .map(|age| {
                                    color::stage_weight((age.min(10) * STAGE_FADE / 10) as i32)
                                })
                                .collect(),
                        ),
                        color: STAGE_COLOR,
                    },
                    target: ArenaTarget::Modulate,
                })?;
                camera(&mut effect, &cameras[0])?;
            }
            TRAIL_AGE => effect.start(EffectOperation::Sound {
                voice: SoundVoice::Loop,
                recipe: SoundRecipe::at(
                    TRAIL_SOUND,
                    EffectAnchor::source(PointSelection::Index(0)),
                ),
            })?,
            JUMP_AGE => effect.start(EffectOperation::StageActors(StageRecipe {
                selection: StageSelection::Source,
                coincident: StageCoincident::Exclude,
                follow: StageFollow::Off,
                anchor: EffectAnchor::source(PointSelection::Index(0)),
                origin: StageOrigin::Birth,
                rotation: Quat::IDENTITY,
                hinge: StageHinge {
                    slide_axis: Vec3::NEG_Y,
                    ..StageHinge::DEFAULT
                },
                phases: Cow::Borrowed(&JUMP),
            }))?,
            HOLD_AGE => effect.start(EffectOperation::LeaseActors {
                kind: ActorLeaseKind::HoldMotion,
                lease: ActorLease {
                    selection: StageSelection::Source,
                    coincident: StageCoincident::Exclude,
                    ticks: HOLD_TICKS,
                },
            })?,
            BEAM_AGE => {
                // The three sounds share channel 1; each new sound ends the loop before it.
                effect.start(EffectOperation::Sound {
                    voice: SoundVoice::Loop,
                    recipe: SoundRecipe::at(
                        0x182,
                        EffectAnchor::source_local(PointSelection::Weapon, MUZZLE),
                    ),
                })?;
                // The flash scale is age * 0x2000 / 3 through age 2, then 0x2000; its black
                // mix is zero through age 2, then (age - 3) * 0x1000 / 5.
                let samples: Vec<_> = (0..8u32)
                    .map(|age| MeshSample {
                        transform: Transform::from_scale(Vec3::splat(
                            if age < 3 { (age << 13) / 3 } else { 0x2000 } as f32 / 4096.0,
                        )),
                        display_mix: Vec4::new(
                            0.0,
                            0.0,
                            0.0,
                            Q12::ratio(age.saturating_sub(3) as i32, 5).to_f32(),
                        ),
                        ..MeshSample::IDENTITY
                    })
                    .collect();
                effect.start(EffectOperation::Mesh(MeshRecipe {
                    mesh: MeshAssetId(1),
                    anchor: EffectAnchor::source_local(PointSelection::Weapon, MUZZLE),
                    animation: MeshAnimation::Samples(samples.into()),
                    motion: Some(MeshMotion::Camera),
                    ..MeshRecipe::DEFAULT
                }))?;
            }
            97 => {
                effect.start(EffectOperation::CaptureFrame(FrameRecipe {
                    slot: FrameSlot(CAMERA_FRAME),
                    // The second program's frame keeps only the recipients' center Z.
                    origin: EffectAnchor::INVOCATION,
                    axes: Vec3::Z,
                    heading: FrameHeading::Axis {
                        toward: EffectAnchor::INVOCATION,
                        axis: Vec3::Z,
                    },
                    offset: Vec3::ZERO,
                    reach: None,
                    floor: false,
                }))?;
                camera(&mut effect, &cameras[1])?;
            }
            98 => {
                // The scene moves by native Y -100 and +100 on alternate frames for 99
                // frames and rests on the 100th. The camera moves the other way, so
                // the first frame lowers it by Bevy Y `100 * 0.01`.
                effect.start(EffectOperation::Camera(
                    ShakeRecipe {
                        ticks: 99,
                        axis: Vec3::Y,
                        amplitude: ScalarCurve {
                            start: 100.0 * BATTLE_SCALE,
                            linear: 0.0,
                            quadratic: 0.0,
                        },
                    }
                    .sample()?,
                ))?;
            }
            197 => camera(&mut effect, &cameras[2])?,
            CLEANUP_AGE => effect.start(EffectOperation::ScreenOverlay(OverlayRamp::Rise {
                updates: NonZeroU8::new(4).unwrap_or(NonZeroU8::MIN),
            }))?,
            203 => effect.start(EffectOperation::ScreenOverlay(OverlayRamp::Reverse {
                updates: NonZeroU8::new(5).unwrap_or(NonZeroU8::MIN),
            }))?,
            // Sound 0x38 replaces the loop of sound 0x182 on channel 1.
            208 => effect.start(EffectOperation::sound(SoundRecipe::at(
                0x38,
                EffectAnchor::source(PointSelection::Index(0)),
            )))?,
            _ => {}
        }
        // The jump and the landing each start four frames of two ground sparks.
        let dust = match age {
            JUMP_AGE..=56 => Some(jump_height(age - JUMP_AGE)),
            LANDING_AGE..=210 => Some(0),
            _ => None,
        };
        if let Some(height) = dust {
            for _ in 0..2 {
                let x = context.random.random_range(0..1000) - 500;
                let z = context.random.random_range(0..1000) - 500;
                let scale = Q12(context.random.random_range(0..0x800) + 0x1000).to_f32();
                context.branch(None, 0).start(EffectOperation::ActorVisual(
                    ActorVisual::Spark {
                        anchor: EffectAnchor::source(PointSelection::Placement).ground(),
                        offset: world(IVec3::new(x, height + 100, z)),
                        scale: Vec2::splat(scale),
                    },
                ))?;
            }
        }
        if let Some(trail) = age
            .checked_sub(TRAIL_AGE)
            .filter(|trail| *trail < TRAIL_TICKS)
        {
            self.trail(context, trail)?;
        }
        if let Some(beam) = age
            .checked_sub(BEAM_AGE)
            .filter(|beam| *beam < BEAM_TICKS + 5)
        {
            self.beam(context, beam)?;
        }
        if let Some(reveal) = age
            .checked_sub(REVEAL_AGE)
            .filter(|reveal| reveal % 9 == 0 && reveal / 9 < 10)
        {
            // The results reveal sorted by actor identity, each actor's occurrences in order.
            let mut sorted: Vec<usize> = (0..context.recipients).collect();
            sorted.sort_by_key(|recipient| {
                context
                    .recipient_points
                    .get(*recipient)
                    .cloned()
                    .flatten()
                    .map_or(u16::MAX, |point| point.identity)
            });
            if let Some(occurrence) = sorted.get((reveal / 9) as usize).copied() {
                context
                    .branch(Some(occurrence), 0)
                    .start(EffectOperation::RevealRecipient)?;
            }
        }
        Ok(Flow::until(age >= RETURN_AGE))
    }
}

impl Catastrophe {
    /// Advances the ground point by a frame and saves it in the sweep frame.
    ///
    /// Native X/Z convert to Bevy `(x, 0, -z) * 0.01`; the frame sits at that
    /// world point in world axes.
    fn sweep(&mut self, context: &mut EffectContext) -> Result<EffectAnchor> {
        let targets: Vec<IVec2> = by_identity(context)
            .into_iter()
            .filter_map(|recipient| context.recipient_points.get(recipient).cloned().flatten())
            .map(|point| native_trunc(point.position).xz())
            .collect();
        let first = targets
            .first()
            .context("catastrophe requires a recipient attachment")?;
        let interval = 90 / targets.len() as i32;
        let lead = (interval / 2).max(1);
        let blend = (interval - interval / 2).max(1);
        let mut sweep = match self.sweep.take() {
            Some(sweep) => sweep,
            None => Sweep {
                position: *first
                    + IVec2::new(
                        context.random.random_range(-1000..1000),
                        context.random.random_range(-1000..1000),
                    ),
                next: Some(0),
                counter: 0,
                direction: IVec2::ZERO,
                speed: 0,
            },
        };
        if sweep.counter == 0 {
            if let Some(current) = sweep.next {
                sweep.next = Some(current + 1).filter(|next| *next < targets.len());
                let target = targets.get(current).copied().unwrap_or(sweep.position);
                let (direction, length) = heading(target - sweep.position);
                sweep.direction = direction;
                sweep.speed = length / lead;
            }
            sweep.counter = interval;
        }
        let step = |direction: IVec2, speed: i32| Q12Vec2(direction).scale(speed);
        if blend < sweep.counter {
            sweep.position += step(sweep.direction, sweep.speed);
        } else if let Some(next) = sweep.next {
            let target = targets.get(next).copied().unwrap_or(sweep.position);
            let (direction, length) = heading(target - sweep.position);
            let weight = ease(Q12::ratio(sweep.counter, blend).0);
            sweep.position += step(
                Q12(weight).lerp_ivec2(direction, sweep.direction),
                Q12(weight).lerp(length / blend, sweep.speed),
            );
        } else {
            sweep.position += step(sweep.direction, sweep.speed);
            sweep.counter += 1;
        }
        sweep.counter -= 1;
        let point = world(IVec3::new(sweep.position.x, 0, sweep.position.y));
        self.sweep = Some(sweep);
        let origin = context.origin;
        context
            .branch(None, 0)
            .start(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(SWEEP_FRAME),
                origin: EffectAnchor::INVOCATION.ground(),
                axes: Vec3::ONE,
                heading: FrameHeading::Direction(Vec3::Z),
                offset: Vec3::new(point.x - origin.x, 0.0, point.z - origin.z),
                reach: None,
                floor: false,
            }))?;
        Ok(EffectAnchor::frame(SWEEP_FRAME, Vec3::ZERO))
    }

    /// Births the four trail puffs of trail frame `trail`.
    ///
    /// Puff k starts `k / 4` of the way from the current weapon point to the
    /// previous frame's weapon point and drifts out horizontally while it rises.
    fn trail(&self, context: &mut EffectContext, trail: u32) -> Result<()> {
        context
            .branch(None, 0)
            .start(EffectOperation::CaptureAnchor {
                slot: AnchorSlot(TRAIL),
                anchor: EffectAnchor::source_local(PointSelection::Weapon, MUZZLE),
            })?;
        for puff in 0..4u32 {
            let speed = context.random.random_range(50..150);
            let angle = context.random.random_range(0..0x1000);
            let scale = Q12(context.random.random_range(0x800..0x1000)).to_f32();
            let anchor = if trail == 0 {
                EffectAnchor::saved(TRAIL)
            } else {
                EffectAnchor::between(TRAIL, TRAIL_LAST, puff as f32 / 4.0)
            };
            // Native (sin, 0, cos) * speed >> 12 per frame; each frame moves, damps
            // by 0xa00 / 0x1000 and then adds native gravity -10 (upward).
            let velocity = Vec3::new(
                (TRIG.sin(Angle(angle)).mul(speed)) as f32,
                0.0,
                -((TRIG.sin(Angle(angle + 0x400)).mul(speed)) as f32),
            );
            let path = native_path(velocity, TRAIL_DRAWS, 0xa00, -10);
            context
                .branch(None, 0)
                .start(EffectOperation::ParticleBurst(ParticleRecipe {
                    sprite: SpriteRecipe {
                        assets: SpriteChoice::Fixed(SpriteAssetId(2)),
                        anchor: anchor.unshifted(),
                        scale: SpriteScale::uniform(scale),
                        ..SpriteRecipe::DEFAULT
                    },
                    integrator: ParticleIntegrator::Path(path),
                    ..ParticleRecipe::DEFAULT
                }))?;
        }
        // The last puff, 3/4 of the way toward the previous last puff, anchors the next frame.
        let last = if trail == 0 {
            EffectAnchor::saved(TRAIL)
        } else {
            EffectAnchor::between(TRAIL, TRAIL_LAST, 0.75)
        };
        context
            .branch(None, 0)
            .start(EffectOperation::CaptureAnchor {
                slot: AnchorSlot(TRAIL_LAST),
                anchor: last,
            })
    }

    /// Draws beam frame `beam`'s streaks in the beam's plane and births five new ones.
    ///
    /// A streak lies `x` native units across the beam, along the camera-plane
    /// axis that is perpendicular to the beam. Its width scale is
    /// `beam * 0xd00 / 15` while the beam grows and `0xd00` during the sweep.
    /// Distances along the beam use the beam's length scale: `0xd00` of the
    /// mesh while it grows, and `distance / 12500` of the span to the ground
    /// point during the sweep. The streaks draw as opaque white lines.
    fn streaks(
        &mut self,
        context: &mut EffectContext,
        beam: u32,
        target: &EffectAnchor,
    ) -> Result<()> {
        let (width, reach) = if beam < SWEEP_AGE {
            // The span from the muzzle covers the mesh length 13100 native units at scale 0xd00.
            (Q12((beam * 0xd00 / 15) as i32).to_f32(), 13100.0)
        } else {
            (BEAM_WIDTH, 12500.0)
        };
        let segments: Vec<_> = self
            .streaks
            .iter()
            .filter_map(|streak| {
                let (from, to) = streak.span(beam.checked_sub(streak.birth)?)?;
                let x = streak.x as f32 * width * BATTLE_SCALE;
                let vertex = |distance: i32| LineVertex {
                    position: Vec3::new(x, distance as f32 / reach, 0.0),
                    color: Vec3::ONE,
                };
                Some(LineSegment {
                    delay: 0,
                    path: LinePath::Samples(Arc::from([[vertex(from), vertex(to)]])),
                })
            })
            .collect();
        if !segments.is_empty() {
            context
                .branch(None, 0)
                .start(EffectOperation::Lines(LineRecipe {
                    space: LineSpace::Span {
                        from: EffectAnchor::source_local(PointSelection::Weapon, MUZZLE),
                        to: target.clone(),
                    },
                    blend: LineBlend::Opaque,
                    ..LineRecipe::new(EffectAnchor::INVOCATION, segments.into())
                }))?;
        }
        // Streaks born after the beam's draw first show on the next frame.
        if beam <= STREAK_END {
            for _ in 0..5 {
                let x = context.random.random_range(0..3000) - 1500;
                let length = context.random.random_range(0..1500) + 500;
                let start = context.random.random_range(0..11500 - length) + 1000;
                self.streaks.push(Streak {
                    birth: beam,
                    x,
                    start,
                    length,
                });
            }
        }
        self.streaks.retain(|streak| beam < streak.birth + 5);
        Ok(())
    }

    /// Draws beam frame `beam`, its rings, its sweep and its ground sprites.
    ///
    /// Frames past the beam's last age only finish the rings.
    fn beam(&mut self, context: &mut EffectContext, beam: u32) -> Result<()> {
        let mut effect = context.branch(None, 0);
        effect.start(EffectOperation::CaptureFrame(FrameRecipe {
            slot: FrameSlot(WEAPON_FRAME),
            origin: EffectAnchor::source(PointSelection::Weapon),
            axes: Vec3::ONE,
            heading: FrameHeading::Point,
            offset: Vec3::ZERO,
            reach: None,
            floor: false,
        }))?;
        // Rings start at beam ages 0, 5 and 10 and draw ten frames each; their scale
        // is age * 0x3000 / 10 and their black mix age * 0x1000 / 10.
        for start in [0, 5, 10] {
            let Some(ring) = beam.checked_sub(start).filter(|ring| *ring < 10) else {
                continue;
            };
            let progress = Q12::ratio(ring as i32, 10).0;
            effect.start(EffectOperation::Mesh(MeshRecipe {
                mesh: MeshAssetId(2),
                anchor: EffectAnchor::frame(WEAPON_FRAME, MUZZLE),
                animation: MeshAnimation::Samples(Arc::from([MeshSample {
                    transform: Transform::from_scale(Vec3::splat(
                        Q12(Q12(progress).mul(0x3000)).to_f32(),
                    )),
                    display_mix: Vec4::new(0.0, 0.0, 0.0, Q12(progress).to_f32()),
                    ..MeshSample::IDENTITY
                }])),
                // Each ring continues its draw of the previous frame as the weapon moves.
                continuity: Some(ContinuityKey(start as u16)),
                ..MeshRecipe::DEFAULT
            }))?;
        }
        if beam >= BEAM_TICKS {
            return Ok(());
        }
        if beam < SWEEP_AGE {
            // The local matrix rows (1, 0, 0), (0, 0, 1) and (0, -1, 0) turn the mesh's +Y
            // onto native weapon-local -Z, Bevy +Z; the beam grows along it with width
            // age * 0xd00 / 15 and length scale 0xd00.
            let width = Q12((beam * 0xd00 / 15) as i32).to_f32();
            let end = EffectAnchor::source_local(
                PointSelection::Weapon,
                MUZZLE + Vec3::Z * BEAM_LENGTH * BEAM_WIDTH,
            );
            effect.start(EffectOperation::Mesh(sweep_beam(
                width,
                end.clone(),
                BEAM_LENGTH,
            )))?;
            return self.streaks(context, beam, &end);
        }
        let point = self.sweep(context)?;
        let mut effect = context.branch(None, 0);
        effect.start(EffectOperation::Mesh(sweep_beam(
            BEAM_WIDTH,
            point.clone(),
            SWEEP_LENGTH,
        )))?;
        self.streaks(context, beam, &point)?;
        for hit in 0..3u32 {
            let angle = (Q12::ratio(hit as i32, 3).0 + context.random.random_range(0..0x555))
                as f32
                * Angle::RADIANS_PER_UNIT;
            ground_sprite(
                &mut context.branch(None, 0),
                &point,
                SpriteAssetId(0),
                angle,
                1000.0,
                // Native Q12 scale 0x5000 is 5.0.
                5.0,
                0.0,
            )?;
        }
        for smoke in 0..2u32 {
            let angle = (smoke * 0x800 + context.random.random_range(0..0x800)) as f32
                * Angle::RADIANS_PER_UNIT;
            let radius = context.random.random_range(500..1200) as f32;
            let scale = Q12(context.random.random_range(0x4000..0x6000)).to_f32();
            let rise = context.random.random_range(50..100) as f32;
            ground_sprite(
                &mut context.branch(None, 0),
                &point,
                SpriteAssetId(1),
                angle,
                radius,
                scale,
                rise,
            )?;
        }
        Ok(())
    }
}

/// Starts a typed camera program.
fn camera(effect: &mut Branch, source: &CameraProgramSource) -> Result<()> {
    effect.start(EffectOperation::WordCamera(source.load()?))
}

/// Returns the eased weight of Q12 progress `progress`: one sine pass blended at `0x30 / 0x100`.
///
/// The pass maps `p` to `sin(p / 4)` with `0x1000` angle units per turn; the
/// result is `(sin * 0x30 + p * 0xd0) >> 8`.
fn ease(progress: i32) -> i32 {
    let curved = TRIG.sin(Angle(progress / 4));
    ((curved.0 * 0x30) + progress * (0x100 - 0x30)) >> 8
}

/// Returns the Q12 unit vector and the truncated length of a native X/Z offset.
fn heading(offset: IVec2) -> (IVec2, i32) {
    let length = offset.as_vec2().length();
    if length > 0.0 {
        (
            Q12Vec2::from_vec2_trunc(offset.as_vec2() / length).0,
            length as i32,
        )
    } else {
        (IVec2::ZERO, 0)
    }
}

/// Builds a single-frame beam from the weapon point to `target`, turned toward the camera.
///
/// `length` is the mesh-local reference length that spans the distance to `target`.
fn sweep_beam(width: f32, target: EffectAnchor, length: f32) -> MeshRecipe {
    MeshRecipe {
        mesh: MeshAssetId(0),
        anchor: EffectAnchor::source_local(PointSelection::Weapon, MUZZLE),
        animation: MeshAnimation::Samples(Arc::from([MeshSample {
            transform: Transform::from_scale(Vec3::new(width, 1.0, BEAM_WIDTH)),
            ..MeshSample::IDENTITY
        }])),
        motion: Some(MeshMotion::Span(SpanRecipe {
            target,
            // `BEAM_1` extends along native +Y, which is Bevy -Y.
            axis: SpanAxis::NegativeY,
            length,
            offset: Vec3::ZERO,
            roll: SpanRoll::Camera {
                normal: SpanAxis::Z,
            },
        })),
        ..MeshRecipe::DEFAULT
    }
}

/// Births a ground sprite `radius` native units from the sweep point in direction `angle`.
///
/// `rise` is the native upward speed per frame; zero holds the sprite in place.
fn ground_sprite(
    effect: &mut Branch,
    point: &EffectAnchor,
    asset: SpriteAssetId,
    angle: f32,
    radius: f32,
    scale: f32,
    rise: f32,
) -> Result<()> {
    effect.start(EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            assets: SpriteChoice::Fixed(asset),
            anchor: point.clone().unshifted(),
            scale: SpriteScale::uniform(scale),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            // Native (sin, 0, cos) * radius converts to Bevy (sin, 0, -cos) * radius * 0.01.
            position: VectorSpread::Fixed {
                value: Vec3::new(angle.sin(), 0.0, -angle.cos()) * radius * BATTLE_SCALE,
            },
            // Native upward speed per frame converts by 0.01 * 30 to world units per second.
            velocity: VectorSpread::Fixed {
                value: Vec3::new(0.0, rise * BATTLE_SCALE * BATTLE_RATE, 0.0),
            },
        },
        ..ParticleRecipe::DEFAULT
    }))
}
