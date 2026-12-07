//! Defines Nightmare's air dome, sparks, flares and smoking spirits of Hellmasker (Limit `0x43`).
//!
//! [`Nightmare`] captures the first target's attachment 0 (point `P`) and its
//! extent `e = min(extent + 432, 1900)` when it starts. It keeps the
//! original's child records and draws them at native world points. The actor
//! stream owns the motions.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0..=84 | Multiplies the arena by black at stage fade `age * 0x155` (0..=5), `0x800` (6..=76) and `0x800 - (age - 77) * 0x100` (77..=84). |
//! | 13 | Raises the white screen overlay over one update. |
//! | 15 | Lowers the overlay over two updates. |
//! | 21 | Births the air dome below `P` at native Y 0. |
//! | 36..=56 | Births two `SPARK_1` sprites per age. |
//! | 50 | Plays sound `0x16a` at `P`. |
//! | 51..=63, odd | Births a flare at `P`. |
//! | 60 | Births the four spirits and plays sound `0x17b` on channel 2 at `P`. |
//! | 65 | Reveals the first target's results; other recipients commit without an event. |
//! | 85 | Stops channel 2. |
//! | 99 at most | Ends the effect after the last spirit. |
//!
//! # Air dome
//!
//! The dome is the compiled surface [`data::SURFACE`] with `AIR_1` and additive
//! blending. Its native X/Z scale starts at `s = trunc(e * 0x1000 / 655)` and
//! adds `trunc(trunc(s / 2) / 22)` per frame; its Y scale starts at 0 and adds
//! `trunc(trunc(s / 3) * 2 / 22)` on ages 0..=21. It turns about native Y at
//! `0x120` per frame, which loses `v >> 6` per frame. It draws ages 0..=36 and
//! plays sound `0x21b` on channel 2 at age 0.
//!
//! It draws twice per frame. The second pass has raw gray `128`, which falls
//! by 10 per frame from age 25. The first pass reads the request fields that
//! the second pass of the previous frame left, so it draws that frame's gray.
//! The raw gray doubles: `128` draws the texture unchanged.
//!
//! # Records
//!
//! | Record | Birth | Draws |
//! | --- | --- | --- |
//! | `SPARK_1` | `P` plus `random % 4t - 2t` per axis, `t = trunc(e / 3)`; scale `(min(2t, 1266) * 16) * (0x600 + random % 0x900) >> 12` | Groups 0..=8, `scale >> 4` toward the camera |
//! | Flare | Yaw `random & 0xfff`; speed `±(128 + random % 170)`, negative for odd yaws; X tilt `(random & 0x3ff) - 512`; Z tilt `(age * 700 & 0xfff) + random % 500`; scale `trunc(e * 0x1000 / 1350) * (0xb00 + random % 0x600) >> 12`; step `trunc(e * 0x1000 / 1350) >> 4`; duration `17 + random % 9` | Ages 0..=duration; yaw adds the speed and scale adds the step, which adds `step >> 4` |
//! | Spirit | `(P.x, -108, P.z)`; delay `(random & 7) + i`; yaw `random & 0xfff`; speed `±(70 + random % 120)`, negative for odd yaws; radius `e + (e >> 1) + random % 200`; vertical speed `-(28 + random % 50)` | See below |
//!
//! The flare is the compiled mesh [`data::FLARE`], turned by its yaw and then
//! by its tilts. With `q = trunc(0x1000 / trunc(duration / 3))`, it mixes
//! raw RGB `(128, 8, 16)` toward `(96, 8, 128)` by `q * age`, then `(96, 8,
//! 128)` toward `(16, 8, 128)` by `q * (age - third)`, then `(16, 8, 128)`
//! toward black by `(age - 9) * 0x200`. A corner with red byte `r` first mixes
//! the base color toward black by `0x1000 - 32r`; a zero byte draws black.
//! The packets are untextured and draw the raw color additively.
//!
//! A spirit waits for its delay, then appends its point, the native offset
//! `(0, 0, -radius)` turned by its yaw, to an eight-slot history that keeps
//! the newest seven points. Its first update only appends and turns. On
//! ages 1..=28 it draws `SATAN_2` at scale `0x1851` along the direction from
//! the previous to the newest point, and a `SMOKE_X` sprite at each retained
//! point from the oldest, with group `2 * index`, scale `0x1c20` and `450`
//! native units toward the camera. After each draw the yaw adds the speed,
//! which adds `v >> 6`, the height adds the vertical speed, which adds `v >> 4`
//! before age 12 and `trunc(v / 12)` after.
//!
//! | Spirit age | Mesh black weight | Smoke raw gray |
//! | --- | --- | --- |
//! | 1..=3 | `0x1000 - age * 0x200` | `age * 14` |
//! | 4..=19 | 0 | 112 |
//! | 20..=28 | `(age - 20) * 0x200` | `112 - (age - 20) * 14` |
//!
//! # Allowed differences
//!
//! - The dome's first pass on its first frame reads request fields that the
//!   last effect to use the shared request left. Lifestream uses the values
//!   of the previous Nightmare's last frame: raw gray 8, additive (allowed
//!   difference (a): shared-buffer side effects between casts).
//! - The sparks' ordering values only change the draw order of additive
//!   sprites, which does not change the image (allowed difference (b)).

use super::{along, mix_raw, tilted};
use crate::enemy::frames::{continued, world_frame, SpriteDraw, WORLD};
use crate::native::{native, world};
use crate::random::{rand15, rand_mod};
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::recipe::StageRamp;
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};

use lifestream_battle::authoring::{
    asset::{
        EffectAsset, FrameMesh, FrameQuad, FrameVertices, FramesSource, LmdGeometry, LmdSource,
        MeshSource, SpriteFrames, SpriteSource, SpriteTextures,
    },
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId,
        MeshRecipe, MeshSample, OverlayRamp, SoundRecipe, SoundVoice, SpriteAssetId,
    },
    schema::{EffectScript, EffectScriptEntry},
    table::ColoredFace,
    BATTLE_SCALE,
};
use lifestream_render::model::ModelDepth;

use lifestream_types::SoundChannel;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::rngs::SmallRng;
use std::{borrow::Cow, num::NonZeroU8, sync::Arc};

const DOME_SOUND: u16 = 0x21b;
const SPIRIT_SOUND: u16 = 0x17b;
const POINT_SOUND: u16 = 0x16a;

mod data;

/// Declares the meshes, sprite banks and the dispatch entry.
pub(crate) static NIGHTMARE: EffectScript = EffectScript {
    name: "nightmare",
    assets: &[
        EffectAsset::Sprite(SpriteSource::new(
            SPARK,
            "ff7/data/battle/limit2/night/spark_1.s",
            SpriteTextures::Single("ff7/data/battle/spark_1.tex"),
            SpriteFrames::Range { start: 0, end: 9 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            SMOKE,
            "ff7/data/battle/limit2/night/smoke_x.s",
            SpriteTextures::Single("ff7/data/battle/limit2/night/smoke_x.tex"),
            SpriteFrames::Range { start: 0, end: 16 },
            EffectBlend::Additive,
        )),
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 100 precedes world-unit conversion.
            scale: 100.0,
            ..MeshSource::new(
                SPIRIT.0,
                "ff7/data/battle/limit2/night/satan_2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Lmd(LmdSource {
            asset: DOME,
            mesh: LmdGeometry::Table(&data::SURFACE),
            uv_size: None,
            held_quads: 0,
            texture: Some("ff7/data/battle/limit2/night/air_1.tex"),
            shape: None,
            scale: 1.0,
            // Request flag 0x08 selects the semitransparent stream, which draws additively.
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
            palette: 0,
        }),
        EffectAsset::Frames(FramesSource {
            asset: FLARE,
            build: flare_frames,
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
        }),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Identifies the `SPARK_1` bank.
const SPARK: usize = 0;

/// Identifies the `SMOKE_X` bank.
const SMOKE: usize = 1;

/// Identifies the `SATAN_2` spirit mesh.
const SPIRIT: MeshAssetId = MeshAssetId(2);

/// Identifies the air dome.
const DOME: MeshAssetId = MeshAssetId(3);

/// Identifies the flare frames.
const FLARE: MeshAssetId = MeshAssetId(4);

/// Defines the overlay's two-update fall.
const OVERLAY_FALL: NonZeroU8 = match NonZeroU8::new(2) {
    Some(updates) => updates,
    None => NonZeroU8::MIN,
};

/// Defines the shortest flare duration.
const FLARE_MIN: i32 = 17;

/// Defines the number of flare durations, 17..=25.
const FLARE_DURATIONS: i32 = 9;

/// Defines the number of frames reserved for each flare duration: ages 0..=25.
const FLARE_STRIDE: i32 = 26;

/// Defines the age of the owner's last update.
const OWNER_END: u32 = 85;

/// Defines the age that births the dome.
const DOME_AGE: u32 = 21;

/// Defines the age that births the spirits.
const SPIRIT_AGE: u32 = 60;

/// Defines the age that reveals the first target's results.
const RESULT_AGE: u32 = 65;

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Nightmare = Nightmare {
    point: IVec3::ZERO,
    extent: 0,
    first: u16::MAX,
    sparks: Vec::new(),
    spirits: Vec::new(),
};

/// Births and draws the records.
#[derive(Clone)]
struct Nightmare {
    /// Native point `P` of the first target.
    point: IVec3,
    /// Native extent `e`.
    extent: i32,
    /// Original actor index of the first target.
    first: u16,
    /// Live sparks.
    sparks: Vec<Spark>,
    spirits: Vec<Spirit>,
}

/// Holds a spark sprite.
#[derive(Clone)]
struct Spark {
    /// Native world point.
    point: IVec3,
    /// Q12 scale.
    scale: i32,
    /// Age of the next draw.
    age: i32,
}

/// Holds a spirit and its point history.
#[derive(Clone)]
struct Spirit {
    /// Native position of the turning center.
    center: IVec3,
    /// Updates to wait before the first append.
    delay: i32,
    /// Native yaw.
    yaw: i32,
    /// Native yaw speed per frame.
    speed: i32,
    /// Native radius.
    radius: i32,
    /// Native vertical speed per frame.
    rise: i32,
    /// Retained points, oldest first, at most seven.
    history: Vec<IVec3>,
    /// Age of the next update.
    age: i32,
    /// First of the eight continuity keys of the spirit mesh and its smoke history.
    key: u16,
}

/// Darkens the stage by `0x155` per frame for six frames, holds Q12 `0x800` and lightens it from age 77 by `0x100` per frame.
const DARKNESS: StageRamp = StageRamp {
    delay: 0,
    rise_step: 0x155 << 16,
    rise_frames: 6,
    hold: 0x800,
    fall_age: 77,
    fall_from: 0x800 << 16,
    fall_step: 0x100 << 16,
};

/// Returns the dome's second-pass raw gray on dome age `age`.
fn dome_gray(age: i32) -> i32 {
    128 - (age - 24).max(0) * 10
}

/// Returns the flare's base color, mix color and Q12 mix weight on age `age`.
fn flare_phase(duration: i32, age: i32) -> (IVec3, IVec3, i32) {
    let third = duration / 3;
    let step = 0x1000 / third.max(1);
    let red = IVec3::new(128, 8, 16);
    let violet = IVec3::new(96, 8, 128);
    let blue = IVec3::new(16, 8, 128);
    if age < third {
        (red, violet, step * age)
    } else if age < 2 * third {
        (violet, blue, step * (age - third))
    } else if age < 9 {
        (blue, blue, 0)
    } else {
        (blue, IVec3::ZERO, (age - 9) * 0x200)
    }
}

/// Builds the flare frames: ages 0..=25 for each duration 17..=25.
///
/// Every quad corner gets its own vertex, because the corner colors of a
/// shared vertex may differ.
fn flare_frames() -> Result<FrameMesh> {
    let mut quads = Vec::new();
    let mut corners = Vec::new();
    for face in data::FLARE.colored {
        if let ColoredFace::Quad { vertices, rgb } = face {
            let first = corners.len();
            for (vertex, color) in vertices.iter().zip(rgb) {
                let position = data::FLARE
                    .positions
                    .get(usize::from(*vertex))
                    .context("nightmare flare vertex is absent")?;
                corners.push((
                    IVec3::from_array(position.map(i32::from)),
                    i32::from(color[0]),
                ));
            }
            quads.push(FrameQuad {
                vertices: [first, first + 1, first + 2, first + 3],
                uvs: [Vec2::ZERO; 4],
            });
        }
    }
    let positions: Vec<Vec3> = corners.iter().map(|(point, _)| world(*point)).collect();
    let mut frames = Vec::new();
    for duration in FLARE_MIN..FLARE_MIN + FLARE_DURATIONS {
        for age in 0..FLARE_STRIDE {
            let (base, tint, weight) = flare_phase(duration, age);
            let colors = corners
                .iter()
                .map(|(_, red)| {
                    if *red == 0 {
                        return Vec4::new(0.0, 0.0, 0.0, 1.0);
                    }
                    let dimmed = mix_raw(base, IVec3::ZERO, 0x1000 - red * 32);
                    // Untextured packets draw the raw bytes without doubling.
                    color::flat_rgb(mix_raw(dimmed, tint, weight)).extend(1.0)
                })
                .collect();
            frames.push(FrameVertices {
                positions: positions.clone(),
                colors,
                uvs: None,
            });
        }
    }
    Ok(FrameMesh { quads, frames })
}

/// Returns an anchor at a native world point without a camera-ray offset.
fn at(point: IVec3) -> EffectAnchor {
    EffectAnchor::frame(WORLD, world(point)).unshifted()
}

/// Returns a random offset in `-half..half`.
fn jitter(random: &mut SmallRng, half: i32) -> i32 {
    rand_mod(random, (2 * half).max(1)) - half
}

/// Returns the dome operations of both passes.
fn dome(point: IVec3, extent: i32) -> [EffectOperation; 2] {
    let mut yaw = 0;
    let mut speed: i32 = 0x120;
    let mut width = Q12::ratio(extent, 655).0;
    let width_step = width / 2 / 22;
    let mut height = 0;
    let height_step = width / 3 * 2 / 22;
    let mut first = Vec::new();
    let mut second = Vec::new();
    for age in 0..37 {
        let transform = Transform {
            rotation: Quat::from_rotation_y(-Angle(yaw).radians()),
            scale: Vec3::new(width as f32, height as f32, width as f32) / 4096.0,
            ..Transform::IDENTITY
        };
        // The first pass draws the gray that the previous frame's second pass left.
        let previous = if age == 0 { 8 } else { dome_gray(age - 1) };
        for (samples, gray) in [(&mut first, previous), (&mut second, dome_gray(age))] {
            samples.push(MeshSample {
                transform,
                display_mix: Vec3::splat(color::modulation(gray)).extend(1.0),
                ..MeshSample::IDENTITY
            });
        }
        yaw += speed;
        speed -= speed >> 6;
        width += width_step;
        if age < 22 {
            height += height_step;
        }
    }
    let ground = at(IVec3::new(point.x, 0, point.z));
    [first, second].map(|samples| {
        EffectOperation::Mesh(MeshRecipe {
            mesh: DOME,
            anchor: ground.clone(),
            animation: MeshAnimation::Samples(samples.into()),
            ..MeshRecipe::DEFAULT
        })
    })
}

/// Returns a flare operation born on owner age `age`.
fn flare(random: &mut SmallRng, point: IVec3, extent: i32, age: u32) -> EffectOperation {
    let mut yaw = rand15(random) & 0xfff;
    let mut speed = rand_mod(random, 0xaa) + 0x80;
    if yaw & 1 != 0 {
        speed = -speed;
    }
    let tilt = IVec2::new(
        (rand15(random) & 0x3ff) - 0x200,
        ((age as i32 * 700) & 0xfff) + rand_mod(random, 500),
    );
    let unit = Q12::ratio(extent, 0x546).0;
    let mut scale = Q12(unit).mul(rand_mod(random, 0x600) + 0xb00);
    let mut step = unit >> 4;
    let duration = rand_mod(random, 9) + FLARE_MIN;
    let samples: Vec<_> = (0..=duration)
        .map(|age| {
            let sample = MeshSample {
                transform: Transform {
                    rotation: tilted(tilt, yaw),
                    scale: Vec3::splat(Q12(scale).to_f32()),
                    ..Transform::IDENTITY
                },
                // The frame block of the duration holds the colors of each age.
                shape: ((duration - FLARE_MIN) * FLARE_STRIDE + age) as f32,
                ..MeshSample::IDENTITY
            };
            yaw += speed;
            scale += step;
            step += step >> 4;
            sample
        })
        .collect();
    EffectOperation::Mesh(MeshRecipe {
        mesh: FLARE,
        anchor: at(point),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

impl Spirit {
    /// Advances the spirit by one update and returns its draws.
    fn update(&mut self) -> Vec<EffectOperation> {
        if self.delay > 0 {
            self.delay -= 1;
            return Vec::new();
        }
        // The native offset (0, 0, -radius) turned by the yaw about native Y.
        let point = self.center
            + IVec3::new(
                (-Trig::F64RoundMasked.sin(Angle(self.yaw))).mul(self.radius),
                0,
                (-Trig::F64RoundMasked.sin(Angle(self.yaw + 0x400))).mul(self.radius),
            );
        self.history.push(point);
        if self.history.len() > 7 {
            self.history.remove(0);
        }
        if self.age == 0 {
            self.yaw += self.speed;
            self.age = 1;
            return Vec::new();
        }
        let mut operations = Vec::new();
        let age = self.age;
        let (black, gray) = match age {
            1..4 => (0x1000 - age * 0x200, age * 14),
            4..20 => (0, 112),
            _ => ((age - 20) * 0x200, 112 - (age - 20) * 14),
        };
        let newest = self.history.last().cloned().unwrap_or(point);
        let previous = self.history.iter().rev().nth(1).cloned().unwrap_or(newest);
        operations.push(continued(
            EffectOperation::Mesh(MeshRecipe {
                mesh: SPIRIT,
                anchor: at(newest),
                animation: MeshAnimation::Samples(Arc::new([MeshSample {
                    transform: Transform {
                        rotation: along(newest - previous),
                        scale: Vec3::splat(Q12(0x1851).to_f32()),
                        ..Transform::IDENTITY
                    },
                    display_mix: Vec4::new(0.0, 0.0, 0.0, Q12(black).to_f32().clamp(0.0, 1.0)),
                    ..MeshSample::IDENTITY
                }])),
                ..MeshRecipe::DEFAULT
            }),
            self.key,
        ));
        for (index, point) in self.history.iter().enumerate() {
            operations.push(continued(
                SpriteDraw::facing(
                    SpriteAssetId(SMOKE),
                    0,
                    index * 2,
                    *point,
                    Q12(0x1c20).to_f32(),
                    color::modulation(gray),
                )
                .operation_toward(-(0x1c20 >> 4)),
                self.key + 1 + index as u16,
            ));
        }
        self.yaw += self.speed;
        self.speed += self.speed >> 6;
        self.center.y += self.rise;
        if age < 12 {
            self.rise += self.rise >> 4;
        } else {
            self.rise += self.rise / 12;
        }
        self.age += 1;
        operations
    }
}

impl Nightmare {
    /// Draws every live record once and advances it.
    fn draw(&mut self, context: &mut EffectContext) -> Result<()> {
        let mut operations = Vec::new();
        for spark in &mut self.sparks {
            operations.push(
                SpriteDraw::facing(
                    SpriteAssetId(SPARK),
                    0,
                    spark.age as usize,
                    spark.point,
                    Q12(spark.scale).to_f32(),
                    1.0,
                )
                .operation_toward(-(spark.scale >> 4)),
            );
            spark.age += 1;
        }
        self.sparks.retain(|spark| spark.age <= 8);
        for spirit in &mut self.spirits {
            operations.extend(spirit.update());
        }
        self.spirits.retain(|spirit| spirit.age <= 28);
        let mut branch = context.branch(None, 0);
        branch.start_all(operations)?;
        Ok(())
    }
}

impl EffectBehavior for Nightmare {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age > OWNER_END {
            if self.sparks.is_empty() && self.spirits.is_empty() {
                return Ok(Flow::Return);
            }
            self.draw(context)?;
            return Ok(Flow::Running);
        }
        let mut operations = Vec::new();
        if age == 0 {
            let target = context
                .recipient_points
                .iter()
                .flatten()
                .min_by_key(|recipient| recipient.identity)
                .context("nightmare requires a target")?;
            self.first = target.identity;
            self.point = native(
                target.attachments[0].context("nightmare requires the target's attachment 0")?,
            );
            self.extent = ((target.extent / BATTLE_SCALE).round() as i32 + 0x1b0).min(0x76c);
            operations.push(world_frame());
            operations.push(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(DARKNESS.weights(OWNER_END)),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Modulate,
            });
        }
        let point = self.point;
        let extent = self.extent;
        match age {
            13 => operations.push(EffectOperation::ScreenOverlay(OverlayRamp::Rise {
                updates: NonZeroU8::MIN,
            })),
            15 => operations.push(EffectOperation::ScreenOverlay(OverlayRamp::Reverse {
                updates: OVERLAY_FALL,
            })),
            DOME_AGE => {
                operations.extend(dome(point, extent));
                operations.push(EffectOperation::Sound {
                    voice: SoundVoice::Channel(SoundChannel::Channel2),
                    recipe: SoundRecipe::at(DOME_SOUND, at(IVec3::new(point.x, 0, point.z))),
                });
            }
            50 => operations.push(EffectOperation::sound(SoundRecipe::at(
                POINT_SOUND,
                at(point),
            ))),
            SPIRIT_AGE => operations.push(EffectOperation::Sound {
                voice: SoundVoice::Channel(SoundChannel::Channel2),
                recipe: SoundRecipe::at(SPIRIT_SOUND, at(point)),
            }),
            OWNER_END => operations.push(EffectOperation::StopSound(SoundChannel::Channel2)),
            _ => {}
        }
        if (36..57).contains(&age) {
            let third = extent / 3;
            let reach = (2 * third).min(0x4f2);
            for _ in 0..2 {
                let random = &mut context.random;
                let offset = IVec3::new(
                    jitter(random, 2 * third),
                    jitter(random, 2 * third),
                    jitter(random, 2 * third),
                );
                let scale = Q12(rand_mod(random, 0x900) + 0x600).mul(reach << 4);
                // The ordering value only orders additive sprites.
                let _ = rand_mod(random, 3);
                self.sparks.push(Spark {
                    point: point + offset,
                    scale,
                    age: 0,
                });
            }
        }
        if (51..64).contains(&age) && age % 2 == 1 {
            operations.push(flare(&mut context.random, point, extent, age));
        }
        if age == SPIRIT_AGE {
            for index in 0..4 {
                let random = &mut context.random;
                let delay = (rand15(random) & 7) + index;
                let yaw = rand15(random) & 0xfff;
                let mut speed = rand_mod(random, 0x78) + 0x46;
                if yaw & 1 != 0 {
                    speed = -speed;
                }
                let radius = extent + (extent >> 1) + rand_mod(random, 200);
                let rise = -(rand_mod(random, 0x32) + 0x1c);
                self.spirits.push(Spirit {
                    center: IVec3::new(point.x, -108, point.z),
                    delay,
                    yaw,
                    speed,
                    radius,
                    rise,
                    history: Vec::new(),
                    age: 0,
                    key: 8 * index as u16,
                });
            }
        }
        {
            let mut branch = context.branch(None, 0);
            branch.start_all(operations)?;
        }
        if age == RESULT_AGE {
            let first = self.first;
            let identities: Vec<_> = context
                .recipient_points
                .iter()
                .map(|recipient| recipient.as_ref().map(|recipient| recipient.identity))
                .collect();
            for (index, identity) in identities.into_iter().enumerate() {
                let operation = if identity == Some(first) {
                    EffectOperation::RevealRecipient
                } else {
                    EffectOperation::ReleaseRecipient
                };
                context.branch(Some(index), 0).start(operation)?;
            }
        }
        self.draw(context)?;
        Ok(Flow::Running)
    }
}
