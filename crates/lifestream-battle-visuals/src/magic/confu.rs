//! Defines Confu, whose `CONFDAT` figure hovers while `CONFU_1` sheets circle or bounce.
//!
//! [`Confu`] shows the `CONFDAT` figure above a center and starts `CONFU_1`
//! sprite sheets around it. The recipient count selects the center and the
//! sheet family:
//!
//! | Recipients | Center | Sheets |
//! | --- | --- | --- |
//! | One | X/Z of the recipient's first attachment, height of attachment 10 raised by native `0x1c0` | Eight at age 17 that circle the center at native radius `0x460`, turning by `0x55` per frame. |
//! | Several | Recipients' center, native height `-0x620` | Eighteen per age 17..=20 that leave the center outward and bounce on the ground. |
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Captures the center frame with the source's facing. |
//! | 1 | Plays sound `0x19f` at the figure point, native `0x2a0` above the center. |
//! | 2 | Shows the figure at the figure point, turned by a half turn (native yaw `0x800`) from the frame. It descends native 42 per frame through age 16. |
//! | 17 | Plays sound `0x19e` at the center; starts the sheets. |
//! | 42..=57 | The figure rises native 42 per frame and fades out over ages 44..=57. |
//! | 54 | Reveals every result. |
//! | 60 | Returns. |
//!
//! # Sheets
//!
//! A sheet is a yaw-turned plane in the scene, not a camera-facing quad: its
//! basis is native `Ry(yaw)` at Q12 scale `0xaaa`. Each sheet draws 30
//! frames. Raw RGB is `13 * a` (circling) or `17 * a` (bouncing) at the start,
//! 104 on ages up to 20 and `104 - 13 * (a - 21)` on ages 21..=29; rendering
//! doubles raw channels below 128.
//!
//! A circling sheet sits at `center + Ry(yaw) * (0, 0, 0x460)`.
//!
//! A bouncing sheet leaves along a random unit direction `d` with yaw
//! `acos(d.z)` signed by `d.x`. Its X/Z velocity is `trunc(r * d / 16)` for
//! a radius `r` in `0xa80..=0xc3f`, its Y velocity starts at `-309..=-250`
//! and the downward acceleration `0x620 / 24` loses `accel >> 4` after each
//! frame. When the native Y after a move is zero or more, the Y velocity
//! becomes `-329..=-250`, the acceleration grows by `0..=49` and the yaw step
//! becomes `16..=63` with the sign of the yaw. The position is not reflected.
//!
//! # Differences
//!
//! - The game queues the figure's show and hide events at ages 1 and 42; the
//!   auxiliary actor applies them on the following frame, so Lifestream shows
//!   the figure at age 2 and starts its fade at age 44.

use crate::native::{velocity, word, world_float};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Q12Vec2, Q12};

use lifestream_battle::authoring::asset::EffectBlend;

use lifestream_battle::authoring::{
    asset::{EffectAsset, ModelSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorSlot, BasisFrame, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe,
        FrameSlot, ModelAssetId, ModelRecipe, ModelSlot, MotionFacing, MotionPath, MotionPhase,
        ParticleIntegrator, ParticleRecipe, PointSelection, SoundRecipe, SpriteAssetId,
        SpriteBasis, SpriteChoice, SpriteColor, SpriteOrientation, SpritePlayback, SpriteRecipe,
        SpriteScale,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, f32::consts::PI, sync::Arc};

/// Declares the `CONFDAT` figure and the `CONFU_1` sheet.
///
/// The sheet uses descriptor flags `0x6a39`, which select additive blending.
pub(crate) static CONFU: EffectScript = EffectScript {
    name: "confdat",
    assets: &[
        EffectAsset::Model(ModelSource {
            asset: ModelAssetId(0),
            prefix: "ff7/data/battle/confdat",
        }),
        EffectAsset::Sprite(SpriteSource::new(
            0,
            "ff7/data/battle/confu_1.s",
            SpriteTextures::Single("ff7/data/battle/confu_1.tex"),
            SpriteFrames::Range { start: 0, end: 1 },
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&Confu),
};

/// Plays the figure and the sheets and reveals every result at age 54.
#[derive(Clone, Copy)]
struct Confu;

/// Identifies the center frame, which takes the source's facing.
const FRAME: usize = 0;

/// Identifies the saved center in world axes.
const CENTER: usize = 0;

/// Identifies the saved recipient point that supplies the single-recipient center's world X/Z.
const HORIZONTAL: usize = 1;

/// Identifies the saved recipient point that supplies the single-recipient center's world Y.
const HEIGHT: usize = 2;

/// Defines the native height of the multiple-recipient center.
const SPREAD_HEIGHT: i32 = -0x620;

/// Defines the native height of the figure point above the center.
const RAISE: i32 = 0x2a0;

/// Defines the number of sheet draws.
const SHEET_TICKS: usize = 30;

/// Defines the Q12 sheet scale.
const SHEET_SCALE: f32 = Q12(0xaaa).to_f32();

/// Returns the raw sheet RGB at `age` for a sheet that rises by `step` per age through age `last`.
fn raw(age: i32, step: i32, last: i32) -> i32 {
    if age <= last {
        age * step
    } else if age <= 20 {
        104
    } else {
        104 - 13 * (age - 21)
    }
}

/// Converts a native yaw in units of `0x1000` per turn to the Bevy Euler angles of the sheet.
///
/// The `Rx * Ry * Rz` builder with angles `(0, yaw, 0)` is a native Y turn; Bevy Y points opposite.
fn sheet_angles(yaw: i32) -> Vec3 {
    Vec3::new(0.0, -Angle(yaw).radians(), 0.0)
}

/// Builds a sheet that follows native `path` offsets from the center with Bevy Euler `angles` per draw.
fn sheet(path: Vec<Vec3>, angles: Vec<Vec3>, colors: Vec<Vec4>) -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            assets: SpriteChoice::Fixed(SpriteAssetId(0)),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(0),
                ticks: SHEET_TICKS as u16,
            },
            color: SpriteColor::Track(Arc::from(colors)),
            anchor: EffectAnchor::saved(CENTER),
            scale: SpriteScale::uniform(SHEET_SCALE),
            orientation: SpriteOrientation::Track {
                basis: SpriteBasis::Frame(BasisFrame::Anchor),
                angles: Arc::from(angles),
            },
            ..SpriteRecipe::DEFAULT
        },
        integrator: ParticleIntegrator::Path(path.into()),
        ..ParticleRecipe::DEFAULT
    })
}

/// Builds a sheet that circles the center from native yaw `yaw`.
fn circling(yaw: i32) -> EffectOperation {
    let mut path = Vec::with_capacity(SHEET_TICKS);
    let mut angles = Vec::with_capacity(SHEET_TICKS);
    let mut colors = Vec::with_capacity(SHEET_TICKS);
    for age in 0..SHEET_TICKS as i32 {
        let turn = yaw + 0x55 * age;
        let radians = Angle(turn).radians();
        // Native Ry(yaw) * (0, 0, r) is (r sin(yaw), 0, r cos(yaw)).
        let offset = Vec3::new(radians.sin(), 0.0, radians.cos()) * 0x460 as f32;
        path.push(world_float(offset.as_ivec3()));
        angles.push(sheet_angles(turn));
        colors.push(Vec3::splat(color::modulation(raw(age, 13, 7))).extend(1.0));
    }
    sheet(path, angles, colors)
}

/// Builds a sheet that leaves the center outward and bounces on the native ground.
fn bouncing(context: &mut EffectContext) -> EffectOperation {
    let random = &mut context.random;
    let direction = Vec2::new(
        (random.random_range(0..0x1000) - 0x800) as f32,
        (random.random_range(0..0x1000) - 0x800) as f32,
    )
    .normalize_or(Vec2::Y);
    // The angle from native +Z is signed by the cross product's Y, which is d.x.
    let mut yaw = Angle::units_from_radians(direction.y.clamp(-1.0, 1.0).acos()) as i32;
    if direction.x < 0.0 {
        yaw = -yaw;
    }
    let unit = Q12Vec2::from_vec2_trunc(direction).0;
    let radius = 0xa80 + random.random_range(0..0x1c0);
    let mut velocity = IVec3::new(
        Q12(unit.x).mul(radius) / 16,
        -(random.random_range(0..60) + 250),
        Q12(unit.y).mul(radius) / 16,
    );
    let mut accel = -SPREAD_HEIGHT / 24;
    let mut step = 0;
    let mut position = IVec3::new(0, SPREAD_HEIGHT, 0);
    let mut path = Vec::with_capacity(SHEET_TICKS);
    let mut angles = Vec::with_capacity(SHEET_TICKS);
    let mut colors = Vec::with_capacity(SHEET_TICKS);
    for age in 0..SHEET_TICKS as i32 {
        path.push(world_float(position - IVec3::new(0, SPREAD_HEIGHT, 0)));
        angles.push(sheet_angles(yaw));
        colors.push(Vec3::splat(color::modulation(raw(age, 17, 5))).extend(1.0));
        position += velocity;
        velocity.y += accel;
        accel -= accel >> 4;
        yaw = word(yaw + step);
        if position.y >= 0 {
            velocity.y = -(random.random_range(0..80) + 250);
            accel += random.random_range(0..50);
            step = random.random_range(0..48) + 16;
            if yaw < 0 {
                step = -step;
            }
        }
    }
    sheet(path, angles, colors)
}

impl EffectBehavior for Confu {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let single = context.recipients == 1;
        let mut operations = Vec::new();
        if age == 0 {
            let heading = FrameHeading::FacingOf(EffectAnchor::source(PointSelection::Placement));
            let frame = if single {
                operations.push(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(HORIZONTAL),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                });
                operations.push(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(HEIGHT),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(10)),
                });
                // Native Y - 0x1c0 raises the center by 4.48 world units.
                FrameRecipe {
                    slot: FrameSlot(FRAME),
                    origin: EffectAnchor::split(HORIZONTAL, HEIGHT),
                    axes: Vec3::ONE,
                    heading,
                    offset: Vec3::new(0.0, 0x1c0 as f32 * BATTLE_SCALE, 0.0),
                    reach: None,
                    floor: false,
                }
            } else {
                // Native Y -0x620 places the center 15.68 world units above the ground.
                FrameRecipe {
                    slot: FrameSlot(FRAME),
                    origin: EffectAnchor::INVOCATION,
                    axes: Vec3::new(1.0, 0.0, 1.0),
                    heading,
                    offset: Vec3::new(0.0, -SPREAD_HEIGHT as f32 * BATTLE_SCALE, 0.0),
                    reach: None,
                    floor: false,
                }
            };
            operations.push(EffectOperation::CaptureFrame(frame));
            operations.push(EffectOperation::CaptureAnchor {
                slot: AnchorSlot(CENTER),
                anchor: EffectAnchor::frame(FRAME, Vec3::ZERO),
            });
        }
        // Native Y -0x2a0 raises the figure point 6.72 world units above the center.
        let figure = EffectAnchor::frame(FRAME, Vec3::new(0.0, RAISE as f32 * BATTLE_SCALE, 0.0));
        match age {
            1 => operations.push(EffectOperation::sound(SoundRecipe::at(
                0x19f,
                figure.clone(),
            ))),
            2 => {
                // Native Y +42 per battle frame points down.
                let descent = MotionPhase {
                    ticks: 14,
                    travel: 0.0,
                    velocity: velocity(IVec3::new(0, 42, 0)),
                    acceleration: Vec3::ZERO,
                };
                let hold = MotionPhase {
                    ticks: 25,
                    velocity: Vec3::ZERO,
                    ..descent.clone()
                };
                let rise = MotionPhase {
                    ticks: 17,
                    velocity: -descent.velocity,
                    ..descent.clone()
                };
                // The figure has descended two frames when it first shows.
                let anchor = EffectAnchor::frame(
                    FRAME,
                    Vec3::new(0.0, (RAISE - 2 * 42) as f32 * BATTLE_SCALE, 0.0),
                );
                operations.push(EffectOperation::Model(ModelRecipe {
                    asset: ModelAssetId(0),
                    slot: ModelSlot(0),
                    ticks: 56,
                    anchor: anchor.clone(),
                    // Native yaw `0x800` is a half turn from the source's facing.
                    transform: Transform::from_rotation(Quat::from_rotation_y(PI)),
                    motion: Some(MotionPath {
                        target: anchor,
                        offset: Vec3::ZERO,
                        facing: MotionFacing::Fixed,
                        phases: Cow::Owned(vec![descent, hold, rise]),
                    }),
                    vanish: 14,
                    ..ModelRecipe::DEFAULT
                }));
            }
            17 => {
                operations.push(EffectOperation::sound(SoundRecipe::at(
                    0x19e,
                    EffectAnchor::saved(CENTER),
                )));
                if single {
                    for index in 0..8 {
                        operations.push(circling(index << 9));
                    }
                }
            }
            _ => {}
        }
        if !single && (17..=20).contains(&age) {
            for _ in 0..18 {
                let operation = bouncing(context);
                operations.push(operation);
            }
        }
        let mut branch = context.branch(single.then_some(0), 0);
        branch.start_all(operations)?;
        if age == 54 {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= 60))
    }
}
