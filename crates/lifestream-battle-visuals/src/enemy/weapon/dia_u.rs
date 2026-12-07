//! Defines DIA_U, the beam that Diamond Flash gathers at the acting enemy and releases over the recipients.
//!
//! Diamond Flash plays [`DIA_U`](crate::enemy::weapon::dia_u::DIA_U) (enemy effect `0x9b`).
//! [`DiaU`] is a mask-wide owner: on age 0 it saves the acting enemy's attachment selector 9 point
//! `S`, the target-mask center `T` (the invocation placement, native Y 0) and the direction basis
//! `D` of `(T.x, T.y - 800, T.z) - S`. Every child draws at native points once per battle frame,
//! with the original's integer rules.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Requests the stage fade `0xe00` over 20 ticks (black stage color); starts `HIKARI1`; sound `0x2a8`. |
//! | 0..=19 | Starts one `HIKARI` per age. |
//! | 10..=24 | Starts four `LINE` meshes per age. |
//! | 30 | Sound `0x12e` on channel 2. |
//! | 30..=59 | Starts four `GAN` sets per age. |
//! | 35..=49 | Starts three `BAKU1` sprites per age. |
//! | 40..=54 | Starts three `KEMU` sprites per age. |
//! | 60, 65, 70 | Starts a `SENKOU2` flash. |
//! | 60 | Starts `HADO` and the `TAMA` core; enables the smoke steering about `(T.x, -1000)`. |
//! | 70 | Starts the gray screen overlay; sound `0x176`. |
//! | 80 | Stops channel 2 and reveals every result. |
//! | 89 | Requests the stage fade 0 over 10 ticks; the owner retires. |
//!
//! A stage fade request steps the fade, held at sixteen fraction bits, by
//! `1/n` of the remaining distance on each of the next `n` ticks. The arena
//! darkens by `min(f >> 4, 255) / 255` for the Q12 fade `f`.
//!
//! # Children
//!
//! Children draw on their birth tick, then update. `BAKU1` sprites run in the
//! actor callback pass, which runs before the effect pass, so they draw from
//! the tick after their birth.
//!
//! | Child | Ages | Draw |
//! | --- | --- | --- |
//! | `HIKARI1` | 0..=79 | Camera axes at `S`, Q12 scale `sin(age * 12) * 0x6000 >> 12`, fade `0x1000 - sin(age * 25)`. |
//! | `HIKARI` | 0..=14 | Camera axes, X turn `-0x400`, Q12 scale `sin(age * 68) * 0x800 >> 12`, full color. |
//! | `LINE` | 0..=14 | `S + R * (0, 0, d)` with `R` the Euler turn (X, then Y, then Z) of its angles, turned `R * Rx(0x400)`, Q12 scale `(0x6000, 0x3000, 0x3000)`, fade `cos(age * 68)`; `d` starts at 8000 and falls by 533 after each draw. |
//! | `SENKOU2` | 0..=19 | Camera axes at `S`, X turn `-0x400`, Q12 scale `sin(age * 51) * 0x6000 >> 12`, fade `sin(age * 51)`. |
//! | `GAN` | 0..=7 | Three meshes `GAN1..3` or `GAN4..6` in the direction basis of the velocity, Q12 scale `(0x1000, 0x1000, 0x1000 + sin(age * 128))`; ends early when native Y passes 0. |
//! | `KEMU` | to the group count | `KEMU1` (10 groups) or `KEMU2` (16), camera-facing, Q12 scale `0x4000`, group `age >> 1`, gray `10 * life`. |
//! | `BAKU1` | 0..=15 | Camera-facing, Q12 scale `0x2800`, group `age`, opaque packets. |
//! | `HADO` | 0..=19 | `HADO1`, then `HADO`, at `S`, turned `D * Rx(-0x400)`, Q12 scale `(0x6000 - 450 * age, 1800 * min(age, 6), 0x6000 - 450 * age)`, fade `sin(age * 51) * 0x800 >> 12`. |
//! | `TAMA` | 0..=5 | `TAMA1`, `TAMA2`, `MOTO`, turned `D * Rx(-0x400)`, Q12 scale `0x4800`, control `cos(age * 51) * 0x80 >> 12`; then `KOU` group `age % 2`, Q12 scale `0x4000`, gray `sin(age * 51) * 0x80 >> 12`. Moves by `D * (0, 0, 1200)` and starts a `SOTO` at the new point. |
//! | `SOTO` | 3..=19 | Turned `D * Rx(-0x400)`, Q12 scale `0x6000 - 600 * age`, fade `sin(age * 51)`. |
//! | Overlay | 0..=29 | Additive gray screen quad `(sin(age * 68) * 255 >> 12) & 0xff`. |
//!
//! "Camera axes" places the mesh in the camera's axes at its point, moved
//! 1000 native units toward the camera along the camera ray. A fade `f`
//! keeps `(255 - (f >> 4)) / 255` of the mesh RGB; a control `c` keeps
//! `2c / 255` below `0x80`. Every mesh worker except `TAMA` sets the packed
//! tint to black, and `TAMA` draws after `HADO`, so every mesh draws under a
//! black tint.
//!
//! # Births
//!
//! - `HIKARI` starts at `S + Rxyz(a, b, 0) * (0, 0, 4000)` for `a, b` in
//!   `-800..=799` (Z, then Y, then X turns) and moves by `trunc(-offset / 15)`
//!   after each draw.
//! - `LINE` angles are `(r % 1600 - 800, 0, r & 0xfff)`.
//! - `GAN` starts at `S + (cos a * 600 >> 12, sin a * 600 >> 12, 0)` and flies
//!   toward `(T.x + cos a * 2000 >> 12, 0, T.z - sin a * 2000 >> 12)` at 1000
//!   native units per tick.
//! - `KEMU` and `BAKU1` start at `T + R * (0, -m, 0)` with `R` the Euler turn
//!   (Z, then X, then Y) of `((r & 0x7ff) - 0x400, r & 0xfff, 0)` and
//!   magnitude `m = r % 1500` (`KEMU`) or `r % 1200` (`BAKU1`); they move by
//!   `trunc(offset / 4)`, which loses `trunc(v / 8)` before each move.
//! - From age 60, each `KEMU` move also loses one of 12 lives, ends at zero,
//!   and pushes the sprite out of a 2000-unit native X/Y circle about
//!   `(T.x, -1000)` by `trunc((2000 - r) * 400 / 2000)`.
//!
//! # Differences
//!
//! - `BAKU1` sprites with the random bit select palette row 1 through the
//!   request override. The `BAKU1` texture holds one palette; the PC renderer
//!   falls back to row 0 and the PlayStation reads a framebuffer row.
//!   Lifestream draws every `BAKU1` sprite with the texture's palette.
//! - `S`, `D`, the smoke steering and its latch are globals that a later cast
//!   replaces for the running children. Lifestream keeps them per invocation
//!   (shared-state side effect between casts).
//! - The children update in callback slot order. Lifestream updates them in
//!   creation order and starts every effect-pass child on its birth tick
//!   (slot order).

use super::super::frames::{continued, world_frame, MeshDraw, SpriteDraw, WORLD};
use crate::native::{native, turn_trunc, word, world, wrap};
use crate::random::{centered, rand15, rand_mod};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Q12Vec3, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{euler_xyz, euler_yxz, euler_zyx, from_native_matrix};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, QuadSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId,
        MeshMotion, MeshRecipe, MeshSample, PointSelection, ScreenOrigin, SoundRecipe, SoundVoice,
        SpriteAssetId,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use crate::direction_basis;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_types::SoundChannel;
use rand::rngs::SmallRng;
use std::{borrow::Cow, sync::Arc};

const START_SOUND: u16 = 0x2a8;
const GAN_SOUND: u16 = 0x12e;
const OVERLAY_SOUND: u16 = 0x176;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F64RoundMasked;

/// Declares the DIA_U meshes, sprite banks, overlay quad and dispatch entry.
///
/// Meshes use descriptor flags `0x00b1` (additive) and multiplier 25, except
/// `MOTO` (50). `SENKOU2` and `GAN2..6` load from the battle root. Sprites use
/// descriptor flags `0x2a39` (additive) with single-palette images.
pub(crate) static DIA_U: EffectScript = EffectScript {
    name: "dia_u",
    assets: &[
        mesh(SENKOU.0, "ff7/data/battle/senkou2.rsd", 25.0),
        mesh(HIKARI.0, "ff7/data/battle/weapon/dia_u/hikari.rsd", 25.0),
        mesh(HIKARI1.0, "ff7/data/battle/weapon/dia_u/hikari1.rsd", 25.0),
        mesh(LINE.0, "ff7/data/battle/weapon/dia_u/line.rsd", 25.0),
        mesh(GAN[0].0, "ff7/data/battle/weapon/dia_u/gan1.rsd", 25.0),
        mesh(GAN[1].0, "ff7/data/battle/gan2.rsd", 25.0),
        mesh(GAN[2].0, "ff7/data/battle/gan3.rsd", 25.0),
        mesh(GAN[3].0, "ff7/data/battle/gan4.rsd", 25.0),
        mesh(GAN[4].0, "ff7/data/battle/gan5.rsd", 25.0),
        mesh(GAN[5].0, "ff7/data/battle/gan6.rsd", 25.0),
        mesh(TAMA[0].0, "ff7/data/battle/weapon/dia_u/tama1.rsd", 25.0),
        mesh(TAMA[1].0, "ff7/data/battle/weapon/dia_u/tama2.rsd", 25.0),
        mesh(TAMA[2].0, "ff7/data/battle/weapon/dia_u/moto.rsd", 50.0),
        mesh(HADO[0].0, "ff7/data/battle/weapon/dia_u/hado1.rsd", 25.0),
        mesh(HADO[1].0, "ff7/data/battle/weapon/dia_u/hado.rsd", 25.0),
        mesh(SOTO.0, "ff7/data/battle/weapon/dia_u/soto.rsd", 25.0),
        sprite(
            KEMU[0].0,
            "ff7/data/battle/weapon/dia_u/kemu1.s",
            "ff7/data/battle/weapon/dia_u/kemu1.tex",
            KEMU_GROUPS[0],
            EffectBlend::Additive,
        ),
        sprite(
            KEMU[1].0,
            "ff7/data/battle/weapon/dia_u/kemu2.s",
            "ff7/data/battle/kemu2.tex",
            KEMU_GROUPS[1],
            EffectBlend::Additive,
        ),
        // Descriptor 18 has flags 0x2a39, the additive sprite material of the
        // smoke and light descriptors; the sprite emitter ignores the request
        // command 0x2c.
        sprite(
            BAKU.0,
            "ff7/data/battle/weapon/dia_u/baku1.s",
            "ff7/data/battle/weapon/dia_u/baku1.tex",
            16,
            EffectBlend::Additive,
        ),
        sprite(
            KOU.0,
            "ff7/data/battle/weapon/dia_u/kou.s",
            "ff7/data/battle/kou.tex",
            2,
            EffectBlend::Additive,
        ),
        EffectAsset::Quad(QuadSource::viewport(OVERLAY, EffectBlend::Additive)),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Declares an additive mesh with its descriptor multiplier.
const fn mesh(asset: usize, descriptor: &'static str, scale: f32) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale,
        ..MeshSource::new(asset, descriptor, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Declares a sprite bank from its table, image, group count and blend.
const fn sprite(
    asset: usize,
    table: &'static str,
    image: &'static str,
    groups: usize,
    blend: EffectBlend,
) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource::new(
        asset,
        table,
        SpriteTextures::Single(image),
        SpriteFrames::Range {
            start: 0,
            end: groups,
        },
        blend,
    ))
}

/// Identifies the `SENKOU2` mesh.
const SENKOU: MeshAssetId = MeshAssetId(0);
/// Identifies the `HIKARI` mesh.
const HIKARI: MeshAssetId = MeshAssetId(1);
/// Identifies the `HIKARI1` mesh.
const HIKARI1: MeshAssetId = MeshAssetId(2);
/// Identifies the `LINE` mesh.
const LINE: MeshAssetId = MeshAssetId(3);
/// Identifies the `GAN1..6` meshes.
const GAN: [MeshAssetId; 6] = [
    MeshAssetId(4),
    MeshAssetId(5),
    MeshAssetId(6),
    MeshAssetId(7),
    MeshAssetId(8),
    MeshAssetId(9),
];
/// Identifies the `TAMA1`, `TAMA2` and `MOTO` meshes in draw order.
const TAMA: [MeshAssetId; 3] = [MeshAssetId(10), MeshAssetId(11), MeshAssetId(12)];
/// Identifies the `HADO1` and `HADO` meshes in draw order.
const HADO: [MeshAssetId; 2] = [MeshAssetId(13), MeshAssetId(14)];

/// Continuity key of the `HIKARI1` glow.
const GLOW_KEY: u16 = 0;
/// Continuity keys of the `HADO` meshes.
const WAVE_KEY: u16 = 1;
/// Continuity keys of the `TAMA` core meshes and the `KOU` sprite after them.
const CORE_KEY: u16 = 3;
/// First continuity key of the started children.
const CHILD_KEY: u16 = 8;
/// Identifies the `SOTO` mesh.
const SOTO: MeshAssetId = MeshAssetId(15);
/// Identifies the overlay quad.
const OVERLAY: MeshAssetId = MeshAssetId(16);
/// Identifies the `KEMU1` and `KEMU2` banks.
const KEMU: [SpriteAssetId; 2] = [SpriteAssetId(0), SpriteAssetId(1)];
/// Lists the group counts of the `KEMU1` and `KEMU2` tables.
const KEMU_GROUPS: [usize; 2] = [10, 16];
/// Identifies the `BAKU1` bank.
const BAKU: SpriteAssetId = SpriteAssetId(2);
/// Identifies the `KOU` bank.
const KOU: SpriteAssetId = SpriteAssetId(3);

/// Defines the acting enemy's attachment selector that supplies `S`.
const SOURCE_SELECTOR: usize = 9;
/// Defines the age that starts the core and enables the smoke steering.
const CORE_AGE: u32 = 60;
/// Defines the age that reveals the results.
const REVEAL_AGE: u32 = 80;
/// Defines the age on which the owner retires.
const RETIRE_AGE: u32 = 89;
/// Defines the duration of the closing stage fade request in battle frames.
const CLOSE_TICKS: u32 = 10;
/// Defines the native camera-ray offset of the camera-axes meshes: 1000 toward the camera.
const RAY: i32 = -1000;

/// Plays the DIA_U owner and simulates its children.
///
/// Action bindings must supply the acting actor's attachment selector 9 and
/// the target-mask center as the invocation placement.
#[derive(Clone)]
struct DiaU {
    /// Native source point `S`.
    source: IVec3,
    /// Native target-mask center `T`.
    center: IVec3,
    /// Native direction basis `D`.
    basis: Mat3,
    /// Whether the smoke steering is active.
    steering: bool,
    /// `HIKARI1` age, once it exists.
    glow: Option<i32>,
    /// Live `HIKARI` meshes.
    sparks: Vec<Mover>,
    /// Live `LINE` meshes.
    lines: Vec<Line>,
    /// Live `SENKOU2` flash ages and continuity keys.
    flashes: Vec<(i32, u16)>,
    /// Live `GAN` sets.
    shots: Vec<Shot>,
    /// Live `KEMU` sprites.
    smoke: Vec<Puff>,
    /// `BAKU1` sprites born on this tick; they draw from the next tick.
    blasts_born: Vec<Puff>,
    /// Live `BAKU1` sprites.
    blasts: Vec<Puff>,
    /// `HADO` age, once it exists.
    wave: Option<i32>,
    /// `TAMA` core, once it exists.
    core: Option<Mover>,
    /// Live `SOTO` meshes: native point, age and continuity key.
    shells: Vec<(IVec3, i32, u16)>,
    /// Continuity key of the next started child.
    keys: u16,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: DiaU = DiaU {
    source: IVec3::ZERO,
    center: IVec3::ZERO,
    basis: Mat3::IDENTITY,
    steering: false,
    glow: None,
    sparks: Vec::new(),
    lines: Vec::new(),
    flashes: Vec::new(),
    shots: Vec::new(),
    smoke: Vec::new(),
    blasts_born: Vec::new(),
    blasts: Vec::new(),
    wave: None,
    core: None,
    shells: Vec::new(),
    keys: CHILD_KEY,
};

/// Stores a mesh that moves by a fixed velocity.
#[derive(Clone)]
struct Mover {
    /// Native position.
    position: IVec3,
    /// Native velocity per battle frame.
    velocity: IVec3,
    /// Child age.
    age: i32,
    /// Continuity key of the draw.
    key: u16,
}

/// Stores a `LINE` mesh.
#[derive(Clone)]
struct Line {
    /// Bevy rotation `R` of the line's native Euler angles.
    rotation: Quat,
    /// Native distance from `S` along `R * Z`.
    distance: i32,
    /// Line age.
    age: i32,
    /// Continuity key of the line mesh.
    key: u16,
}

/// Stores a `GAN` set.
#[derive(Clone)]
struct Shot {
    /// Native position.
    position: IVec3,
    /// Native velocity per battle frame.
    velocity: IVec3,
    /// Whether the set draws `GAN4..6`.
    second: bool,
    /// Set age.
    age: i32,
    /// First of the three continuity keys of the set.
    key: u16,
}

/// Stores a `KEMU` or `BAKU1` sprite.
#[derive(Clone)]
struct Puff {
    /// Native position.
    position: IVec3,
    /// Native velocity per battle frame.
    velocity: IVec3,
    /// Bank index: `KEMU2` for `KEMU`; the palette override bit for `BAKU1`.
    variant: bool,
    /// Remaining lives of a `KEMU` sprite.
    life: i32,
    /// Sprite age.
    age: i32,
    /// Continuity key of the sprite.
    key: u16,
}

/// Returns the stage fade weights from age 0 through the end of the closing request.
///
/// Age 0 requests Q12 `0xe00` over 20 ticks and [`RETIRE_AGE`] requests zero
/// over [`CLOSE_TICKS`]. Each request steps the fade, held at sixteen fraction
/// bits, by `1/n` of the remaining distance on each later tick.
fn stage_fade() -> Vec<f32> {
    let mut value: i64 = 0;
    let mut step: i64 = 0;
    let mut remaining = 0;
    (0..=RETIRE_AGE + CLOSE_TICKS)
        .map(|age| {
            let request = match age {
                0 => Some((0xe00_i64, 20)),
                RETIRE_AGE => Some((0, CLOSE_TICKS as i64)),
                _ => None,
            };
            if let Some((target, ticks)) = request {
                step = ((target << 16) - value) / ticks;
                remaining = ticks;
            }
            let weight = color::stage_weight((value >> 16) as i32);
            if remaining > 0 {
                value += step;
                remaining -= 1;
            }
            weight
        })
        .collect()
}

/// Builds a one-frame mesh in camera axes at a native point.
///
/// `angles` are native Euler angles in camera axes, `scale` is Q12 and the
/// mesh moves [`RAY`] native units along the camera ray, converted at 0.01.
fn camera_mesh(
    mesh: MeshAssetId,
    point: IVec3,
    angles: IVec3,
    scale: i32,
    factor: f32,
) -> EffectOperation {
    let sample = MeshSample {
        transform: Transform {
            rotation: euler_yxz(angles),
            scale: Vec3::splat(Q12(scale).to_f32()),
            ..Transform::IDENTITY
        },
        display_mix: color::keep(factor),
        radial: RAY as f32 * BATTLE_SCALE,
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

/// Builds the gray screen overlay for its 30 ages.
///
/// The raw gray byte `(sin(age * 68) * 255 >> 12) & 0xff` is packet color: byte / 255.
fn overlay() -> EffectOperation {
    let samples: Arc<[MeshSample]> = (0..30)
        .map(|age| {
            let gray = color::flat(TRIG.sin(Angle(age * 68)).mul(255) & 0xff);
            MeshSample {
                display_mix: Vec4::new(gray, gray, gray, 1.0),
                ..MeshSample::IDENTITY
            }
        })
        .collect();
    EffectOperation::Mesh(MeshRecipe {
        mesh: OVERLAY,
        motion: Some(MeshMotion::Screen(ScreenOrigin::CENTER)),
        animation: MeshAnimation::Samples(samples),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds a `KEMU` or `BAKU1` sprite at `T + R * (0, -m, 0)` for the magnitude range `0..range`.
fn puff(random: &mut SmallRng, center: IVec3, range: i32, key: u16) -> Puff {
    // The original draws a turn that it does not use.
    let _ = rand15(random);
    let magnitude = -rand_mod(random, range);
    let first = (rand15(random) & 0x7ff) - 0x400;
    let second = rand15(random) & 0xfff;
    let offset = wrap(turn_trunc(
        euler_yxz(IVec3::new(first, second, 0)),
        IVec3::new(0, magnitude, 0),
    ));
    Puff {
        position: wrap(center + offset),
        // The velocity truncates each component of `offset / 4` toward zero.
        velocity: offset / 4,
        variant: rand15(random) & 1 == 1,
        life: 12,
        age: 0,
        key,
    }
}

/// Damps a velocity by `trunc(v / 8)` and moves a position by it.
fn damp(puff: &mut Puff) {
    puff.velocity = wrap(puff.velocity - puff.velocity / 8);
    puff.position = wrap(puff.position + puff.velocity);
}

impl DiaU {
    /// Runs the owner's births for an age.
    fn owner(&mut self, age: u32, random: &mut SmallRng) {
        if age == 0 {
            self.glow = Some(0);
        }
        if age < 20 {
            let first = centered(random, 1600);
            let second = centered(random, 1600);
            let offset = wrap(turn_trunc(
                euler_xyz(IVec3::new(first, second, 0)),
                IVec3::new(0, 0, 4000),
            ));
            self.sparks.push(Mover {
                position: wrap(self.source + offset),
                // The velocity truncates each component of `-offset / 15` toward zero.
                velocity: -offset / 15,
                age: 0,
                key: self.keys,
            });
            self.keys = self.keys.wrapping_add(1);
        }
        if (10..=24).contains(&age) {
            for _ in 0..4 {
                let first = centered(random, 1600);
                let third = rand15(random) & 0xfff;
                self.lines.push(Line {
                    rotation: euler_zyx(IVec3::new(first, 0, third)),
                    distance: 8000,
                    age: 0,
                    key: self.keys,
                });
                self.keys = self.keys.wrapping_add(1);
            }
        }
        if (60..=70).contains(&age) && age.is_multiple_of(5) {
            self.flashes.push((0, self.keys));
            self.keys = self.keys.wrapping_add(1);
        }
        if (30..=59).contains(&age) {
            for _ in 0..4 {
                let angle = rand15(random) & 0xfff;
                let (cos, sin) = (TRIG.cos(Angle(angle)), TRIG.sin(Angle(angle)));
                let start = wrap(IVec3::new(
                    self.source.x + (cos.mul(600)),
                    self.source.y + (sin.mul(600)),
                    self.source.z,
                ));
                let target = IVec3::new(
                    self.center.x + (cos.mul(2000)),
                    0,
                    self.center.z - (sin.mul(2000)),
                );
                let unit = wrap(target - start).as_vec3().normalize_or_zero() * 4096.0;
                self.shots.push(Shot {
                    position: start,
                    velocity: wrap(Q12Vec3(unit.trunc().as_ivec3()).scale(1000)),
                    second: rand15(random) & 1 == 1,
                    age: 0,
                    key: self.keys,
                });
                self.keys = self.keys.wrapping_add(3);
            }
        }
        if (35..=49).contains(&age) {
            for _ in 0..3 {
                let blast = puff(random, self.center, 1200, self.keys);
                self.keys = self.keys.wrapping_add(1);
                self.blasts_born.push(blast);
            }
        }
        if (40..=54).contains(&age) {
            for _ in 0..3 {
                let smoke = puff(random, self.center, 1500, self.keys);
                self.keys = self.keys.wrapping_add(1);
                self.smoke.push(smoke);
            }
        }
        if age == CORE_AGE {
            self.wave = Some(0);
            let velocity = wrap(turn_trunc(
                from_native_matrix(&self.basis),
                IVec3::new(0, 0, 1200),
            ));
            self.core = Some(Mover {
                position: self.source,
                velocity,
                age: 0,
                key: CORE_KEY,
            });
            self.steering = true;
        }
    }

    /// Returns the Bevy rotation `D * Rx(-0x400)` of the directional meshes.
    fn directed(&self) -> Quat {
        from_native_matrix(&self.basis) * euler_yxz(IVec3::new(-0x400, 0, 0))
    }

    /// Draws and updates the `HIKARI1` glow, sparks, lines and flashes.
    fn glows(&mut self) -> Vec<EffectOperation> {
        let mut operations = Vec::new();
        if let Some(age) = self.glow {
            operations.push(continued(
                camera_mesh(
                    HIKARI1,
                    self.source,
                    IVec3::ZERO,
                    TRIG.sin(Angle(age * 12)).mul(0x6000),
                    color::inverse_level(TRIG.sin(Angle(age * 25)).complement().0),
                ),
                GLOW_KEY,
            ));
            self.glow = (age < 79).then_some(age + 1);
        }
        for spark in &mut self.sparks {
            operations.push(continued(
                camera_mesh(
                    HIKARI,
                    spark.position,
                    IVec3::new(-0x400, 0, 0),
                    TRIG.sin(Angle(spark.age * 68)).mul(0x800),
                    color::inverse_level(0),
                ),
                spark.key,
            ));
            spark.position = wrap(spark.position + spark.velocity);
            spark.age += 1;
        }
        self.sparks.retain(|spark| spark.age < 15);
        for line in &mut self.lines {
            let offset = wrap(turn_trunc(line.rotation, IVec3::new(0, 0, line.distance)));
            operations.push(continued(
                MeshDraw {
                    mesh: LINE,
                    point: wrap(self.source + offset),
                    rotation: line.rotation * euler_xyz(IVec3::new(0x400, 0, 0)),
                    scale: Vec3::new(0x6000 as f32, 0x3000 as f32, 0x3000 as f32) / 4096.0,
                    factor: color::inverse_level(TRIG.cos(Angle(line.age * 68)).0),
                }
                .operation(),
                line.key,
            ));
            line.distance = word(line.distance - 533);
            line.age += 1;
        }
        self.lines.retain(|line| line.age < 15);
        for (age, key) in &mut self.flashes {
            operations.push(continued(
                camera_mesh(
                    SENKOU,
                    self.source,
                    IVec3::new(-0x400, 0, 0),
                    TRIG.sin(Angle(*age * 51)).mul(0x6000),
                    color::inverse_level(TRIG.sin(Angle(*age * 51)).0),
                ),
                *key,
            ));
            *age += 1;
        }
        self.flashes.retain(|(age, _)| *age < 20);
        operations
    }

    /// Draws and updates the `GAN` sets.
    fn shots(&mut self) -> Vec<EffectOperation> {
        let mut operations = Vec::new();
        for shot in &mut self.shots {
            let rotation = direction_basis(shot.velocity.as_vec3())
                .map_or(Quat::IDENTITY, |basis| from_native_matrix(&basis));
            let depth = Q12(0x1000 + TRIG.sin(Angle(shot.age * 128)).0).to_f32();
            let first = if shot.second { 3 } else { 0 };
            for (key, mesh) in (shot.key..).zip(GAN.iter().skip(first).take(3)) {
                operations.push(continued(
                    MeshDraw {
                        mesh: *mesh,
                        point: shot.position,
                        rotation,
                        scale: Vec3::new(1.0, 1.0, depth),
                        factor: color::inverse_level(0),
                    }
                    .operation(),
                    key,
                ));
            }
            shot.position = wrap(shot.position + shot.velocity);
            shot.age += 1;
            if shot.position.y > 0 {
                shot.age = 8;
            }
        }
        self.shots.retain(|shot| shot.age < 8);
        operations
    }

    /// Draws and updates the `KEMU` sprites.
    fn smoke(&mut self) -> Vec<EffectOperation> {
        let mut operations = Vec::new();
        let origin = IVec2::new(self.center.x, -1000);
        for smoke in &mut self.smoke {
            let index = usize::from(smoke.variant);
            let bank = KEMU[index];
            operations.push(continued(
                SpriteDraw::facing(
                    bank,
                    0,
                    (smoke.age >> 1) as usize,
                    smoke.position,
                    4.0,
                    color::modulation(10 * smoke.life),
                )
                .operation(),
                smoke.key,
            ));
            damp(smoke);
            if self.steering {
                smoke.life -= 1;
                if smoke.life == 0 {
                    smoke.age = i32::MAX;
                    continue;
                }
                let delta = IVec2::new(
                    word(smoke.position.x - origin.x),
                    word(smoke.position.y - origin.y),
                );
                let radius = (delta.as_vec2().length().floor()) as i32;
                if radius == 0 {
                    smoke.age = i32::MAX;
                    continue;
                }
                if radius < 2000 {
                    let push = (2000 - radius) * 400 / 2000;
                    let unit = (delta.as_vec2().normalize_or_zero() * 4096.0)
                        .trunc()
                        .as_ivec2();
                    smoke.position.x += Q12(unit.x).mul(push);
                    smoke.position.y += Q12(unit.y).mul(push);
                    smoke.position = wrap(smoke.position);
                }
            }
            smoke.age += 1;
            if smoke.age >= KEMU_GROUPS[index] as i32 {
                smoke.age = i32::MAX;
            }
        }
        self.smoke.retain(|smoke| smoke.age != i32::MAX);
        operations
    }

    /// Draws and updates the `BAKU1` sprites, then admits this tick's births.
    fn blasts(&mut self) -> Vec<EffectOperation> {
        let mut operations = Vec::new();
        for blast in &mut self.blasts {
            // The sprites run in the actor callback pool, so they do not hold the action.
            operations.push(EffectOperation::detached(continued(
                SpriteDraw::facing(
                    BAKU,
                    0,
                    blast.age as usize,
                    blast.position,
                    Q12(0x2800).to_f32(),
                    1.0,
                )
                .operation(),
                blast.key,
            )));
            damp(blast);
            blast.age += 1;
        }
        self.blasts.retain(|blast| blast.age < 16);
        self.blasts.append(&mut self.blasts_born);
        operations
    }

    /// Draws and updates `HADO`, the `TAMA` core and the `SOTO` meshes.
    fn core(&mut self) -> Vec<EffectOperation> {
        let mut operations = Vec::new();
        let rotation = self.directed();
        if let Some(age) = self.wave {
            let width = Q12(0x6000 - 450 * age).to_f32();
            let height = Q12(1800 * age.min(6)).to_f32();
            for (key, mesh) in (WAVE_KEY..).zip(&HADO) {
                operations.push(continued(
                    MeshDraw {
                        mesh: *mesh,
                        point: self.source,
                        rotation,
                        scale: Vec3::new(width, height, width),
                        factor: color::inverse_level(TRIG.sin(Angle(age * 51)).mul(0x800)),
                    }
                    .operation(),
                    key,
                ));
            }
            self.wave = (age < 19).then_some(age + 1);
        }
        if let Some(core) = self.core.as_mut() {
            let age = core.age;
            for (key, mesh) in (core.key..).zip(&TAMA) {
                operations.push(continued(
                    MeshDraw {
                        mesh: *mesh,
                        point: core.position,
                        rotation,
                        scale: Vec3::splat(Q12(0x4800).to_f32()),
                        factor: color::modulation(TRIG.cos(Angle(age * 51)).mul(0x80)),
                    }
                    .operation(),
                    key,
                ));
            }
            operations.push(continued(
                SpriteDraw::facing(
                    KOU,
                    0,
                    (age % 2) as usize,
                    core.position,
                    4.0,
                    color::modulation(TRIG.sin(Angle(age * 51)).mul(0x80)),
                )
                .operation(),
                core.key + 3,
            ));
            core.position = wrap(core.position + core.velocity);
            self.shells.push((core.position, 0, self.keys));
            self.keys = self.keys.wrapping_add(1);
            core.age += 1;
            if core.age == 6 {
                self.core = None;
            }
        }
        for (point, age, key) in &mut self.shells {
            if *age >= 3 {
                operations.push(continued(
                    MeshDraw {
                        mesh: SOTO,
                        point: *point,
                        rotation,
                        scale: Vec3::splat(Q12(0x6000 - 600 * *age).to_f32()),
                        factor: color::inverse_level(TRIG.sin(Angle(*age * 51)).0),
                    }
                    .operation(),
                    *key,
                ));
            }
            *age += 1;
        }
        self.shells.retain(|(_, age, _)| *age < 20);
        operations
    }
}

impl EffectBehavior for DiaU {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut operations = Vec::new();
        let sound =
            |sound: u16| SoundRecipe::at(sound, EffectAnchor::source(PointSelection::Placement));
        if age == 0 {
            let point = context
                .source
                .as_ref()
                .and_then(|source| source.attachments.get(SOURCE_SELECTOR).cloned().flatten())
                .context("dia_u requires the acting actor's attachment selector 9")?;
            self.source = native(point);
            // The invocation placement is the target-mask center.
            self.center = native(context.origin);
            let aim = IVec3::new(self.center.x, self.center.y - 800, self.center.z);
            self.basis = direction_basis(wrap(aim - self.source).as_vec3())
                .context("dia_u requires a horizontal direction to the target-mask center")?;
            operations.push(world_frame());
            operations.push(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(stage_fade()),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Modulate,
            });
            operations.push(EffectOperation::sound(sound(START_SOUND)));
        }
        match age {
            30 => operations.push(EffectOperation::Sound {
                voice: SoundVoice::Channel(SoundChannel::Channel2),
                recipe: sound(GAN_SOUND),
            }),
            70 => {
                operations.push(overlay());
                operations.push(EffectOperation::sound(sound(OVERLAY_SOUND)));
            }
            REVEAL_AGE => operations.push(EffectOperation::StopSound(SoundChannel::Channel2)),
            _ => {}
        }
        if age <= RETIRE_AGE {
            self.owner(age, &mut context.random);
        }
        // Children draw in their creation order; births of this tick draw now.
        operations.extend(self.glows());
        operations.extend(self.shots());
        operations.extend(self.blasts());
        operations.extend(self.smoke());
        operations.extend(self.core());
        let mut root = context.branch(None, 0);
        root.start_all(operations)?;
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        let done = self.glow.is_none()
            && self.sparks.is_empty()
            && self.lines.is_empty()
            && self.flashes.is_empty()
            && self.shots.is_empty()
            && self.smoke.is_empty()
            && self.blasts.is_empty()
            && self.blasts_born.is_empty()
            && self.wave.is_none()
            && self.core.is_none()
            && self.shells.is_empty();
        Ok(Flow::until(age >= RETIRE_AGE + CLOSE_TICKS && done))
    }
}
