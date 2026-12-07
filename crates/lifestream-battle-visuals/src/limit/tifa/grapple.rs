//! Defines the target holds, water and meteor meshes of Meteodrive, Dolphin Blow and Meteor Strike.
//!
//! The behaviors play entries `meteodrive` through `meteor_strike` of [`super::TIFA`]. Ages
//! are owner ages in battle frames. Target holds stage the target and every
//! enemy at its X/Z position through [`EffectOperation::StageActors`]; removing
//! a stage restores the actor placement.
//!
//! # Meteodrive (`meteodrive`, returns at 47)
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Hides the target's shadow and selection pointer ([`grip_hold`]) |
//! | 1 | Captures the turn frame at the fist in world axes; the target's attachment 10 follows the grip while the target turns about world X by a fourteenth of its attachment angle per frame through age 14 and holds ([`flip`]) |
//! | 36 | Sound `0xe7` |
//! | 42 | RING_2 below the grip; sound `0x14` |
//! | 42, 43 | Six HIT_2 around the grip each |
//! | 43..=46 | View Y alternates 160 and 0 |
//! | 47 | Restores the target |
//!
//! # Dolphin Blow (`dolphin_blow`, returns at 23)
//!
//! | Age | Operations |
//! | --- | --- |
//! | 9, 10, 12, 15, 16, 18 | HIT_3 at native heights 200, 600, 900, 1100, 1500 and 2000 above the target |
//! | 10 | The embedded water dolphin ([`super::water`]), WATER_1 and WATER_2 in front of Tifa; sound `0x196` |
//!
//! The water extent is `clamp(tifa_extent + 50, 256, 1600)`; the meshes sit
//! `extent * 300 / 256` native units in front of model point 1. Meteor Strike's
//! meshes use `min(target_extent + 680, 1900)`; Meteodrive's ring and hits use
//! `target_extent + 0x140`. Ages 10..=13 also start 18 water sprites each; their
//! sprite request has no bound table, so they draw nothing and Lifestream does
//! not start them.
//!
//! # Meteor Strike (`meteor_strike`, returns at 60)
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Saves the target's placement and starts the target track ([`carry`]); the target waits through age 7 |
//! | 8 | Saves the target point; the target's lowest model point follows the grip |
//! | 9, 31 | Sounds `0x15` and `0x21` |
//! | 19..=44 | The target's yaw follows Tifa's parallel motion track |
//! | 31..=35 | Tifa and the target rise by 840 native units per frame |
//! | 45 | METEO_1 ahead of the target along its live direction toward the saved placement ([`meteor`]); the target falls upside down onto its position in five frames |
//! | 48..=56 | Tifa falls by 466 native units per frame |
//! | 49..=56 | View Y alternates 250 and 0 |
//! | 50 | Two counterrotating EXP_1 and SONIC_1 on the ground; sound `0xfa` |
//! | 50..=59 | The target stands upside down on its highest model point and spins by native yaw `(60 - age) * 0x80` per frame |
//! | 51..=59, odd | RING_2 rising above the target |
//! | 60 | Restores Tifa and the target |
//!
//! # Differences from the original
//!
//! - METEO_1 measures the height between the lowest and the highest model point
//!   of the target alone; the original takes these bounds over the target and
//!   every enemy at its X/Z position. The target track uses the same bounds.

use super::{angle, flash, shake, sound, water, ActorFlashes, FIST, HIT_2, TARGET};
use super::{EXP_1, METEO_1, RING_2, SONIC_1, WATER, WATER_1, WATER_2, WATER_GLOW};
use crate::native::{native, native_trunc};
use lifestream_battle::authoring::color;
use lifestream_fixed::Q12;

use lifestream_battle::authoring::{
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ActorSlot, AimRecipe, AnchorSlot, EffectAnchor, EffectOperation, FollowPhase, FrameHeading,
        FrameRecipe, FrameSlot, MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample,
        PointSelection, ScalarCurve, SpanAxis, SpriteAssetId, SpriteChoice, SpriteRecipe,
        SpriteScale, StageCenter, StageCoincident, StageFollow, StageHinge, StageLevel,
        StageOrigin, StagePhase, StageRecipe, StageSelection, StageShadow, StageSpin, StageYaw,
    },
    BATTLE_SCALE,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};
use std::{borrow::Cow, f32::consts::PI};

const METEODRIVE_SOUND: u16 = 0xe7;
const RING_SOUND: u16 = 0x14;
const WATER_SOUND: u16 = 0x196;
const GRIP_SOUND: u16 = 0x15;
const JUMP_SOUND: u16 = 0x21;
const EXPLOSION_SOUND: u16 = 0xfa;

/// Selects the acting actor for staging.
static TIFA: [ActorSlot; 1] = [ActorSlot(0)];

/// Selects the target for staging.
static VICTIM: [ActorSlot; 1] = [ActorSlot(1)];

/// Returns the native size of bound actor `slot` (0 Tifa, 1 the target): world extent times 100.
fn extent(context: &EffectContext, slot: usize) -> i32 {
    context
        .actor_points
        .get(slot)
        .cloned()
        .flatten()
        .map_or(0, |point| (point.extent / BATTLE_SCALE).round() as i32)
}

/// Returns the water extent in native units: `clamp(tifa + 50, 256, 1600)`.
fn water_extent(context: &EffectContext) -> f32 {
    (extent(context, 0) + 50).clamp(256, 1600) as f32
}

/// Returns Meteor Strike's mesh extent in native units: `min(target + 680, 1900)`.
fn meteor_extent(context: &EffectContext) -> f32 {
    (extent(context, 1) + 680).min(1900) as f32
}

/// Defines Meteor Strike's rise per frame in world units: native 840 times 0.01.
const RISE: f32 = 8.4;

/// Defines Meteor Strike's fall per frame in world units: native 466 times 0.01.
const FALL: f32 = 4.66;

/// Plays Meteodrive.
#[derive(Clone)]
pub(super) struct Meteodrive;

/// Lists the actor flashes of [`Meteodrive`].
const METEODRIVE_FLASHES: ActorFlashes = ActorFlashes {
    ages: &[34],
    sparks: &[0x17],
};

impl EffectBehavior for Meteodrive {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let target_extent = extent(context, 1) as f32;
        let mut operations = Vec::new();
        match age {
            0 => operations.push(EffectOperation::StageActors(grip_hold())),
            1 => {
                operations.push(EffectOperation::CaptureFrame(FrameRecipe {
                    slot: FrameSlot(0),
                    origin: FIST,
                    axes: Vec3::ONE,
                    heading: FrameHeading::Direction(Vec3::Z),
                    offset: Vec3::ZERO,
                    reach: None,
                    floor: false,
                }));
                operations.push(EffectOperation::StageActors(flip(turn_step(context)?)));
            }
            36 => operations.push(sound(METEODRIVE_SOUND, FIST)),
            42 => {
                // RING_2 scale and step: ((extent + 0x140) * 0x1000 / 900) >> 2.
                let scale = ((target_extent + 320.0) * 4096.0 / 900.0 / 4.0).floor();
                operations.push(EffectOperation::Mesh(ring(
                    FIST.ground(),
                    0.0,
                    scale,
                    scale,
                    None,
                    10,
                    6,
                )));
                operations.push(sound(RING_SOUND, FIST));
            }
            43 => operations.push(shake(&[160.0, 0.0, 160.0, 0.0])),
            _ => {}
        }
        if matches!(age, 42 | 43) {
            // Spread r = extent + 0x140; Q12 scale max(r / 2, 0x140) * 16 * (0x800..0x11ff) >> 12.
            let spread = target_extent + 320.0;
            let size = (spread / 2.0).max(320.0) * 16.0;
            for _ in 0..6 {
                let offset = Vec2::new(
                    context.random.random_range(-spread..spread),
                    context.random.random_range(0.0..spread),
                ) * BATTLE_SCALE;
                operations.push(EffectOperation::Sprite(SpriteRecipe {
                    assets: SpriteChoice::Fixed(SpriteAssetId(HIT_2)),
                    anchor: FIST.ground(),
                    offset,
                    scale: SpriteScale::UniformRange {
                        min: size * 2048.0 / 4096.0 / 4096.0,
                        max: size * 4607.0 / 4096.0 / 4096.0,
                    },
                    ..SpriteRecipe::DEFAULT
                }));
            }
        }
        operations.extend(METEODRIVE_FLASHES.operations(age, &mut context.random));
        let mut effect = context.branch(None, 0);
        effect.start_all(operations)?;
        Ok(Flow::until(age >= 47))
    }
}

/// Selects Meteodrive's grip: the fist's native local `(0, 0, -100)` moved a quarter toward model point `0x1c`.
///
/// The native offset converts to Bevy `(x, -y, -z) * 0.01` in the joint frame.
const MAGNET: StageFollow = StageFollow::Blend {
    from: EffectAnchor::actor_local(0, PointSelection::Index(0x20), Vec3::new(0.0, 0.0, 1.0)),
    to: EffectAnchor::actor(0, PointSelection::Index(0x1c)),
    weight: 0.25,
};

/// Defines Meteodrive's age-0 hold, which hides the target's shadow before the turn starts.
fn grip_hold() -> StageRecipe {
    StageRecipe {
        selection: StageSelection::Actors(&VICTIM),
        coincident: StageCoincident::Seed,
        follow: StageFollow::Off,
        anchor: EffectAnchor::INVOCATION,
        origin: StageOrigin::Birth,
        rotation: Quat::IDENTITY,
        hinge: StageHinge::DEFAULT,
        phases: Cow::Owned(vec![StagePhase {
            shadow: StageShadow::HiddenWithPointer,
            ..StagePhase::HOLD
        }]),
    }
}

/// Returns Meteodrive's per-frame turn about world X in radians.
///
/// With the target's attachment 10 at native offset `(_, dy, dz)` from its
/// root (`dz = -1` when zero), the turn angle is the angle between `(0, dy, dz)`
/// and native down `(0, 1, 0)` about the axis `(-dz, 0, 0)`. When Tifa's
/// offset `e` from the target root has `e.y * dy + e.z * dz < 1`, the axis
/// flips and the angle becomes `0x1000 - angle`. The step is `angle / 14`,
/// truncated. A native turn about native X is the same turn about Bevy X,
/// because Bevy flips native Y and Z together.
fn turn_step(context: &EffectContext) -> Result<f32> {
    let point = |slot: usize| {
        context
            .actor_points
            .get(slot)
            .cloned()
            .flatten()
            .context("meteodrive requires the bound actors' placement")
    };
    let (tifa, target) = (point(0)?, point(1)?);
    let attachment = target
        .attachments
        .get(10)
        .cloned()
        .flatten()
        .context("meteodrive requires the target's attachment 10")?;
    let mut offset = native_trunc(attachment - target.placement);
    if offset.z == 0 {
        offset.z = -1;
    }
    let lever = Vec2::new(offset.y as f32, offset.z as f32);
    let mut angle = Q12::from_f32_trunc(lever.y.abs().atan2(lever.x) / (2.0 * PI)).0;
    let mut axis = -(offset.z.signum() as f32);
    let reach = native(tifa.placement - target.placement);
    if reach.y * offset.y + reach.z * offset.z < 1 {
        axis = -axis;
        angle = 0x1000 - angle;
    }
    Ok(axis * (angle / 14) as f32 * 2.0 * PI / 4096.0)
}

/// Defines Meteodrive's target turn about the live grip by `step` radians per frame about world X.
///
/// The target's attachment 10 starts at the grip and follows it every frame;
/// the target turns about that point. Local ages 0..=13 (owner ages 1..=14)
/// add the step ([`turn_step`]); the hold lasts through owner age 46. The
/// enemies at the target's X/Z position receive its poses.
fn flip(step: f32) -> StageRecipe {
    let turn = |ticks, angle| StagePhase {
        ticks,
        angle,
        center: StageCenter::Attachment(10),
        follow: FollowPhase::Track,
        shadow: StageShadow::HiddenWithPointer,
        ..StagePhase::HOLD
    };
    StageRecipe {
        selection: StageSelection::Actors(&VICTIM),
        coincident: StageCoincident::Seed,
        follow: MAGNET,
        anchor: EffectAnchor::frame(0, Vec3::ZERO),
        origin: StageOrigin::Moved,
        rotation: Quat::IDENTITY,
        hinge: StageHinge {
            slide_axis: Vec3::Y,
            ..StageHinge::DEFAULT
        },
        phases: Cow::Owned(vec![
            turn(
                14,
                ScalarCurve {
                    start: step,
                    linear: step,
                    quadratic: 0.0,
                },
            ),
            turn(
                32,
                ScalarCurve {
                    start: 14.0 * step,
                    ..ScalarCurve::ZERO
                },
            ),
        ]),
    }
}

/// Plays Dolphin Blow.
#[derive(Clone)]
pub(super) struct DolphinBlow;

/// Lists the actor flashes of [`DolphinBlow`].
const DOLPHIN_BLOW_FLASHES: ActorFlashes = ActorFlashes {
    ages: &[10, 16],
    sparks: &[0x17],
};

impl EffectBehavior for DolphinBlow {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut operations = Vec::new();
        if age == 10 {
            let distance = (water_extent(context) * 300.0 / 256.0).floor() * BATTLE_SCALE;
            operations.push(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(0),
                origin: EffectAnchor::actor(0, PointSelection::Index(1)).ground(),
                axes: Vec3::ONE,
                heading: FrameHeading::Facing,
                offset: Vec3::new(0.0, 0.0, distance),
                reach: None,
                floor: false,
            }));
            operations.extend(
                water::clips(
                    water_extent(context) as i32,
                    distance,
                    EffectAnchor::frame(0, Vec3::ZERO),
                    WATER,
                    WATER_GLOW,
                )
                .map(EffectOperation::Mesh),
            );
            operations.extend(water(water_extent(context)).map(EffectOperation::Mesh));
            operations.push(sound(WATER_SOUND, EffectAnchor::frame(0, Vec3::ZERO)));
        }
        // HIT_3 births at native heights -200, -600, -900, -1100, -1500 and -2000.
        let column = [
            (9, 200.0),
            (10, 600.0),
            (12, 900.0),
            (15, 1100.0),
            (16, 1500.0),
            (18, 2000.0),
        ];
        if let Some((_, height)) = column.iter().find(|(birth, _)| *birth == age) {
            let jitter = Vec2::new(
                context.random.random_range(-250.0..250.0),
                context.random.random_range(-250.0..250.0),
            );
            operations.push(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(1),
                origin: EffectAnchor::actor(1, PointSelection::Attachment(0)).ground(),
                axes: Vec3::ONE,
                heading: FrameHeading::Direction(Vec3::Z),
                // Native (x, -height, z) converts to Bevy (x, height, -z).
                offset: Vec3::new(jitter.x, *height, -jitter.y) * BATTLE_SCALE,
                reach: None,
                floor: false,
            }));
            // Q12 scale ((0..0x3ff) + 0xd00) * 0x999 >> 12.
            let scale = (context.random.random_range(0..0x400) + 0xd00) as f32 * Q12(2457).to_f32();
            operations.push(EffectOperation::Mesh(flash(
                EffectAnchor::frame(1, Vec3::ZERO),
                scale,
                &[512.0, 1280.0, 4096.0, 1024.0, 256.0],
            )));
        }
        operations.extend(DOLPHIN_BLOW_FLASHES.operations(age, &mut context.random));
        let mut effect = context.branch(None, 0);
        effect.start_all(operations)?;
        Ok(Flow::until(age >= 23))
    }
}

/// Defines WATER_1 and WATER_2 at the water frame for 21 frames.
///
/// WATER_1's Y scale starts at `(extent << 12) / 750` and adds `-y0 / 24` each
/// frame. Its X/Z scale and step start at a third of that; the step loses an
/// eighth each frame. WATER_2's uniform scale and step start at
/// `(extent << 12) / 1350` with the same decay. Brightness holds 128 through
/// age 14 and falls by `128 / 6 = 21` per frame after that.
fn water(extent: f32) -> [MeshRecipe; 2] {
    let extent = extent as i32;
    let fade = |age: i32| {
        let brightness = if age < 14 { 128 } else { 128 - 21 * (age - 14) };
        color::keep(color::modulation(brightness))
    };
    let column_height = Q12::ratio(extent, 750).0;
    let mut column = (column_height / 3, column_height / 3, column_height);
    let column_step = -(column_height / 24);
    let mut splash = (Q12::ratio(extent, 1350).0, Q12::ratio(extent, 1350).0);
    let mut columns = Vec::new();
    let mut splashes = Vec::new();
    for age in 0..21 {
        columns.push(MeshSample {
            transform: Transform::from_scale(
                Vec3::new(column.0 as f32, column.2 as f32, column.0 as f32) / 4096.0,
            ),
            display_mix: fade(age),
            ..MeshSample::IDENTITY
        });
        splashes.push(MeshSample {
            display_mix: fade(age),
            ..MeshSample::scaled(Q12(splash.0).to_f32())
        });
        column.0 += column.1;
        column.1 -= column.1 >> 3;
        column.2 += column_step;
        splash.0 += splash.1;
        splash.1 -= splash.1 >> 3;
    }
    [(WATER_1, columns), (WATER_2, splashes)].map(|(mesh, samples)| MeshRecipe {
        mesh: MeshAssetId(mesh),
        anchor: EffectAnchor::frame(0, Vec3::ZERO),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Supplies the Meteor Strike behavior value that each invocation clones.
pub(super) static METEOR_STRIKE: MeteorStrike = MeteorStrike { drop: 0.0 };

/// Plays Meteor Strike.
#[derive(Clone, Copy)]
pub(super) struct MeteorStrike {
    /// Behavior-owned height in Bevy world units from the target's lowest to its highest model point, set at age 0.
    drop: f32,
}

/// Identifies the slot holding the target point saved at age 8.
const METEOR_POINT: usize = 0;

/// Identifies the slot holding the target's placement saved at age 0.
const METEOR_HOME: usize = 1;

/// Lists the actor flashes of [`MeteorStrike`].
const METEOR_STRIKE_FLASHES: ActorFlashes = ActorFlashes {
    ages: &[28, 58],
    sparks: &[0x17, 0x10],
};

impl EffectBehavior for MeteorStrike {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut operations = Vec::new();
        match age {
            0 => {
                // The bounds come from the target's standing pose before the carry starts.
                self.drop = context
                    .actor_points
                    .get(1)
                    .cloned()
                    .flatten()
                    .map_or(0.0, |point| point.heights.y - point.heights.x);
                operations.push(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(METEOR_HOME),
                    anchor: EffectAnchor::actor(1, PointSelection::Placement),
                });
                operations.push(EffectOperation::StageActors(carry()));
            }
            8 => operations.push(EffectOperation::CaptureAnchor {
                slot: AnchorSlot(METEOR_POINT),
                anchor: TARGET,
            }),
            9 => operations.push(sound(GRIP_SOUND, FIST)),
            31 => {
                operations.push(sound(JUMP_SOUND, FIST));
                operations.push(EffectOperation::StageActors(jump()));
            }
            45 => operations.push(EffectOperation::Mesh(meteor(
                meteor_extent(context) as i32,
                self.drop,
            ))),
            49 => operations.push(shake(&[250.0, 0.0, 250.0, 0.0, 250.0, 0.0, 250.0, 0.0])),
            50 => {
                let extent = meteor_extent(context);
                operations
                    .extend(explosion(&mut context.random, extent).map(EffectOperation::Mesh));
                operations.push(sound(
                    EXPLOSION_SOUND,
                    EffectAnchor::saved(METEOR_POINT).ground(),
                ));
            }
            _ => {}
        }
        if (51..60).contains(&age) && age % 2 == 1 {
            // Height (extent * ((age - 50) * (190..244) + 290)) / 800 and Q12 scale
            // (extent << 12) / ((220..519) + (age - 50) * (0..24)) >> 2 in native units.
            let since = (age - 50) as f32;
            let height = meteor_extent(context)
                * (since * context.random.random_range(190.0..245.0) + 290.0)
                / 800.0;
            let divisor = context.random.random_range(220.0..520.0)
                + since * context.random.random_range(0.0..25.0);
            let scale = (meteor_extent(context) * 4096.0 / divisor / 4.0).floor();
            operations.push(EffectOperation::Mesh(ring(
                EffectAnchor::saved(METEOR_POINT).ground(),
                height,
                scale,
                scale,
                Some(5.0),
                10,
                4,
            )));
        }
        operations.extend(METEOR_STRIKE_FLASHES.operations(age, &mut context.random));
        let mut effect = context.branch(None, 0);
        effect.start_all(operations)?;
        Ok(Flow::until(age >= 60))
    }
}

/// Defines the axes that move actors along world Y by the slide value.
const LIFT: StageHinge = StageHinge {
    slide_axis: Vec3::Y,
    ..StageHinge::DEFAULT
};

/// Defines a phase of `ticks` frames whose slide in world units is linear in its age.
const fn phase(ticks: u16, start: f32, linear: f32) -> StagePhase {
    StagePhase {
        ticks,
        angle: ScalarCurve::ZERO,
        slide: ScalarCurve {
            start,
            linear,
            quadratic: 0.0,
        },
        ..StagePhase::HOLD
    }
}

/// Defines Tifa's jump: up by [`RISE`] per frame on ages 31..=35, down by [`FALL`] on 48..=56.
fn jump() -> StageRecipe {
    let top = RISE * 5.0;
    StageRecipe {
        selection: StageSelection::Actors(&TIFA),
        coincident: StageCoincident::Exclude,
        follow: StageFollow::Off,
        anchor: EffectAnchor::actor(0, PointSelection::Index(0)),
        origin: StageOrigin::Birth,
        rotation: Quat::IDENTITY,
        hinge: LIFT,
        phases: Cow::Owned(vec![
            phase(5, RISE, RISE),
            phase(12, top, 0.0),
            phase(9, top - FALL, -FALL),
            phase(3, top - FALL * 9.0, 0.0),
        ]),
    }
}

/// Defines Meteor Strike's target track from owner age 0 through 59.
///
/// | Ages | Target pose |
/// | --- | --- |
/// | 0..=7 | Birth pose; the shadow and the selection pointer hide from age 0 |
/// | 8..=44 | The lowest model point follows the grip, native local `(0, 0, -100)` of Tifa's fist |
/// | 19..=44 | The yaw follows Tifa's parallel motion track |
/// | 45..=49 | Upside down (native pitch `0x800`), moves to its birth X/Z and native Y zero in five equal steps, raised by its highest model point above its placement |
/// | 50..=59 | Stands upside down on its highest model point at its birth X/Z; yaw adds `(60 - age) * 0x80` per frame |
///
/// The grip samples Tifa's points of the preceding frame, so the target adds
/// Tifa's rise of this frame on ages 31..=35; on age 30 the original already
/// lifts it by that amount. The return step is the age-44 difference over five
/// frames, so the grip offset and the lowest point's height fade with it.
/// The enemies at the target's X/Z position receive its poses.
fn carry() -> StageRecipe {
    let constant = |start| ScalarCurve {
        start,
        ..ScalarCurve::ZERO
    };
    let held = |ticks, yaw, rise| StagePhase {
        ticks,
        rise: constant(rise),
        level: StageLevel {
            bottom: constant(-1.0),
            ..StageLevel::NONE
        },
        follow: FollowPhase::Track,
        yaw,
        shadow: StageShadow::HiddenWithPointer,
        ..StagePhase::HOLD
    };
    // Native pitch 0x800 is a half turn about local X with the same sign in Bevy axes.
    let upside = StageSpin {
        pitch: constant(PI),
        ..StageSpin::NONE
    };
    let mut phases = vec![
        StagePhase {
            ticks: 8,
            home: constant(1.0),
            shadow: StageShadow::HiddenWithPointer,
            ..StagePhase::HOLD
        },
        held(11, StageYaw::Facing, 0.0),
        held(11, StageYaw::Parallel, 0.0),
        held(6, StageYaw::Parallel, RISE),
        held(9, StageYaw::Parallel, 0.0),
        StagePhase {
            ticks: 5,
            home: ScalarCurve {
                start: 0.2,
                linear: 0.2,
                quadratic: 0.0,
            },
            level: StageLevel {
                top: constant(1.0),
                bottom: ScalarCurve {
                    start: -0.8,
                    linear: 0.2,
                    quadratic: 0.0,
                },
                // The return aims at native Y zero, so the birth height fades with the step.
                placement: ScalarCurve {
                    start: 0.8,
                    linear: -0.2,
                    quadratic: 0.0,
                },
                ..StageLevel::NONE
            },
            spin: upside.clone(),
            follow: FollowPhase::Release,
            yaw: StageYaw::Latched,
            shadow: StageShadow::HiddenWithPointer,
            ..StagePhase::HOLD
        },
    ];
    let mut spin = 0;
    for age in 50..60 {
        // Native yaw adds (60 - age) * 0x80; Bevy Y rotation negates native yaw.
        spin += (60 - age) * 0x80;
        phases.push(StagePhase {
            home: constant(1.0),
            level: StageLevel::TOP,
            spin: StageSpin {
                yaw: constant(-angle(spin as f32)),
                ..upside.clone()
            },
            yaw: StageYaw::Latched,
            shadow: StageShadow::HiddenWithPointer,
            ..StagePhase::HOLD
        });
    }
    StageRecipe {
        selection: StageSelection::Actors(&VICTIM),
        coincident: StageCoincident::Seed,
        follow: StageFollow::Point(EffectAnchor::actor_local(
            0,
            PointSelection::Index(0x20),
            Vec3::new(0.0, 0.0, 1.0),
        )),
        anchor: EffectAnchor::INVOCATION,
        origin: StageOrigin::Moved,
        rotation: Quat::IDENTITY,
        hinge: StageHinge::DEFAULT,
        phases: Cow::Owned(phases),
    }
}

/// Defines METEO_1 ahead of the falling target for six frames.
///
/// On each frame the mesh's native +Y axis (Bevy local -Y) turns onto the
/// unit direction `d` from the target's live placement `T` toward its
/// placement saved at age 0. The mesh sits at `T + L * d`, lowered by `drop`
/// world units, the height from the target's lowest to its highest model point
/// (native `max - min`, Y down). `L = (extent / 3) << 1` native units; the Q12
/// scale is `(extent << 12) / 0x348`.
fn meteor(extent: i32, drop: f32) -> MeshRecipe {
    let scale = Q12::ratio(extent, 0x348).to_f32();
    let lead = ((extent / 3) << 1) as f32 * BATTLE_SCALE;
    let sample = MeshSample {
        transform: Transform::from_translation(Vec3::new(0.0, -lead, 0.0))
            .with_scale(Vec3::splat(scale)),
        ..MeshSample::IDENTITY
    };
    MeshRecipe {
        mesh: MeshAssetId(METEO_1),
        anchor: EffectAnchor::actor(1, PointSelection::Placement),
        motion: Some(MeshMotion::Aim(AimRecipe {
            target: EffectAnchor::saved(METEOR_HOME),
            axis: SpanAxis::NegativeY,
            offset: Vec3::new(0.0, -drop, 0.0),
        })),
        animation: MeshAnimation::Samples(vec![sample; 6].into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Defines the two counterrotating EXP_1 and SONIC_1 on the ground below the saved target point.
///
/// The Q12 scales start at `extent << 12` divided by `0xa8c`, `0xce4` and
/// `0xd3e`; scale and yaw steps lose a sixth each frame. EXP_1's Y scale is
/// its X scale plus a quarter. Yaw steps are `0x106..0x1b9` in opposite
/// directions. Brightness holds 128 through age 12 and falls by 21 per frame
/// through age 18. Native yaw around the downward axis turns the opposite way
/// around Bevy's upward Y.
fn explosion(random: &mut SmallRng, extent: f32) -> [MeshRecipe; 3] {
    let first = (
        random.random_range(0..0x1000),
        random.random_range(0x106..0x1ba),
    );
    let second = (
        random.random_range(0..0x1000),
        -random.random_range(0x106..0x1ba),
    );
    [
        spin_clip(EXP_1, extent, 0xa8c, first, true),
        spin_clip(EXP_1, extent, 0xce4, second, true),
        spin_clip(SONIC_1, extent, 0xd3e, (0, 0), false),
    ]
}

/// Defines a 19-frame Meteor Strike explosion clip of `mesh`.
///
/// `divisor` sets the starting Q12 scale `(extent << 12) / divisor`; `turn`
/// holds the native starting yaw and yaw step. A `tall` clip adds a quarter of
/// its scale to Y.
fn spin_clip(mesh: usize, extent: f32, divisor: i32, turn: (i32, i32), tall: bool) -> MeshRecipe {
    let mut scale = Q12::ratio(extent as i32, divisor).0;
    let mut step = scale;
    let (mut yaw, mut spin) = turn;
    let samples: Vec<MeshSample> = (0..19)
        .map(|age| {
            let brightness = if age < 12 { 128 } else { 128 - 21 * (age - 12) };
            let height = if tall { scale + (scale >> 2) } else { scale };
            let sample = MeshSample {
                transform: Transform::from_rotation(Quat::from_rotation_y(-angle(yaw as f32)))
                    .with_scale(Vec3::new(scale as f32, height as f32, scale as f32) / 4096.0),
                display_mix: color::keep(color::modulation(brightness)),
                ..MeshSample::IDENTITY
            };
            scale += step;
            step -= step / 6;
            yaw += spin;
            spin -= spin / 6;
            sample
        })
        .collect();
    MeshRecipe {
        mesh: MeshAssetId(mesh),
        anchor: EffectAnchor::saved(METEOR_POINT).ground(),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Defines a RING_2 shock ring at `anchor`, `height` native units above it.
///
/// The Q12 scale starts at `scale` and grows by `step` each frame. A `decay`
/// divisor removes `step / decay` from the step each frame. The ring draws
/// ages `0..=end` and mixes toward black by `(0x1000 / (end - fade)) * (age - fade)` from age `fade`.
fn ring(
    anchor: EffectAnchor,
    height: f32,
    scale: f32,
    step: f32,
    decay: Option<f32>,
    end: i32,
    fade: i32,
) -> MeshRecipe {
    let mut scale = scale;
    let mut step = step;
    let samples: Vec<MeshSample> = (0..=end)
        .map(|age| {
            let mix = if age < fade {
                0
            } else {
                (0x1000 / (end - fade)) * (age - fade)
            };
            let sample = MeshSample {
                transform: Transform::from_translation(Vec3::new(0.0, height * BATTLE_SCALE, 0.0))
                    .with_scale(Vec3::splat(scale / 4096.0)),
                display_mix: Vec4::new(0.0, 0.0, 0.0, Q12(mix).to_f32().min(1.0)),
                ..MeshSample::IDENTITY
            };
            scale += step;
            if let Some(decay) = decay {
                step -= (step / decay).trunc();
            }
            sample
        })
        .collect();
    MeshRecipe {
        mesh: MeshAssetId(RING_2),
        anchor,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}
