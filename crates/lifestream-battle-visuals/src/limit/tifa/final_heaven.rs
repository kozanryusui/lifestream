//! Defines Final Heaven's glow, inward lines, arena darkening, rocks, explosions and target launch.
//!
//! [`FinalHeaven`] plays entry `final_heaven` of [`super::TIFA`]. Ages are owner ages
//! in battle frames; the entry returns at 125. The actor runtime reveals the
//! target's result when the launched target lands.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Darkens the arena toward black over 16 frames to half weight |
//! | 12 | Starts the glow at the live fist; sound `0x241` |
//! | 12..=61 | Six one-pixel lines per frame converge on the live fist position |
//! | 68 | Saves the target point and captures the arena image below it ([`capture_view`]); holds every actor's motion through age 82 |
//! | 68..=70 | Seven triangle streaks per frame around the glow point |
//! | 82 | Straight fist trail sampled for ten frames, drained by a point per frame from age 92 |
//! | 84..=86 | Tifa moves by a third of the X/Z distance between the first attachments per frame and holds through age 124 ([`approach`]) |
//! | 85 | Large HIT_3 flash at the target point |
//! | 85..=94 | View Y alternates 340 and 0 |
//! | 89 | EXP_2, three EXP_3 and the target launch ([`launch`]); sound `0x176` |
//! | 89 + landing | The target lands upside down; view Y alternates 300 and 0 for six frames |
//! | 89..=94 | Twelve rocks per frame carry the captured arena image |
//! | 117..=124 | The arena darkening fades out |
//! | 120 | Restores the target |
//!
//! # Scales
//!
//! The captured extent is `clamp(target_extent + 300, 1000, 1900)` native
//! units. Later meshes use 1.5 times the captured extent. The arena capture
//! scales the flattened stage so that twice the extent fills 128 view units
//! around the target's ground point.
//!
//! The original also creates the capture as a stage visual of kind 1, which
//! renders only into its image, and queues an animation event of kind 7 at
//! age 68, which only polls the asset preparation worker. Neither draws.
//!
//! # Differences from the original
//!
//! - The original stops line births while 90 effect callbacks are active; the
//!   callback table is shared with every other running effect, so Lifestream
//!   births all six lines on each frame.
//! - Tifa reaches the target's X/Z position at age 84; the original moves her
//!   by a third of the distance on ages 84, 85 and 86.
//! - The original turns the launched target about its first attachment offset
//!   taken in world axes but rotated with the target's yaw as well, so targets
//!   that do not face native yaw zero shift by up to twice that offset's
//!   horizontal part. Lifestream turns about the attachment point itself
//!   (AGENTS.md exempts such quirks).
//! - The landing height reuses the highest model point that an earlier Meteor
//!   Strike measured, because the worker reads a buffer that it does not
//!   write. Lifestream uses the target's own highest point (a shared-buffer
//!   side effect between casts).
//!
//! # Triangle streaks
//!
//! The streak center follows the glow point through age 70 and then holds its
//! age-70 position. Streaks born on ages 68 and 69 draw their first ages in
//! pools that follow the glow point; a fixed pool at the point saved on age 70
//! draws every streak's remaining ages. Each streak draws eleven frames at
//! radius 4500 native units with a tangent length step of `100..=129`.

use super::{
    angle, flash, shake, sound,
    streak::{self, Radius, StreakKind},
    strike::paired_trail,
    trail::PairedTracks,
    ActorFlashes, FIST, TARGET,
};
use super::{EXP_2, EXP_3, GLOW, ROCKS};
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::recipe::StageRamp;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::{
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ActorGroup, ActorLease, ActorLeaseKind, ActorSlot, AnchorSlot, ArenaFadeRecipe,
        ArenaTarget, CaptureRecipe, CaptureSlot, CaptureSubject, CaptureView, EffectAnchor,
        EffectOperation, FrameHeading, FrameRecipe, FrameSlot, LinePath, LineRecipe, LineSeek,
        LineSegment, LineSpace, LineStep, LockRelease, MeshAnimation, MeshAssetId, MeshMotion,
        MeshRecipe, MeshSample, MeshTexture, PointSelection, PolygonShape, ScalarCurve,
        StageCenter, StageCoincident, StageFacing, StageFollow, StageHinge, StageLevel,
        StageOrigin, StagePhase, StageRecipe, StageSelection, StageShadow, StageSpin,
    },
    BATTLE_SCALE,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};
use std::{borrow::Cow, f32::consts::PI};

const GLOW_SOUND: u16 = 0x241;
const LAUNCH_SOUND: u16 = 0x176;

/// Selects the target for staging.
static VICTIM: [ActorSlot; 1] = [ActorSlot(1)];

/// Selects the acting actor for staging.
static TIFA: [ActorSlot; 1] = [ActorSlot(0)];

/// Identifies the slot holding the target point saved at age 68.
const TARGET_POINT: usize = 0;

/// Identifies the slot holding Tifa's point saved at age 68.
const TIFA_POINT: usize = 1;

/// Defines the owner age that launches the target.
const LAUNCH_AGE: u32 = 89;

/// Selects the glow and line center: native `(0, 0, -180)` in the fist's frame, Bevy `(0, 0, 1.8)`.
const GLOW_POINT: EffectAnchor =
    EffectAnchor::actor_local(0, PointSelection::Index(0x20), Vec3::new(0.0, 0.0, 1.8));

/// Identifies the slot holding the streak center saved at age 70.
const STREAK_POINT: usize = 2;

/// Defines Final Heaven's streaks: eleven draws, fixed radius and tilt toward the tangent.
const STREAKS: StreakKind = StreakKind {
    lifetime: 10,
    radius: Radius::Fixed(4500),
    length: (1000, 1300),
    divisor: 10,
    tilt: (126, 222),
    tilts: true,
};

/// Supplies the Final Heaven behavior value that each invocation clones.
pub(super) static FINAL_HEAVEN: FinalHeaven = FinalHeaven {
    streaks: Vec::new(),
    landing: None,
    extent: 1000,
    target_height: 0,
    step: Vec3::ZERO,
};

/// Plays Final Heaven.
#[derive(Clone)]
pub(super) struct FinalHeaven {
    /// Behavior-owned drawn ages of the streaks born on ages 68 and 69, in birth order.
    streaks: Vec<(u32, Vec<PolygonShape>)>,
    /// Behavior-owned owner age and track of the target's landing, set at age 89.
    landing: Option<(u32, StageRecipe)>,
    /// Behavior-owned captured extent in native units, `clamp(target + 300, 1000, 1900)`, set at age 68.
    extent: i32,
    /// Behavior-owned native height of the target point (Y down), set at age 68.
    target_height: i32,
    /// Behavior-owned world-axis step of Tifa's approach in Bevy world units, set at age 68.
    step: Vec3,
}

/// Identifies the world-axis frame at the target's ground point, captured at age 68.
const CAPTURE_FRAME: usize = 0;

/// Identifies the frame whose +Z axis follows Tifa's approach step, captured at age 84.
const STEP_FRAME: usize = 1;

/// Lists the actor flashes of [`FinalHeaven`].
const FINAL_HEAVEN_FLASHES: ActorFlashes = ActorFlashes {
    ages: &[11, 69, 82, 83, 84, 85, 86, 87],
    sparks: &[],
};

impl FinalHeaven {
    /// Returns the extent that the meshes after the capture use: the captured extent times 1.5, truncated.
    fn wide(&self) -> i32 {
        self.extent * 3 / 2
    }
}

impl EffectBehavior for FinalHeaven {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut operations = Vec::new();
        if age == 0 {
            // The battle lock ends with the return at 125.
            operations.push(EffectOperation::LockBattle(LockRelease::Ticks(125)));
        }
        match age {
            0 => operations.push(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(DARKNESS.weights(125)),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Mix,
            }),
            12 => {
                operations.push(EffectOperation::Mesh(glow()));
                operations.push(sound(GLOW_SOUND, FIST));
            }
            68 => {
                let point = |slot: usize| {
                    context
                        .actor_points
                        .get(slot)
                        .cloned()
                        .flatten()
                        .context("final heaven requires the bound actors' placement")
                };
                let (tifa, target) = (point(0)?, point(1)?);
                // The target's native size is its world extent times 100.
                self.extent =
                    ((target.extent / BATTLE_SCALE).round() as i32 + 300).clamp(1000, 1900);
                // Native Y is the negated Bevy height times 100.
                self.target_height = (-target.position.y / BATTLE_SCALE).round() as i32;
                // Each step is a truncated third of the native X/Z difference between the
                // first attachments; native (x, z) is Bevy (x, -z) times 100.
                let third =
                    |difference: f32| ((difference / BATTLE_SCALE).round() as i32 / 3) as f32;
                let difference = target.position - tifa.position;
                self.step =
                    Vec3::new(third(difference.x), 0.0, -third(-difference.z)) * BATTLE_SCALE;
                let facing = tifa.rotation;
                operations.push(EffectOperation::CaptureFrame(FrameRecipe {
                    slot: FrameSlot(CAPTURE_FRAME),
                    origin: EffectAnchor::actor(1, PointSelection::Attachment(0)).ground(),
                    axes: Vec3::ONE,
                    heading: FrameHeading::Direction(Vec3::Z),
                    offset: Vec3::ZERO,
                    reach: None,
                    floor: false,
                }));
                operations.push(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(TARGET_POINT),
                    anchor: TARGET,
                });
                operations.push(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(TIFA_POINT),
                    anchor: EffectAnchor::actor(0, PointSelection::Attachment(0)),
                });
                // Presentation bit 2 holds every actor's motion; it clears at 82, after the actor step.
                operations.push(EffectOperation::LeaseActors {
                    kind: ActorLeaseKind::HoldMotion,
                    lease: ActorLease {
                        selection: StageSelection::Group(ActorGroup::All),
                        coincident: StageCoincident::Exclude,
                        ticks: 82 - 68 + 1,
                    },
                });
                operations.push(EffectOperation::CaptureImage(CaptureRecipe {
                    slot: CaptureSlot(0),
                    view: capture_view(self.extent, &facing),
                    subject: CaptureSubject::Arena(0),
                    key: false,
                    size: UVec2::new(128, 128),
                    // The owner frees the capture at age 125, after the last tail drains: 125 - 68 + 1 ticks.
                    ticks: 58,
                }));
            }
            // Native offsets (-170, 0, -130) and (-110, -120, -130) in the fist's frame convert
            // to Bevy (x, -y, -z) * 0.01 in the joint frame.
            82 => operations.push(paired_trail(
                PairedTracks::Straight,
                [
                    EffectAnchor::actor_local(
                        0,
                        PointSelection::Index(0x20),
                        Vec3::new(-1.7, 0.0, 1.3),
                    ),
                    EffectAnchor::actor_local(
                        0,
                        PointSelection::Index(0x20),
                        Vec3::new(-1.1, 1.2, 1.3),
                    ),
                ],
            )),
            84 => {
                if let Some(direction) = self.step.try_normalize() {
                    operations.push(EffectOperation::CaptureFrame(FrameRecipe {
                        slot: FrameSlot(STEP_FRAME),
                        origin: EffectAnchor::saved(TIFA_POINT),
                        axes: Vec3::ONE,
                        heading: FrameHeading::Direction(direction),
                        offset: Vec3::ZERO,
                        reach: None,
                        floor: false,
                    }));
                    operations.push(EffectOperation::StageActors(approach(self.step.length())));
                }
            }
            85 => {
                // Q12 scale extent * 0x3000 / 1000, drawn at factors 0xa00, 0x1000 and 0x400.
                operations.push(EffectOperation::Mesh(flash(
                    EffectAnchor::saved(TARGET_POINT),
                    self.wide() as f32 * 12288.0 / 1000.0,
                    &[2560.0, 4096.0, 1024.0],
                )));
                operations.push(shake(&[
                    340.0, 0.0, 340.0, 0.0, 340.0, 0.0, 340.0, 0.0, 340.0, 0.0,
                ]));
            }
            LAUNCH_AGE => {
                operations.push(EffectOperation::Mesh(exp_2(
                    &mut context.random,
                    self.wide(),
                )));
                for index in 0..3 {
                    operations.push(EffectOperation::Mesh(exp_3(
                        &mut context.random,
                        self.wide(),
                        index,
                    )));
                }
                let launch = launch(&mut context.random);
                operations.push(EffectOperation::StageActors(launch.flight));
                self.landing = launch
                    .landing
                    .map(|(landing, recipe)| (LAUNCH_AGE + landing, recipe));
                operations.push(sound(LAUNCH_SOUND, EffectAnchor::saved(TARGET_POINT)));
            }
            _ => {}
        }
        if let Some((landing, recipe)) =
            self.landing.as_ref().filter(|(landing, _)| *landing == age)
        {
            operations.push(EffectOperation::StageActors(recipe.clone()));
            operations.push(shake(&landing_shake(landing - LAUNCH_AGE)));
        }
        if (12..62).contains(&age) {
            let lines: Vec<_> = (0..6).map(|_| line(&mut context.random, age)).collect();
            operations.push(EffectOperation::Lines(LineRecipe {
                space: LineSpace::Anchor {
                    anchor: GLOW_POINT,
                    follow: true,
                },
                ..LineRecipe::new(GLOW_POINT, lines.into())
            }));
        }
        if (68..71).contains(&age) {
            let born = streak::streaks(&mut context.random, &STREAKS, 7);
            if age < 70 {
                // The glow point moves the center of every live streak until age 70.
                let polygons = born
                    .iter()
                    .map(|frames| {
                        streak::polygon(0, frames.get(..(70 - age) as usize).unwrap_or(frames))
                    })
                    .collect();
                operations.push(streak::pool(GLOW_POINT, true, polygons));
                self.streaks
                    .extend(born.into_iter().map(|frames| (age, frames)));
            } else {
                operations.push(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(STREAK_POINT),
                    anchor: GLOW_POINT,
                });
                let held = self
                    .streaks
                    .iter()
                    .map(|(birth, frames)| frames.get((70 - birth) as usize..).unwrap_or(&[]))
                    .chain(born.iter().map(Vec::as_slice))
                    .filter(|frames| !frames.is_empty())
                    .map(|frames| streak::polygon(0, frames))
                    .collect();
                operations.push(streak::pool(EffectAnchor::saved(STREAK_POINT), false, held));
            }
        }
        if (89..95).contains(&age) {
            for _ in 0..12 {
                operations.extend(
                    rock(&mut context.random, self.wide(), self.target_height)
                        .map(EffectOperation::Mesh),
                );
            }
        }
        operations.extend(FINAL_HEAVEN_FLASHES.operations(age, &mut context.random));
        let mut effect = context.branch(None, 0);
        effect.start_all(operations)?;
        Ok(Flow::until(age >= 125))
    }
}

/// Darkens the stage to Q12 `0x800` in sixteen frames, holds and lightens it from age 117 by `0x100` per frame.
const DARKNESS: StageRamp = StageRamp {
    delay: 0,
    rise_step: 128 << 16,
    rise_frames: 16,
    hold: 0x800,
    fall_age: 117,
    fall_from: 0x800 << 16,
    fall_step: 0x100 << 16,
};

/// Defines the camera-facing glow at the fist for ages 12..=88.
///
/// The Q12 scale grows by `0x96` per frame through age 17, then adds
/// `sin(phase) * 240 >> 12` with phase steps of `0x17c` through age 67, then
/// loses an eighth each frame. From age 84 the color mixes toward black by
/// `(age - 84) * 0x400`. The view offset `-(scale >> 4)` moves it toward the camera.
fn glow() -> MeshRecipe {
    let mut scale = 0.0_f32;
    let mut phase = 0.0_f32;
    let samples: Vec<MeshSample> = (12..89_u32)
        .map(|age| {
            let mix = age.saturating_sub(84) as f32 * 1024.0 / 4096.0;
            let sample = MeshSample {
                display_mix: Vec4::new(0.0, 0.0, 0.0, mix.min(1.0)),
                radial: -(scale / 16.0).floor() * BATTLE_SCALE,
                ..MeshSample::scaled(scale / 4096.0)
            };
            if age < 18 {
                scale += 150.0;
            } else if age < 68 {
                scale += (angle(phase).sin() * 240.0).floor();
                phase += 380.0;
            } else {
                scale = (scale - (scale / 8.0).floor()).max(0.0);
            }
            sample
        })
        .collect();
    MeshRecipe {
        mesh: MeshAssetId(GLOW),
        anchor: GLOW_POINT,
        motion: Some(MeshMotion::Camera),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds an inward line born at owner age `age` that seeks the fist.
///
/// The line's head starts `age * 9 + 350 + (0..239)` native units from the fist
/// along a random direction and draws on its birth frame. On each frame the
/// line points from the head away from the current fist position by its length
/// `210 + (0..99)`; then the head moves toward the fist by
/// `(age >> 1) + 22 + (0..25)` and the length shrinks by a step of
/// `(age >> 1) + 16 + (0..15)` that grows by an eighth each frame. The line
/// ends after a frame whose length is negative, whose head lies within 60 of
/// the fist or whose distance to the fist grew. Its flat raw color is
/// `(0x20, 0x38 + g, 0x20)`, where `g` starts at `(age >> 1) + 10 + (0..55)` and
/// rises by one per frame.
fn line(random: &mut SmallRng, age: u32) -> LineSegment {
    // Each native axis draws (random & 0xfff) - 0x800; the vector then normalizes.
    let direction = Vec3::new(
        (random.random_range(0..0x1000) - 0x800) as f32,
        (random.random_range(0..0x1000) - 0x800) as f32,
        (random.random_range(0..0x1000) - 0x800) as f32,
    )
    .normalize_or(Vec3::X);
    let half = (age >> 1) as i32;
    let distance = (age * 9 + 350) as f32 + random.random_range(0..240) as f32;
    let mut length = 210 + random.random_range(0..100);
    let mut shrink = half + 16 + random.random_range(0..16);
    let speed = (half + 22 + random.random_range(0..26)) as f32 * BATTLE_SCALE;
    let mut green = half + 10 + random.random_range(0..56);
    let mut steps = Vec::new();
    while steps.len() < 4096 {
        let color = color::flat_rgb(IVec3::new(32, 0x38 + green, 32));
        steps.push(LineStep {
            length: length as f32 * BATTLE_SCALE,
            speed,
            colors: [color, color],
        });
        // The frame with a negative length draws before the line ends.
        if length < 0 {
            break;
        }
        length -= shrink;
        shrink += shrink >> 3;
        green += 1;
    }
    LineSegment {
        delay: 0,
        path: LinePath::Seek(LineSeek {
            start: direction * distance * BATTLE_SCALE,
            steps: steps.into(),
            // Native distance 60 converts by 0.01.
            stop: 0.6,
        }),
    }
}

/// Defines Tifa's approach to the target for ages 84..=124.
///
/// Tifa keeps her facing and moves by `step` world units along the step frame's
/// +Z axis on each of ages 84, 85 and 86; she holds the end position through
/// age 124.
fn approach(step: f32) -> StageRecipe {
    let stand = |ticks, steps: f32| StagePhase {
        ticks,
        slide: ScalarCurve {
            start: step * steps,
            ..ScalarCurve::ZERO
        },
        ..StagePhase::HOLD
    };
    StageRecipe {
        selection: StageSelection::Actors(&TIFA),
        coincident: StageCoincident::Exclude,
        follow: StageFollow::Off,
        anchor: EffectAnchor::frame(STEP_FRAME, Vec3::ZERO),
        origin: StageOrigin::Birth,
        rotation: Quat::IDENTITY,
        hinge: StageHinge {
            slide_axis: Vec3::Z,
            ..StageHinge::DEFAULT
        },
        phases: Cow::Owned(vec![stand(1, 1.0), stand(1, 2.0), stand(39, 3.0)]),
    }
}

/// Returns the top-down view of the arena capture below the target.
///
/// The view maps the frame-local native point `p` to `M * p + (0, 0, 0x200)`
/// with `M = R * diag(s, 1 / 0x1000, s)`, where `s = trunc(0x1000 / k) / 0x1000`
/// for `k = trunc(2 * extent / 0x80)`: the 128-pixel image width spans `2 * extent`
/// native units at that scale. `R` is the native rotation `Rx(0x400)` when Tifa
/// faces native yaw `0x800` and `Rx(0x400) * Ry(0x800)` otherwise, so the image
/// turns by a half turn with her facing. The Y scale of one Q12 unit flattens the
/// stage to view depth `0x200`. The projection is the battle field of view at
/// focal length `0x200`, `2 * atan(120 / 512)`, across the image height.
fn capture_view(extent: i32, facing: &Quat) -> CaptureView {
    let k = (2 * extent / 0x80).max(1);
    let scale = Q12(0x1000 / k).to_f32();
    // Bevy yaw y is native yaw -y; the forward vector's heading gives Bevy yaw.
    let forward = *facing * Vec3::Z;
    let yaw = Angle::units_from_radians(-forward.x.atan2(forward.z)).round() as i32;
    let flip = if yaw.rem_euclid(0x1000) == 0x800 {
        1.0
    } else {
        -1.0
    };
    CaptureView::Native {
        anchor: EffectAnchor::frame(CAPTURE_FRAME, Vec3::ZERO),
        matrix: Mat3::from_cols(
            Vec3::new(flip * scale, 0.0, 0.0),
            Vec3::new(0.0, 0.0, Q12(1).to_f32()),
            Vec3::new(0.0, -flip * scale, 0.0),
        ),
        translation: Vec3::new(0.0, 0.0, 512.0),
        fov: 2.0 * (120.0f32 / 512.0).atan(),
    }
}

/// Defines the target's launch from age 89: the flight track, then its landing.
///
/// The target worker draws native pitch speed `168..=347`, roll speed
/// `150..=357`, vertical speed `-(650..=749)` and acceleration `38..=51`.
/// On each launch age `a` from 1 the track height `Y` (relative to the birth
/// placement) adds the speed, the speed adds the acceleration and the
/// acceleration adds its arithmetic sixteenth; pitch and roll add their
/// speeds. While `Y < 0` the first attachment point flies at height `Y` above
/// the root's birth height and the target turns about that point. The first
/// age with `Y >= 0` lands the target: it stands upside down (native pitch
/// `0x800`) at its birth X/Z with its highest model point on the ground,
/// facing native yaw `(pitch speed + roll speed) * 4`. Launch age 31 restores
/// the pose; the shadow and the selection pointer stay hidden throughout.
/// Native `-Y` is the Bevy rise at 0.01; native pitch keeps its sign and
/// native roll and yaw change signs.
struct Launch {
    /// Flight track from age 89 through the age before the landing.
    flight: StageRecipe,
    /// Landing age and landed track through launch age 30; absent when the target lands after age 30.
    landing: Option<(u32, StageRecipe)>,
}

/// Defines the launch age that restores the target.
const LAUNCH_TICKS: u16 = 31;

/// Draws the launch inputs and simulates the target worker.
fn launch(random: &mut SmallRng) -> Launch {
    let pitch_speed = random.random_range(0..0xb4) + 0xa8;
    let roll_speed = random.random_range(0..0xd0) + 0x96;
    let mut speed: i32 = -(random.random_range(0..100) + 0x28a);
    let mut acceleration: i32 = random.random_range(0..0xe) + 0x26;
    let constant = |start| ScalarCurve {
        start,
        ..ScalarCurve::ZERO
    };
    // Launch age 0 keeps the birth pose; the hold bits already hide the shadow and the pointer.
    let mut flight = vec![StagePhase {
        shadow: StageShadow::HiddenWithPointer,
        ..StagePhase::HOLD
    }];
    let (mut height, mut pitch, mut roll) = (0_i32, 0_i32, 0_i32);
    let mut landing = None;
    for age in 1..LAUNCH_TICKS {
        height += speed;
        speed += acceleration;
        acceleration += acceleration >> 4;
        pitch += pitch_speed;
        roll += roll_speed;
        if height >= 0 {
            landing = Some(u32::from(age));
            break;
        }
        flight.push(StagePhase {
            rise: constant(-height as f32 * BATTLE_SCALE),
            level: StageLevel::ROOT,
            center: StageCenter::Attachment(0),
            spin: StageSpin {
                pitch: constant(angle(pitch as f32)),
                roll: constant(-angle(roll as f32)),
                ..StageSpin::NONE
            },
            shadow: StageShadow::HiddenWithPointer,
            ..StagePhase::HOLD
        });
    }
    let recipe = |facing, phases| StageRecipe {
        selection: StageSelection::Actors(&VICTIM),
        coincident: StageCoincident::Seed,
        follow: StageFollow::Off,
        anchor: EffectAnchor::actor(1, PointSelection::Index(0)),
        origin: StageOrigin::Birth,
        rotation: Quat::IDENTITY,
        hinge: StageHinge {
            facing,
            ..StageHinge::DEFAULT
        },
        phases: Cow::Owned(phases),
    };
    let landing = landing.map(|age| {
        // Native yaw y converts to the Bevy rotation Ry(-y); pitch 0x800 is a half turn.
        let yaw = angle(((pitch_speed + roll_speed) * 4) as f32);
        let facing = Quat::from_rotation_y(-yaw) * Quat::from_rotation_x(PI);
        let phases = vec![StagePhase {
            ticks: LAUNCH_TICKS - age as u16,
            level: StageLevel::TOP,
            shadow: StageShadow::HiddenWithPointer,
            ..StagePhase::HOLD
        }];
        (age, recipe(StageFacing::Fixed(facing), phases))
    });
    Launch {
        flight: recipe(StageFacing::Follow, flight),
        landing,
    }
}

/// Returns the landing camera perturbation from landing age `age`.
///
/// The worker alternates view Y `(a & 1) * 300` for six launch ages and
/// writes zero on the next even age; the restoration at launch age 31 clears it.
fn landing_shake(age: u32) -> Vec<f32> {
    let mut values: Vec<f32> = (age..age + 6)
        .take_while(|launch| *launch < u32::from(LAUNCH_TICKS))
        .map(|launch| (launch & 1) as f32 * 300.0)
        .collect();
    values.push(0.0);
    values
}

/// Defines EXP_2 on the ground below the target point for 19 frames.
///
/// With `w` the widened extent, the Q12 scale and step start at `(w << 12) / 0x10c2`; the step loses a
/// sixth each frame. The random native yaw stays fixed. Brightness holds 128
/// through age 12 and falls by 21 per frame after that.
fn exp_2(random: &mut SmallRng, wide: i32) -> MeshRecipe {
    let yaw = Quat::from_rotation_y(-angle(random.random_range(0.0..4096.0)));
    let mut scale = Q12::ratio(wide, 0x10c2).0;
    let mut step = scale;
    let samples: Vec<MeshSample> = (0..19)
        .map(|age| {
            let brightness = if age < 12 { 128 } else { 128 - 21 * (age - 12) };
            let sample = MeshSample {
                transform: Transform::from_rotation(yaw)
                    .with_scale(Vec3::splat(Q12(scale).to_f32())),
                display_mix: color::keep(color::modulation(brightness)),
                ..MeshSample::IDENTITY
            };
            scale += step;
            step -= step / 6;
            sample
        })
        .collect();
    MeshRecipe {
        mesh: MeshAssetId(EXP_2),
        anchor: EffectAnchor::saved(TARGET_POINT).ground(),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Defines the EXP_3 column `index` above the target's ground point for 19 frames.
///
/// With `r = 0..99`, the column rises `index * (r * 4 + 700) + 500 + (0..649)`
/// native units. Its X/Z Q12 scale and step start at `(e << 12) / 0xea6` for
/// `e = w + 100 + index * (r + 100) + (0..199)` for the widened extent `w`; the step loses a sixth each
/// frame. The Y scale stays `0x8f5`. Yaw turns by `0x2e..0x6d` per frame. From
/// age 12 the color mixes toward black by `(0x1000 / 6) * (age - 12)`.
fn exp_3(random: &mut SmallRng, wide: i32, index: i32) -> MeshRecipe {
    let r = random.random_range(0..100);
    let extent = wide + 100 + index * (r + 100) + random.random_range(0..200);
    let height = (index * (r * 4 + 700) + 500 + random.random_range(0..650)) as f32;
    let mut yaw = random.random_range(0..0x1000);
    let spin = random.random_range(0x2e..0x6e);
    let mut scale = Q12::ratio(extent, 0xea6).0;
    let mut step = scale;
    let samples: Vec<MeshSample> = (0..19)
        .map(|age| {
            let mix = if age < 12 {
                0
            } else {
                (0x1000 / 6) * (age - 12)
            };
            let sample = MeshSample {
                transform: Transform::from_translation(Vec3::new(0.0, height * BATTLE_SCALE, 0.0))
                    .with_rotation(Quat::from_rotation_y(-angle(yaw as f32)))
                    .with_scale(Vec3::new(scale as f32, 0x8f5 as f32, scale as f32) / 4096.0),
                display_mix: Vec4::new(0.0, 0.0, 0.0, Q12(mix).to_f32().min(1.0)),
                ..MeshSample::IDENTITY
            };
            scale += step;
            step -= step / 6;
            yaw += spin;
            sample
        })
        .collect();
    MeshRecipe {
        mesh: MeshAssetId(EXP_3),
        anchor: EffectAnchor::saved(TARGET_POINT).ground(),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds a rock carrying the arena image and its ground shadow.
///
/// With `s = w + (w >> 1)` for the widened extent `w`, the rock starts
/// `(-s..s, -(450 + (0..s >> 2)), -s..s)` native units from the target point,
/// whose native height is `target_height`. Native Y velocity
/// starts at `-(380..619)` and acceleration at `24..39`; each frame adds the
/// acceleration and an arithmetic sixteenth of the acceleration to itself. The
/// rock ends after the frame whose native height is below the ground or after
/// its lifetime `12..=21`. Pitch and roll start at the same random angle and
/// turn by `0x60..0x113` and `0x4e..0x115` per frame. The Q12 scale is
/// `ratio * (0x500..0x1aff) >> 12` with Q12 ratios `400 / 600`, `350 / 550` and
/// `550 / 750` for ROCK_1, ROCK_2 and ROCK_3. The shadow is the rock flattened
/// onto the ground in black and turned by that start angle as native yaw; it
/// shrinks by a quarter of the scale per frame over the last four lifetime frames.
fn rock(random: &mut SmallRng, wide: i32, target_height: i32) -> [MeshRecipe; 2] {
    let spread = wide + (wide >> 1);
    let start = IVec3::new(
        random.random_range(0..2 * spread) - spread,
        target_height - (random.random_range(0..(spread >> 2).max(1)) + 450),
        random.random_range(0..2 * spread) - spread,
    );
    let mut height = start.y;
    let mut velocity = -(random.random_range(0..240) + 380);
    let mut acceleration = random.random_range(0..16) + 24;
    let turn = random.random_range(0..0x1000);
    let (mut pitch, mut roll) = (turn, turn);
    // Native yaw y converts to the Bevy rotation Ry(-y).
    let shadow_yaw = Quat::from_rotation_y(-angle(turn as f32));
    let pitch_spin = random.random_range(0x60..0x114);
    let roll_spin = random.random_range(0x4e..0x116);
    let kind = random.random_range(0..3);
    // Q12 ratios 400 / 600, 350 / 550 and 550 / 750, truncated as (n << 12) / d.
    let ratio = [
        Q12::ratio(400, 600).0,
        Q12::ratio(350, 550).0,
        Q12::ratio(550, 750).0,
    ]
    .get(kind)
    .copied()
    .unwrap_or(Q12::ratio(400, 600).0);
    let scale = Q12(ratio).mul(random.random_range(0x500..0x1b00)) as f32;
    let lifetime = random.random_range(12..22);
    let mut flight = Vec::new();
    let mut shadow = Vec::new();
    for age in 0..=lifetime {
        // Native (x, y, z) offsets convert to Bevy (x, -y, -z).
        let position = Vec3::new(start.x as f32, -(height as f32), -start.z as f32) * BATTLE_SCALE;
        flight.push(MeshSample {
            transform: Transform::from_translation(position)
                .with_rotation(Quat::from_euler(
                    EulerRot::XYZ,
                    angle(pitch as f32),
                    0.0,
                    -angle(roll as f32),
                ))
                .with_scale(Vec3::splat(scale / 4096.0)),
            ..MeshSample::IDENTITY
        });
        let shrink = if age < lifetime - 4 {
            scale
        } else {
            scale - (scale / 4.0).floor() * (age - (lifetime - 4)) as f32
        };
        shadow.push(MeshSample {
            transform: Transform::from_translation(Vec3::new(position.x, 0.0, position.z))
                .with_rotation(shadow_yaw)
                .with_scale(Vec3::new(shrink.max(0.0), 1.0, shrink.max(0.0)) / 4096.0),
            display_mix: Vec4::new(0.0, 0.0, 0.0, 1.0),
            ..MeshSample::IDENTITY
        });
        if height > 0 {
            break;
        }
        height += velocity;
        velocity += acceleration;
        acceleration += acceleration >> 4;
        pitch += pitch_spin;
        roll += roll_spin;
    }
    let mesh = MeshAssetId(ROCKS.get(kind).copied().unwrap_or(ROCKS[0]));
    [
        MeshRecipe {
            mesh,
            texture: MeshTexture::Capture(CaptureSlot(0)),
            anchor: EffectAnchor::saved(TARGET_POINT).ground(),
            animation: MeshAnimation::Samples(flight.into()),
            ..MeshRecipe::DEFAULT
        },
        MeshRecipe {
            mesh,
            anchor: EffectAnchor::saved(TARGET_POINT).ground(),
            animation: MeshAnimation::Samples(shadow.into()),
            ..MeshRecipe::DEFAULT
        },
    ]
}
