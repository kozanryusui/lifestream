//! Defines WEAPON3, the charged blast that Emerald Beam fires from the acting enemy over the recipients.
//!
//! Emerald Beam plays [`WEAPON3`](crate::enemy::weapon::weapon3::WEAPON3) (enemy effect `0x98`).
//! [`Weapon3`] is a mask-wide owner: it reads the acting enemy's attachment selector 9 point `S`
//! and the target-mask center `T` (the invocation placement, native Y 0), and simulates every child
//! with the original's integer rules. Every child draws at native points in world axes, once per
//! battle frame.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Starts the arena modulation toward black. |
//! | 0..=63 | Refreshes `S`, the size `H = size + 0x100` and the Q12 direction `D` from `S` to `T`. |
//! | 6..=40 | Starts bubbles: three per age through 19, two through 29, one through 40. Sound `0x1cf` at age 6. |
//! | 14 | Starts three spinning balls in front of `S`. |
//! | 20 | Starts the line emitter; sound `0x217` on channel 2. |
//! | 44 | Sound `0x78`. |
//! | 60 | Starts the flash at `S`. |
//! | 64..=94, even ages | Starts a late path toward a random point around `T`. |
//! | 66..=110 | Moves the scene by native Y 80 on odd ages. |
//! | 120 | Reveals every result. |
//! | 130 | The owner retires. |
//!
//! The arena stage fade `f` (Q12) is 0 on ages 0..=19, `(age - 20) * 51` on
//! ages 20..=59, `0x800` on ages 60..=121, `0x800 - (age - 122) * 0x100` on
//! ages 122..=129 and 0 from age 130. The stage color is black, so the
//! arena darkens by `min(f >> 4, 255) / 255`.
//!
//! # Children
//!
//! Children draw on their birth tick, then update. Delayed children count
//! their delay down first and draw on the tick that sees zero.
//!
//! | Child | Ages | Draw |
//! | --- | --- | --- |
//! | Bubble | 0..=16 | `AWA_1`, camera-facing, moved `scale >> 3` toward the camera; gray `0x80` through age 9, then `(0x80 - 21 * (age - 10)) & 0xff`. |
//! | Ball | 0..=44 after a delay `r % 6` | `W_BALL`, Euler `(a1, 0, a3)` (Z, then Y, then X turns), uniform scale, control `0x80` through age 35, then `0x80 - 16 * (age - 36)`. |
//! | Line emitter | 0..=26 | Starts `(n >> 2) + 1` lines, `n = age` below 13, else `26 - age`. |
//! | Line | 0..=10 | `LINE_1` world sheet at the current `S`, its +Y turned onto a random direction, X/Y scaled by the transverse and longitudinal scales. |
//! | Flash | 0..=6 | `FLASH_1`, camera-facing at `S`, moved `scale >> 4` toward the camera; fade 0, then `(age - 1) * 819`. |
//! | Late path | 0..=11 | Starts a ring (even banks) and a trail on age 0 and three bursts on age 11. |
//! | Ring | 0..=10 | `RING_1` at `S`, native -Z turned onto `D`, uniform scale; fade 0 through age 4, then `(age - 4) * 682`. |
//! | Trail | 0..=11 | `TAMA_1` at the newest five trail points, oldest first, Q12 scale 3200 growing by a third per point, moved `scale >> 4` toward the camera. |
//! | Burst | 0..=15 after a delay `r % 6` | `EXP_1` group `age`, camera-facing, moved `scale >> 3` toward the camera. |
//!
//! The ring sets the packed tint to black before its draw and every battle
//! frame starts with black, so the ball's control and the fades of the flash
//! and the ring only scale the mesh RGB.
//!
//! # Motion
//!
//! - Bubbles start at `S + (cos a * r >> 12, 200 - r % 400, sin a * r >> 12)`
//!   with radius `r = trunc(H / 3) * 2 + r % 100` and move by the velocity
//!   `(cos a * s >> 12, -(r % 20 + 26), sin a * s >> 12)`, `s = r % 90 + 90`.
//!   After each move, X/Z velocity loses `v >> 3` and Y velocity gains `v >> 3`.
//! - Balls start around `S + D * 240 >> 12`. Their angles add their rates after
//!   each draw; both rates fall by one per draw down to one. The scale grows by
//!   `target / duration` while the age is below the duration `r % 14 + 28`.
//! - A line's transverse scale grows by its increment on ages 0..=4, then
//!   shrinks by it to zero while the increment grows by `>> 5`. Its
//!   longitudinal scale always grows by its increment, which grows by `>> 5`,
//!   up to `0x7000`.
//! - A late path aims at `T + (2200 - r % 4400, *, 1100 - r % 2200)` with
//!   native Y `-(r % 700 + 150)`. Its trail starts at `S` and moves by
//!   `trunc((path - S) / 8)` per component after draws 0..=7. After each draw
//!   the trail appends its point before it moves; a trail shows the newest
//!   five points.
//!
//! # Differences
//!
//! - The trails keep their points in eight banks that overlapping casts share
//!   and reset. Lifestream gives each trail its own points (shared-state side
//!   effect between casts).
//! - The children update in callback slot order. Lifestream updates them in
//!   creation order and starts every child on its birth tick (slot order).

use super::super::frames::{continued, world_frame, MeshDraw, SpriteDraw, WORLD};
use crate::native::{native, word, world, wrap};
use crate::random::{rand15, rand_mod};
use lifestream_battle::authoring::color;
use lifestream_fixed::vector::normalize_exact;
use lifestream_fixed::{Angle, Q12Vec3, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_xyz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ArenaFadeRecipe, ArenaTarget, BasisFrame, CameraLift, CameraRecipe, EffectAnchor,
        EffectOperation, MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample,
        PointSelection, SoundRecipe, SoundVoice, SpriteAssetId, SpriteBasis, SpriteOrientation,
        VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_types::SoundChannel;
use rand::rngs::SmallRng;
use std::{borrow::Cow, sync::Arc};

const BUBBLE_SOUND: u16 = 0x1cf;
const LINE_SOUND: u16 = 0x217;
const CLOSING_SOUND: u16 = 0x78;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F64RoundMasked;

/// Declares the WEAPON3 sprite banks, meshes and dispatch entry.
///
/// Sprites use their own TIM images, each with a single palette. Meshes use descriptor flags `0x00b1`
/// (additive) with multipliers 150 (`FLASH_1`) and 75 (`RING_1`, `W_BALL`).
pub(crate) static WEAPON3: EffectScript = EffectScript {
    name: "weapon3",
    assets: &[
        sprite(
            AWA,
            "ff7/data/battle/weapon/weapon3/awa_1.s",
            "ff7/data/battle/weapon/weapon3/awa_1.tex",
            1,
        ),
        sprite(
            EXP,
            "ff7/data/battle/weapon/weapon3/exp_1.s",
            "ff7/data/battle/weapon/weapon3/exp_1.tex",
            16,
        ),
        sprite(
            LINE,
            "ff7/data/battle/line_1.s",
            "ff7/data/battle/line_1.tex",
            1,
        ),
        sprite(
            TAMA,
            "ff7/data/battle/weapon/weapon3/tama_1.s",
            "ff7/data/battle/weapon/weapon3/tama_1.tex",
            1,
        ),
        mesh(FLASH, "ff7/data/battle/weapon/weapon3/flash_1.rsd", 150.0),
        mesh(RING, "ff7/data/battle/weapon/weapon3/ring_1.rsd", 75.0),
        // `W_BALL` loads from the battle root; its `WATER_1` image lies in the effect folder.
        EffectAsset::Mesh(MeshSource {
            scale: 75.0,
            texture_directory: Some("ff7/data/battle/weapon/weapon3"),
            ..MeshSource::new(
                BALL.0,
                "ff7/data/battle/w_ball.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Declares a sprite bank from its table and image.
const fn sprite(
    asset: SpriteAssetId,
    table: &'static str,
    image: &'static str,
    groups: usize,
) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource::new(
        asset.0,
        table,
        SpriteTextures::Single(image),
        SpriteFrames::Range {
            start: 0,
            end: groups,
        },
        EffectBlend::Additive,
    ))
}

/// Declares an additive mesh with its descriptor multiplier.
const fn mesh(asset: MeshAssetId, descriptor: &'static str, scale: f32) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale,
        ..MeshSource::new(asset.0, descriptor, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Identifies the `AWA_1` bubble bank.
const AWA: SpriteAssetId = SpriteAssetId(0);
/// Identifies the `EXP_1` burst bank.
const EXP: SpriteAssetId = SpriteAssetId(1);
/// Identifies the `LINE_1` line bank.
const LINE: SpriteAssetId = SpriteAssetId(2);
/// Identifies the `TAMA_1` trail bank.
const TAMA: SpriteAssetId = SpriteAssetId(3);
/// Identifies the `FLASH_1` mesh.
const FLASH: MeshAssetId = MeshAssetId(0);
/// Identifies the `RING_1` mesh.
const RING: MeshAssetId = MeshAssetId(1);
/// Identifies the `W_BALL` mesh.
const BALL: MeshAssetId = MeshAssetId(2);

/// Defines the acting enemy's attachment selector that supplies `S`.
const SOURCE_SELECTOR: usize = 9;
/// Defines the last owner age that refreshes `S`, `H` and `D`.
const REFRESH_LAST: u32 = 63;
/// Defines the age that reveals the results.
const REVEAL_AGE: u32 = 120;
/// Defines the age on which the owner retires.
const RETIRE_AGE: u32 = 130;
/// Defines the first age of the scene shake.
const SHAKE_AGE: u32 = 66;
/// Defines the scene shake's duration: ages 66..=110.
const SHAKE_TICKS: u16 = 45;

/// Plays the WEAPON3 owner and simulates its children.
///
/// Action bindings must supply the acting actor's attachment selector 9 and
/// the target-mask center as the invocation placement.
#[derive(Clone)]
struct Weapon3 {
    /// Native source point `S`.
    source: IVec3,
    /// Native size plus `0x100`, `H`.
    height: i32,
    /// Q12 direction `D` from `S` to `T`.
    direction: IVec3,
    /// Next trail bank index in `0..8`; even banks start a ring.
    bank: i32,
    /// Live bubbles.
    bubbles: Vec<Mover>,
    /// Live balls.
    balls: Vec<Ball>,
    /// Line emitter age, once the emitter exists.
    emitter: Option<i32>,
    /// Live lines.
    lines: Vec<Line>,
    /// Flash state, once the flash exists.
    flash: Option<Grower>,
    /// Live late paths.
    paths: Vec<Path>,
    /// Live rings.
    rings: Vec<Grower>,
    /// Live trails.
    trails: Vec<Trail>,
    /// Live bursts.
    bursts: Vec<Burst>,
    /// Continuity key of the next started bubble, ball, flash or ring.
    keys: u16,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Weapon3 = Weapon3 {
    source: IVec3::ZERO,
    height: 0,
    direction: IVec3::ZERO,
    bank: 0,
    bubbles: Vec::new(),
    balls: Vec::new(),
    emitter: None,
    lines: Vec::new(),
    flash: None,
    paths: Vec::new(),
    rings: Vec::new(),
    trails: Vec::new(),
    bursts: Vec::new(),
    keys: 0,
};

/// Stores a bubble.
#[derive(Clone)]
struct Mover {
    /// Native position.
    position: IVec3,
    /// Native velocity per battle frame.
    velocity: IVec3,
    /// Q12 scale.
    scale: i32,
    /// Bubble age.
    age: i32,
    /// Continuity key of the bubble sprite.
    key: u16,
}

/// Stores a spinning ball.
#[derive(Clone)]
struct Ball {
    /// Native position.
    position: IVec3,
    /// Native X and Z Euler angles.
    angles: IVec2,
    /// Native X and Z angle rates per battle frame.
    rates: IVec2,
    /// Q12 scale.
    scale: i32,
    /// Q12 scale growth per battle frame.
    growth: i32,
    /// Growth duration in battle frames.
    duration: i32,
    /// Remaining delay in battle frames.
    delay: i32,
    /// Ball age.
    age: i32,
    /// Continuity key of the ball mesh.
    key: u16,
}

/// Stores a line.
#[derive(Clone)]
struct Line {
    /// Bevy rotation that turns the sheet's native +Y onto its direction.
    rotation: Quat,
    /// Q12 transverse scale.
    transverse: i32,
    /// Q12 transverse increment.
    transverse_step: i32,
    /// Q12 longitudinal scale.
    longitudinal: i32,
    /// Q12 longitudinal increment.
    longitudinal_step: i32,
    /// Line age.
    age: i32,
    /// Continuity key of the sheet.
    key: u16,
}

/// Stores a flash or a ring: a point and a growing scale.
#[derive(Clone)]
struct Grower {
    /// Native point.
    point: IVec3,
    /// Q12 scale.
    scale: i32,
    /// Q12 scale increment.
    step: i32,
    /// Bevy rotation of the ring; the flash faces the camera.
    rotation: Quat,
    /// Child age.
    age: i32,
    /// Continuity key of the mesh.
    key: u16,
}

/// Stores a late path.
#[derive(Clone, Copy)]
struct Path {
    /// Native destination point.
    target: IVec3,
    /// Path age.
    age: i32,
}

/// Stores a trail.
#[derive(Clone)]
struct Trail {
    /// Native current point.
    position: IVec3,
    /// Native velocity per battle frame.
    velocity: IVec3,
    /// Appended native points, oldest first.
    points: Vec<IVec3>,
    /// Trail age.
    age: i32,
}

/// Stores a burst.
#[derive(Clone)]
struct Burst {
    /// Native point.
    point: IVec3,
    /// Q12 scale.
    scale: i32,
    /// Remaining delay in battle frames.
    delay: i32,
    /// Burst age.
    age: i32,
}

/// Returns the arena darkening weight of the owner's stage fade at an age.
///
/// The stage color is black, so the weight is `min(f >> 4, 255) / 255` for the
/// Q12 stage fade `f`.
fn stage_weight(age: u32) -> f32 {
    let age = age as i32;
    let fade = match age {
        0..=19 => 0,
        20..=59 => (age - 20) * 51,
        60..=121 => 0x800,
        122..=129 => 0x800 - (age - 122) * 0x100,
        _ => 0,
    };
    color::stage_weight(fade)
}

/// Builds a camera-facing sprite draw moved toward the camera by a native distance.
fn facing(
    bank: SpriteAssetId,
    group: usize,
    point: IVec3,
    scale: i32,
    gray: f32,
    radial: i32,
) -> EffectOperation {
    SpriteDraw::facing(bank, 0, group, point, Q12(scale).to_f32(), gray).operation_toward(radial)
}

/// Builds a one-frame camera-facing mesh at a native point, scaled by Q12 `scale` and moved `scale >> 4` toward the camera.
fn camera_mesh(mesh: MeshAssetId, point: IVec3, scale: i32, factor: f32) -> EffectOperation {
    let sample = MeshSample {
        transform: Transform::from_scale(Vec3::splat(Q12(scale).to_f32())),
        display_mix: color::keep(factor),
        // Native ray units convert to Bevy world units at 0.01.
        radial: -((scale >> 4) as f32) * BATTLE_SCALE,
        ..MeshSample::IDENTITY
    };
    EffectOperation::Mesh(MeshRecipe {
        anchor: EffectAnchor::frame(WORLD, world(point)).unshifted(),
        mesh,
        motion: Some(MeshMotion::Camera),
        animation: MeshAnimation::Samples(Arc::new([sample])),
        ..MeshRecipe::DEFAULT
    })
}

impl Weapon3 {
    /// Runs the owner's births for an age.
    fn owner(&mut self, age: u32, target: IVec3, context: &mut EffectContext) {
        let random = &mut context.random;
        if (6..=40).contains(&age) {
            let count = match age {
                6..=19 => 3,
                20..=29 => 2,
                _ => 1,
            };
            for _ in 0..count {
                let turn = rand15(random) & 0xfff;
                let radius = rand_mod(random, 100) + (self.height / 3) * 2;
                let (cos, sin) = (TRIG.cos(Angle(turn)), TRIG.sin(Angle(turn)));
                let y = 200 - rand_mod(random, 400);
                let speed = rand_mod(random, 90) + 90;
                let rise = -(rand_mod(random, 20) + 26);
                let scale = Q12(rand_mod(random, 1536) + 3328).mul(1228);
                self.bubbles.push(Mover {
                    position: wrap(self.source + IVec3::new(cos.mul(radius), y, sin.mul(radius))),
                    velocity: wrap(IVec3::new(cos.mul(speed), rise, sin.mul(speed))),
                    scale,
                    age: 0,
                    key: self.keys,
                });
                self.keys = self.keys.wrapping_add(1);
            }
        }
        if age == 14 {
            let center = wrap(self.source + Q12Vec3(self.direction).scale(240));
            for index in 0..3 {
                let turn = ((rand15(random) & 0x3ff) + 0x200) * index;
                let radius = (0x118 - rand_mod(random, 0x230)) + index * 0x46;
                let y = center.y - (rand_mod(random, 0xa0) + 0x50);
                let size = rand15(random);
                let angle = rand15(random) & 0xfff;
                let rate = (rand15(random) & 0x7f) + 0x40;
                let third_rate = rand_mod(random, 0x60) + 0x20;
                let target = Q12(size % 0x900 + 0xb00).mul(0x14cc);
                let delay = rand_mod(random, 6);
                let duration = rand_mod(random, 0xe) + 0x1c;
                self.balls.push(Ball {
                    position: wrap(IVec3::new(
                        center.x + TRIG.cos(Angle(turn)).mul(radius),
                        y,
                        center.z + TRIG.sin(Angle(turn)).mul(radius),
                    )),
                    angles: IVec2::new(angle, angle >> 1),
                    rates: IVec2::new(rate, third_rate),
                    scale: 0,
                    // The target scale is a signed word divided by the duration.
                    growth: word(target) / duration,
                    duration,
                    delay,
                    age: 0,
                    key: self.keys,
                });
                self.keys = self.keys.wrapping_add(1);
            }
        }
        if age == 20 {
            self.emitter = Some(0);
        }
        if (64..=94).contains(&age) && age.is_multiple_of(2) {
            let x = 0x898 - rand_mod(random, 0x1130);
            let y = -(rand_mod(random, 700) + 0x96);
            let z = 0x44c - rand_mod(random, 0x898);
            self.paths.push(Path {
                target: wrap(IVec3::new(target.x + x, y, target.z + z)),
                age: 0,
            });
        }
        if age == 60 {
            self.flash = Some(Grower {
                point: self.source,
                scale: 0xaaa,
                step: 0xaaa,
                rotation: Quat::IDENTITY,
                age: 0,
                key: self.keys,
            });
            self.keys = self.keys.wrapping_add(1);
        }
    }

    /// Draws and updates the bubbles.
    fn bubbles(&mut self) -> Vec<EffectOperation> {
        let mut operations = Vec::new();
        for bubble in &mut self.bubbles {
            let raw = if bubble.age <= 9 {
                0x80
            } else {
                0x80 - 21 * (bubble.age - 10)
            };
            operations.push(continued(
                facing(
                    AWA,
                    0,
                    bubble.position,
                    bubble.scale,
                    color::modulation(raw),
                    -(bubble.scale >> 3),
                ),
                bubble.key,
            ));
            bubble.position = wrap(bubble.position + bubble.velocity);
            let velocity = bubble.velocity;
            bubble.velocity = wrap(IVec3::new(
                velocity.x - (velocity.x >> 3),
                velocity.y + (velocity.y >> 3),
                velocity.z - (velocity.z >> 3),
            ));
            bubble.age += 1;
        }
        self.bubbles.retain(|bubble| bubble.age <= 16);
        operations
    }

    /// Draws and updates the balls.
    fn balls(&mut self) -> Vec<EffectOperation> {
        let mut operations = Vec::new();
        for ball in &mut self.balls {
            if ball.delay > 0 {
                ball.delay -= 1;
                continue;
            }
            let raw = if ball.age > 35 {
                0x80 - 16 * (ball.age - 36)
            } else {
                0x80
            };
            operations.push(continued(
                MeshDraw {
                    mesh: BALL,
                    point: ball.position,
                    rotation: euler_xyz(IVec3::new(ball.angles.x, 0, ball.angles.y)),
                    scale: Vec3::splat(Q12(ball.scale).to_f32()),
                    factor: color::modulation(raw),
                }
                .operation(),
                ball.key,
            ));
            ball.angles = IVec2::new(
                word(ball.angles.x + ball.rates.x),
                word(ball.angles.y + ball.rates.y),
            );
            ball.rates = (ball.rates - IVec2::ONE).max(IVec2::ONE);
            if ball.age < ball.duration {
                ball.scale = word(ball.scale + ball.growth);
            }
            ball.age += 1;
        }
        self.balls.retain(|ball| ball.age <= 44);
        operations
    }

    /// Runs the line emitter's births.
    fn emitter(&mut self, random: &mut SmallRng) {
        let Some(age) = self.emitter else {
            return;
        };
        let level = if age < 13 { age } else { 26 - age };
        for _ in 0..(level >> 2) + 1 {
            let direction = normalize_exact(IVec3::new(
                (rand15(random) & 0xfff) - 0x800,
                (rand15(random) & 0xfff) - 0x800,
                rand15(random) & 0x7ff,
            ))
            .0;
            let step = Q12(rand_mod(random, 2560) + 2560).mul(6080) / 5;
            // Native +Y is Bevy -Y; a zero direction keeps the sheet unturned.
            let rotation = world(direction)
                .try_normalize()
                .map_or(Quat::IDENTITY, |to| {
                    Quat::from_rotation_arc(Vec3::NEG_Y, to)
                });
            self.lines.push(Line {
                rotation,
                transverse: 0,
                transverse_step: step,
                longitudinal: 0,
                longitudinal_step: step,
                age: 0,
                key: self.keys,
            });
            self.keys = self.keys.wrapping_add(1);
        }
        self.emitter = (age < 26).then_some(age + 1);
    }

    /// Draws and updates the lines at the current source point.
    fn lines(&mut self) -> Vec<EffectOperation> {
        let mut operations = Vec::new();
        for line in &mut self.lines {
            // A zero scale draws nothing.
            if line.transverse > 0 && line.longitudinal > 0 {
                let (y, x, z) = line.rotation.to_euler(EulerRot::YXZ);
                operations.push(continued(
                    SpriteDraw {
                        bank: LINE,
                        palette: 0,
                        group: 0,
                        point: self.source,
                        scale: Vec2::new(line.transverse as f32, line.longitudinal as f32) / 4096.0,
                        gray: 1.0,
                        orientation: SpriteOrientation::Euler {
                            basis: SpriteBasis::Frame(BasisFrame::Anchor),
                            angles: VectorSpread::Fixed {
                                value: Vec3::new(x, y, z),
                            },
                            rates: VectorSpread::Fixed { value: Vec3::ZERO },
                        },
                        roll: 0.0,
                    }
                    .operation(),
                    line.key,
                ));
            }
            if line.age < 5 {
                line.transverse = word(line.transverse + line.transverse_step);
            } else {
                line.transverse = word(line.transverse - line.transverse_step);
                line.transverse_step = word(line.transverse_step + (line.transverse_step >> 5));
                line.transverse = line.transverse.max(0);
            }
            line.longitudinal = word(line.longitudinal + line.longitudinal_step);
            line.longitudinal_step = word(line.longitudinal_step + (line.longitudinal_step >> 5));
            line.longitudinal = line.longitudinal.min(0x7000);
            line.age += 1;
        }
        self.lines.retain(|line| line.age <= 10);
        operations
    }

    /// Draws and updates the flash.
    fn flash(&mut self) -> Vec<EffectOperation> {
        let Some(flash) = self.flash.as_mut() else {
            return Vec::new();
        };
        let fade = if flash.age == 0 {
            0
        } else {
            (flash.age - 1) * 819
        };
        let operation = continued(
            camera_mesh(FLASH, flash.point, flash.scale, color::inverse_level(fade)),
            flash.key,
        );
        flash.scale = word(flash.scale + flash.step).min(0x7000);
        flash.step = word(flash.step + (flash.step >> 3));
        flash.age += 1;
        if flash.age > 6 {
            self.flash = None;
        }
        vec![operation]
    }

    /// Runs the late paths' births of rings, trails and bursts.
    fn paths(&mut self, random: &mut SmallRng) {
        for index in 0..self.paths.len() {
            let Some(path) = self.paths.get(index).cloned() else {
                continue;
            };
            if path.age == 0 {
                if self.bank % 2 == 0 {
                    // Native -Z is Bevy +Z.
                    let rotation = world(self.direction)
                        .try_normalize()
                        .map_or(Quat::IDENTITY, |to| Quat::from_rotation_arc(Vec3::Z, to));
                    self.rings.push(Grower {
                        point: self.source,
                        scale: 0x61d,
                        step: 0x61d,
                        rotation,
                        age: 0,
                        key: self.keys,
                    });
                    self.keys = self.keys.wrapping_add(1);
                }
                self.bank = (self.bank + 1) % 8;
                // The velocity truncates each component of `(path - S) / 8` toward zero.
                let velocity = (path.target - self.source) / 8;
                self.trails.push(Trail {
                    position: self.source,
                    velocity: wrap(velocity),
                    points: vec![self.source],
                    age: 0,
                });
            }
            if path.age == 11 {
                for _ in 0..3 {
                    let mut jitter = || 600 - rand_mod(random, 0x4b0);
                    let offset = IVec3::new(jitter(), jitter(), jitter());
                    let scale = Q12(0x30c0).mul(rand_mod(random, 0xa00) + 0xc00);
                    self.bursts.push(Burst {
                        point: wrap(path.target + offset),
                        scale: word(scale),
                        delay: rand_mod(random, 6),
                        age: 0,
                    });
                }
            }
            if let Some(path) = self.paths.get_mut(index) {
                path.age += 1;
            }
        }
        self.paths.retain(|path| path.age <= 11);
    }

    /// Draws and updates the rings.
    fn rings(&mut self) -> Vec<EffectOperation> {
        let mut operations = Vec::new();
        for ring in &mut self.rings {
            let fade = if ring.age < 4 {
                0
            } else {
                (ring.age - 4) * 682
            };
            operations.push(continued(
                MeshDraw {
                    mesh: RING,
                    point: ring.point,
                    rotation: ring.rotation,
                    scale: Vec3::splat(Q12(ring.scale).to_f32()),
                    factor: color::inverse_level(fade),
                }
                .operation(),
                ring.key,
            ));
            ring.scale = word(ring.scale + ring.step);
            ring.step = word(ring.step + (ring.step >> 4));
            ring.age += 1;
        }
        self.rings.retain(|ring| ring.age <= 10);
        operations
    }

    /// Draws and updates the trails.
    fn trails(&mut self) -> Vec<EffectOperation> {
        let mut operations = Vec::new();
        for trail in &mut self.trails {
            let shown = trail.points.len().saturating_sub(5);
            let mut scale = 3200;
            for point in trail.points.iter().skip(shown) {
                operations.push(facing(TAMA, 0, *point, scale, 1.0, -(scale >> 4)));
                scale += scale / 3;
            }
            trail.points.push(trail.position);
            if trail.age < 8 {
                trail.position = wrap(trail.position + trail.velocity);
            }
            trail.age += 1;
        }
        self.trails.retain(|trail| trail.age <= 11);
        operations
    }

    /// Draws and updates the bursts.
    fn bursts(&mut self) -> Vec<EffectOperation> {
        let mut operations = Vec::new();
        for burst in &mut self.bursts {
            if burst.delay > 0 {
                burst.delay -= 1;
                continue;
            }
            operations.push(facing(
                EXP,
                burst.age as usize,
                burst.point,
                burst.scale,
                1.0,
                -(burst.scale >> 3),
            ));
            burst.age += 1;
        }
        self.bursts.retain(|burst| burst.age <= 15);
        operations
    }
}

impl EffectBehavior for Weapon3 {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut operations = Vec::new();
        // The invocation placement is the target-mask center.
        let target = native(context.origin);
        if age <= REFRESH_LAST {
            let source = context
                .source
                .as_ref()
                .context("weapon3 requires the acting actor")?;
            let point = source
                .attachments
                .get(SOURCE_SELECTOR)
                .cloned()
                .flatten()
                .context("weapon3 requires the acting actor's attachment selector 9")?;
            self.source = native(point);
            self.height = word((source.extent / BATTLE_SCALE) as i32 + 0x100);
            self.direction = normalize_exact(target - self.source).0;
        }
        let sound = |sound: u16| {
            SoundRecipe::at(
                sound,
                EffectAnchor::source(PointSelection::Attachment(SOURCE_SELECTOR)),
            )
        };
        if age == 0 {
            operations.push(world_frame());
            let samples = (0..=RETIRE_AGE).map(stage_weight).collect();
            operations.push(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(samples),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Modulate,
            });
        }
        match age {
            6 => operations.push(EffectOperation::sound(sound(BUBBLE_SOUND))),
            20 => operations.push(EffectOperation::Sound {
                voice: SoundVoice::Channel(SoundChannel::Channel2),
                recipe: sound(LINE_SOUND),
            }),
            44 => operations.push(EffectOperation::sound(sound(CLOSING_SOUND))),
            // The scene moves by native Y `+80` on odd ages, so the camera moves the
            // other way: native camera Y `-80` is Bevy Y `+80 * 0.01 = 0.8`.
            SHAKE_AGE => operations.push(EffectOperation::Camera(CameraRecipe::lift(
                (0..u32::from(SHAKE_TICKS)).map(|index| {
                    if (SHAKE_AGE + index) % 2 == 1 {
                        80.0 * BATTLE_SCALE
                    } else {
                        0.0
                    }
                }),
                CameraLift::View,
            ))),
            _ => {}
        }
        if age <= RETIRE_AGE {
            self.owner(age, target, context);
        }
        // Children draw in their creation order; births of this tick draw now.
        operations.extend(self.bubbles());
        operations.extend(self.balls());
        self.emitter(&mut context.random);
        operations.extend(self.lines());
        operations.extend(self.flash());
        self.paths(&mut context.random);
        operations.extend(self.rings());
        operations.extend(self.trails());
        operations.extend(self.bursts());
        let mut root = context.branch(None, 0);
        root.start_all(operations)?;
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        let done = self.bubbles.is_empty()
            && self.balls.is_empty()
            && self.emitter.is_none()
            && self.lines.is_empty()
            && self.flash.is_none()
            && self.paths.is_empty()
            && self.rings.is_empty()
            && self.trails.is_empty()
            && self.bursts.is_empty();
        Ok(Flow::until(age >= RETIRE_AGE && done))
    }
}
