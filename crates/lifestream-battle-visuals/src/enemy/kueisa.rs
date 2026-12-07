//! Defines KUEISA, a rising light above the acting enemy that bursts into beams, flames and falling rocks.
//!
//! Stardust March plays [`KUEISA`](crate::enemy::kueisa::KUEISA) (enemy effect `0x20`). [`Kueisa`]
//! is a mask-wide owner: it saves the acting enemy's attachment selector 9 point `P` and aims at
//! the target-mask center `T`. Every child draws at fixed native points in world axes.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x131` at the acting enemy, mixes the arena to black and starts the core. |
//! | 13 | Raises the white screen overlay over 2 battle frames. |
//! | 15 | Lowers the overlay over 15 battle frames. |
//! | 15 | The core starts the ring, the mesh emitter and ten beams at its raised point. |
//! | 70 | Reveals every result. |
//! | 79 | The owner retires; the arena returns from black over 20 battle frames. |
//!
//! The root returns when the last child ends.
//!
//! # Children
//!
//! Children draw on their birth tick, then update.
//!
//! | Child | Ages | Draw |
//! | --- | --- | --- |
//! | Core | 0..=29 | `HIKARI1` group 0 (ages 0..=15) or 1, camera-facing, Q12 scale `0x3000 + ((sin(0x300 * age) * 0x800) >> 12)`; moves native Y by -100 after draws 0..=14. |
//! | Ring | 0..=15 | `WA`, camera-facing, Q12 scale `0x800 * (age + 1)`; age 15 gives the signed word `-0x8000`, a reflected quad of scale 8. |
//! | Beam | 0..=54 | `BIMU1` (even beams) or `BIMU2` (odd beams), a world sheet. |
//! | Emitter | 0..=49 | Three meshes at the raised point; births particles and rocks. |
//! | Particle | 0..=14 | `MARU1`, camera-facing at its saved Q12 scale `0x800..=0xfff`; moves by its velocity after each draw. |
//! | Rock | 0..=19 | `ISI1..6`, moves by its velocity after each draw and bursts below native Y -100. |
//! | Burst | 0..=19 | `BAKU1` at the rock's ground point, Q12 scale `0x1000 + 0x100 * age`, Euler `(0, 0x100 * age, 0)`. |
//!
//! The core and the ring read and then decrement a color word `w` that
//! starts at 16: the core on ages 16..=29 and the ring on every age. Within
//! a tick the core reads first. Sprites draw RGB byte `(w << 3) & 0xff`; the
//! sprite renderer doubles a byte below 128 and draws 255 otherwise. The word
//! is not clamped, so negative words draw at full brightness.
//!
//! # Beams
//!
//! Beam `i` saves native Euler `E = (r % 1024 - 512, r % 1024 + 512, 0x400)`
//! (Z, then Y, then X turns) and a cursor `r % 8` for random values `r`. Its
//! sheet turns by `O * E`, where `O` is the direction basis of `T - P'` at
//! the raised point `P'`, and scales by `(0x2000, trunc(D * 0x1000 / 2000))`
//! in Q12, with `D = |T - P'|`. The group comes from the tables
//! `[1..=16, 13..=16]` (`BIMU1`) and `[1..=8, 5..=8]` (`BIMU2`), clamped to
//! the bank's last group; the cursor advances after each draw and steps back
//! by 4 at the table end. The raw gray is `0x80` through age 47 and
//! `0x10 * (55 - age)` after.
//!
//! # Emitter
//!
//! The emitter draws three meshes per age `a` with intensity `I`. `I` rises
//! by 1 after draws 0..=7 and falls by 1 after draws 43..=49, so draws see
//! `0..=7`, then 8, then `7..=2`.
//!
//! | Mesh | Turn | Raw control |
//! | --- | --- | --- |
//! | `SOTO1..10`, selected by `a % 10` | none | `I << 4` |
//! | `ELEC1` | Euler `(0, 0x200 * a, 0x100 * a)` | `trunc((r % 64 + 64) * I / 8)` |
//! | `KUEISA` | Euler `(0, 0x40 * a, 0x40 * a)` | inverse `0x1000 - 0x200 * I` |
//!
//! A control `c` keeps RGB `2c / 255` below `0x80` and full RGB otherwise. An
//! inverse control `w` keeps `(255 - (w >> 4)) / 255` while `w >> 4 < 0x100`
//! and none otherwise. On even ages the emitter starts a particle and on ages
//! divisible by 3 a rock, both at `P'`. Their velocity is
//! `E' * O * (0, 0, trunc(D / 15))` for Euler `E'` (Z, then Y, then X turns)
//! of `(r % 1024 - 512, r % 1024 - 512, 0)` (particles) or
//! `(r % 512 - 256, r % 512 - 256, 0)` (rocks), truncated to signed words.
//!
//! Particles draw raw gray `0x80` on ages 0..=7 and `0x80 - 0x10 * (age - 7)`
//! after. Rocks draw `ISI` variant `r % 6` at Q12 scale `0x800 + 0x80 * age`
//! with Euler `(0, 0x200 * age, 0x100 * age)` and control `0x80`, then
//! `0x80 - 0x10 * (age - 12)` after age 12. After its move a rock whose native
//! Y is above -100 starts a burst at its X and Z with Y 0 and ends. Bursts use
//! control `0x80 - 6 * age`.
//!
//! Every battle frame starts with a black packed tint, and no worker of
//! this effect sets another one, so meshes that keep the current tint draw
//! with black. A black tint leaves the control factor as the only color
//! change.
//!
//! # Differences
//!
//! - The `HIKARI1` group index is a global that no cast resets: later casts
//!   start on a higher group and clamp at group 6. Lifestream draws every
//!   cast as the first one (shared-state side effect between casts).
//! - The children update in callback slot order. Lifestream updates them in
//!   creation order and starts every child on its birth tick (slot order).

use super::frames::continued;
use super::frames::{world_frame, MeshDraw, SpriteDraw};
use crate::native::{native, word, wrap};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{euler_xyz, euler_yxz, from_native_matrix};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ArenaFadeRecipe, ArenaTarget, BasisFrame, EffectAnchor, EffectOperation, MeshAssetId,
        OverlayRamp, PointSelection, SoundRecipe, SpriteAssetId, SpriteBasis, SpriteOrientation,
        VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use crate::direction_basis;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, num::NonZeroU8};

/// Declares the KUEISA meshes, sprite banks and dispatch entry.
///
/// Mesh descriptors use multiplier 25. Flags `0x00b1` (additive) apply to
/// every mesh except `ISI1..6`, whose flags `0x00b4` keep the loaded material.
/// Sprites draw over `QUASAR03`; their packed palettes select rows
/// `(palette >> 6) - 480`: `0x7948` row 5, `0x79c8` row 7, `0x7908` row 4,
/// `0x7888` row 2 and `0x78c8` row 3.
pub(crate) static KUEISA: EffectScript = EffectScript {
    name: "kueisa",
    assets: &[
        mesh(KUEISA_MESH.0, "ff7/data/battle/special/kueisa/kueisa.rsd"),
        mesh(SOTO[0].0, "ff7/data/battle/special/kueisa/soto1.rsd"),
        mesh(SOTO[1].0, "ff7/data/battle/special/kueisa/soto2.rsd"),
        mesh(SOTO[2].0, "ff7/data/battle/special/kueisa/soto3.rsd"),
        mesh(SOTO[3].0, "ff7/data/battle/special/kueisa/soto4.rsd"),
        mesh(SOTO[4].0, "ff7/data/battle/special/kueisa/soto5.rsd"),
        mesh(SOTO[5].0, "ff7/data/battle/special/kueisa/soto6.rsd"),
        mesh(SOTO[6].0, "ff7/data/battle/special/kueisa/soto7.rsd"),
        mesh(SOTO[7].0, "ff7/data/battle/special/kueisa/soto8.rsd"),
        mesh(SOTO[8].0, "ff7/data/battle/special/kueisa/soto9.rsd"),
        mesh(SOTO[9].0, "ff7/data/battle/special/kueisa/soto10.rsd"),
        mesh(ELEC.0, "ff7/data/battle/special/kueisa/elec1.rsd"),
        rock(ISI[0].0, "ff7/data/battle/special/kueisa/isi1.rsd"),
        rock(ISI[1].0, "ff7/data/battle/special/kueisa/isi2.rsd"),
        rock(ISI[2].0, "ff7/data/battle/special/kueisa/isi3.rsd"),
        rock(ISI[3].0, "ff7/data/battle/special/kueisa/isi4.rsd"),
        rock(ISI[4].0, "ff7/data/battle/special/kueisa/isi5.rsd"),
        rock(ISI[5].0, "ff7/data/battle/special/kueisa/isi6.rsd"),
        mesh(BAKU.0, "ff7/data/battle/special/kueisa/baku1.rsd"),
        sprite(CORE, "ff7/data/battle/special/kueisa/hikari1.s", 7),
        sprite(RING, "ff7/data/battle/wa.s", 1),
        sprite(PARTICLE, "ff7/data/battle/special/kueisa/maru1.s", 1),
        sprite(BIMU1, "ff7/data/battle/special/kueisa/bimu1.s", 16),
        sprite(BIMU2, "ff7/data/battle/special/kueisa/bimu2.s", 8),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Declares an additive mesh.
const fn mesh(asset: usize, descriptor: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        ..MeshSource::new(asset, descriptor, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Declares a rock mesh that keeps its loaded material blend.
const fn rock(asset: usize, descriptor: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        ..MeshSource::new(asset, descriptor, MeshBlend::Fixed(EffectBlend::Opaque))
    })
}

/// Declares a `QUASAR03` sprite bank with its group count and its row in [`PALETTES`].
const fn sprite(asset: SpriteAssetId, table: &'static str, groups: usize) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource {
        palette: PALETTES[asset.0],
        ..SpriteSource::new(
            asset.0,
            table,
            SpriteTextures::Single("ff7/data/battle/quasar03.tex"),
            SpriteFrames::Range {
                start: 0,
                end: groups,
            },
            EffectBlend::Additive,
        )
    })
}

/// Identifies the `KUEISA` mesh.
const KUEISA_MESH: MeshAssetId = MeshAssetId(0);
/// Identifies the `SOTO1..10` meshes.
const SOTO: [MeshAssetId; 10] = [
    MeshAssetId(1),
    MeshAssetId(2),
    MeshAssetId(3),
    MeshAssetId(4),
    MeshAssetId(5),
    MeshAssetId(6),
    MeshAssetId(7),
    MeshAssetId(8),
    MeshAssetId(9),
    MeshAssetId(10),
];
/// Identifies the `ELEC1` mesh.
const ELEC: MeshAssetId = MeshAssetId(11);
/// Identifies the `ISI1..6` rock meshes.
const ISI: [MeshAssetId; 6] = [
    MeshAssetId(12),
    MeshAssetId(13),
    MeshAssetId(14),
    MeshAssetId(15),
    MeshAssetId(16),
    MeshAssetId(17),
];
/// Identifies the `BAKU1` burst mesh.
const BAKU: MeshAssetId = MeshAssetId(18);
/// Identifies the `HIKARI1` core bank.
const CORE: SpriteAssetId = SpriteAssetId(0);
/// Identifies the `WA` ring bank.
const RING: SpriteAssetId = SpriteAssetId(1);
/// Identifies the `MARU1` particle bank.
const PARTICLE: SpriteAssetId = SpriteAssetId(2);
/// Identifies the `BIMU1` beam bank.
const BIMU1: SpriteAssetId = SpriteAssetId(3);
/// Identifies the `BIMU2` beam bank.
const BIMU2: SpriteAssetId = SpriteAssetId(4);

/// Lists the palette row of each sprite bank, indexed by bank identity.
const PALETTES: [u8; 5] = [5, 7, 4, 2, 3];

/// Lists the `BIMU1` group selectors; the last four entries loop.
const BIMU1_GROUPS: [usize; 20] = [
    1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 13, 14, 15, 16,
];
/// Lists the `BIMU2` group selectors; the last four entries loop.
const BIMU2_GROUPS: [usize; 12] = [1, 2, 3, 4, 5, 6, 7, 8, 5, 6, 7, 8];

/// Defines the age that reveals the results.
const REVEAL_AGE: u32 = 70;
/// Defines the age on which the owner retires.
const RETIRE_AGE: u32 = 79;
/// Defines the overlay rise duration in battle frames.
const RISE_TICKS: NonZeroU8 = match NonZeroU8::new(2) {
    Some(ticks) => ticks,
    None => NonZeroU8::MIN,
};
/// Defines the overlay fall duration in battle frames.
const REVERSE_TICKS: NonZeroU8 = match NonZeroU8::new(15) {
    Some(ticks) => ticks,
    None => NonZeroU8::MIN,
};
/// Defines the arena fade's return duration in battle frames.
const FADE_TICKS: u32 = 20;

/// Plays the KUEISA owner and simulates its children.
///
/// Action bindings must supply the acting actor's attachment selector 9 and
/// the target-mask center as the invocation placement.
#[derive(Clone)]
struct Kueisa {
    /// Native core point; it rises until core age 15.
    core: IVec3,
    /// Shared color word `w`.
    color: i32,
    /// Ring age, once the ring exists.
    ring: Option<i32>,
    /// Emitter state, once the emitter exists.
    emitter: Option<Emitter>,
    /// Live beams.
    beams: Vec<Beam>,
    /// Live particles.
    particles: Vec<Mover>,
    /// Live rocks.
    rocks: Vec<Rock>,
    /// Live bursts: native point, age and continuity key.
    bursts: Vec<(IVec3, i32, u16)>,
    /// Continuity key of the next started particle or rock.
    keys: u16,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Kueisa = Kueisa {
    core: IVec3::ZERO,
    color: 16,
    ring: None,
    emitter: None,
    beams: Vec::new(),
    particles: Vec::new(),
    rocks: Vec::new(),
    bursts: Vec::new(),
    keys: CHILD_KEY,
};

/// Continuity key of the core sprite.
const CORE_KEY: u16 = 0;
/// Continuity keys of the `ELEC` and `KUEISA` emitter meshes.
const EMITTER_KEY: u16 = 1;
/// Continuity key of the ring sprite.
const RING_KEY: u16 = 3;
/// First continuity key of the particles, rocks and bursts.
const CHILD_KEY: u16 = 4;

/// Stores the mesh emitter.
#[derive(Clone)]
struct Emitter {
    /// Emitter age.
    age: i32,
    /// Intensity `I`.
    intensity: i32,
    /// Native direction basis `O` toward the target-mask center.
    basis: Mat3,
    /// Native start velocity length `trunc(D / 15)`.
    speed: i32,
}

/// Stores a beam.
#[derive(Clone)]
struct Beam {
    /// Bevy rotation of `O * E`.
    rotation: Quat,
    /// Dimensionless sheet Y scale.
    length: f32,
    /// Group table cursor.
    cursor: usize,
    /// Whether the beam draws `BIMU2`.
    odd: bool,
    /// Beam age.
    age: i32,
}

/// Stores a particle.
#[derive(Clone)]
struct Mover {
    /// Native position.
    position: IVec3,
    /// Native velocity per battle frame.
    velocity: IVec3,
    /// Q12 scale.
    scale: i32,
    /// Particle age.
    age: i32,
    /// Continuity key of the draw; a rock's burst uses the next key.
    key: u16,
}

/// Stores a rock.
#[derive(Clone)]
struct Rock {
    /// Position, velocity and age; the scale derives from the age.
    mover: Mover,
    /// `ISI` variant in `0..6`.
    variant: usize,
}

/// Builds a one-frame sprite of `bank` group `group` at native `point`.
fn sprite_frame(
    bank: SpriteAssetId,
    group: usize,
    point: IVec3,
    scale: Vec2,
    gray: f32,
    orientation: SpriteOrientation,
) -> EffectOperation {
    SpriteDraw {
        palette: PALETTES.get(bank.0).cloned().unwrap_or(0),
        bank,
        group,
        point,
        scale,
        gray,
        orientation,
        roll: 0.0,
    }
    .operation()
}

/// Builds a one-frame mesh at native `point` with a Bevy rotation, a Q12 uniform scale and an RGB factor.
fn mesh_frame(
    mesh: MeshAssetId,
    point: IVec3,
    rotation: Quat,
    scale: i32,
    factor: f32,
) -> EffectOperation {
    MeshDraw {
        mesh,
        point,
        rotation,
        scale: Vec3::splat(Q12(scale).to_f32()),
        factor,
    }
    .operation()
}

/// Returns the native velocity `E * O * (0, 0, speed)` for native Euler `E` (Z, then Y, then X turns), truncated to signed words.
fn launch(basis: &Mat3, angles: IVec3, speed: i32) -> IVec3 {
    let forward = *basis * Vec3::new(0.0, 0.0, speed as f32);
    // Native and Bevy axes differ by the sign of Y and Z.
    let flip = Vec3::new(1.0, -1.0, -1.0);
    let turned = euler_xyz(angles) * (forward * flip) * flip;
    wrap(turned.trunc().as_ivec3())
}

impl Kueisa {
    /// Draws and updates the core, which starts the other children after its age 15 draw.
    fn core(
        &mut self,
        age: i32,
        target: IVec3,
        context: &mut EffectContext,
    ) -> Vec<EffectOperation> {
        let mut operations = Vec::new();
        let scale = Q12(0x3000 + Trig::F64RoundMasked.sin(Angle(age * 0x300)).mul(0x800)).to_f32();
        let group = usize::from(age > 15);
        operations.push(continued(
            sprite_frame(
                CORE,
                group,
                self.core,
                Vec2::splat(scale),
                color::modulation((self.color << 3) & 0xff),
                SpriteOrientation::Camera,
            ),
            CORE_KEY,
        ));
        if age < 15 {
            self.core.y -= 100;
        }
        if age == 15 {
            self.ring = Some(0);
            // The original stores the difference in signed words.
            let difference = wrap(target - self.core);
            let basis = direction_basis(difference.as_vec3()).unwrap_or(Mat3::ZERO);
            let distance = word(difference.as_vec3().length().floor() as i32);
            let length = Q12(i32::from(Q12::ratio(distance, 2000).0 as i16)).to_f32();
            self.emitter = Some(Emitter {
                age: 0,
                intensity: 0,
                basis,
                speed: distance / 15,
            });
            for index in 0..10 {
                let angles = IVec3::new(
                    context.random.random_range(0..0x400) - 0x200,
                    context.random.random_range(0..0x400) + 0x200,
                    0x400,
                );
                self.beams.push(Beam {
                    rotation: from_native_matrix(&basis) * euler_xyz(angles),
                    length,
                    cursor: context.random.random_range(0..8),
                    odd: index % 2 == 1,
                    age: 0,
                });
            }
        }
        if age > 15 {
            self.color -= 1;
        }
        operations
    }

    /// Draws and updates the ring.
    fn ring(&mut self, age: i32) -> Vec<EffectOperation> {
        // The scale word `0x800 * (age + 1)` is signed: age 15 gives -0x8000.
        let scale = Q12(word(0x800 * (age + 1))).to_f32();
        let operation = sprite_frame(
            RING,
            0,
            self.core,
            Vec2::splat(scale),
            color::modulation((self.color << 3) & 0xff),
            SpriteOrientation::Camera,
        );
        self.color -= 1;
        self.ring = (age < 15).then_some(age + 1);
        // The reflected quad of age 15 replaces the ring without a blend through zero scale.
        if age < 15 {
            vec![continued(operation, RING_KEY)]
        } else {
            vec![operation]
        }
    }

    /// Draws and updates the emitter and its births.
    fn emitter(&mut self, context: &mut EffectContext) -> Vec<EffectOperation> {
        let Some(emitter) = self.emitter.as_mut() else {
            return Vec::new();
        };
        let age = emitter.age;
        let intensity = emitter.intensity;
        let soto = SOTO[(age % 10) as usize];
        let elec = (context.random.random_range(0..64) + 64) * intensity / 8;
        let operations = vec![
            mesh_frame(
                soto,
                self.core,
                Quat::IDENTITY,
                0x1000,
                color::modulation(intensity << 4),
            ),
            continued(
                mesh_frame(
                    ELEC,
                    self.core,
                    euler_yxz(IVec3::new(0, 0x200 * age, 0x100 * age)),
                    0x1000,
                    color::modulation(elec),
                ),
                EMITTER_KEY,
            ),
            continued(
                mesh_frame(
                    KUEISA_MESH,
                    self.core,
                    euler_yxz(IVec3::new(0, 0x40 * age, 0x40 * age)),
                    0x1000,
                    color::inverse_level(0x1000 - 0x200 * intensity),
                ),
                EMITTER_KEY + 1,
            ),
        ];
        if age < 8 {
            emitter.intensity += 1;
        }
        if age > 42 {
            emitter.intensity -= 1;
        }
        if age % 2 == 0 {
            let scale = context.random.random_range(0..0x800) + 0x800;
            let angles = IVec3::new(
                context.random.random_range(0..0x400) - 0x200,
                context.random.random_range(0..0x400) - 0x200,
                0,
            );
            self.particles.push(Mover {
                position: self.core,
                velocity: launch(&emitter.basis, angles, emitter.speed),
                scale,
                age: 0,
                key: self.keys,
            });
            self.keys = self.keys.wrapping_add(1);
        }
        if age % 3 == 0 {
            let variant = context.random.random_range(0..6);
            let angles = IVec3::new(
                context.random.random_range(0..0x200) - 0x100,
                context.random.random_range(0..0x200) - 0x100,
                0,
            );
            self.rocks.push(Rock {
                mover: Mover {
                    position: self.core,
                    velocity: launch(&emitter.basis, angles, emitter.speed),
                    scale: 0x800,
                    age: 0,
                    key: self.keys,
                },
                variant,
            });
            self.keys = self.keys.wrapping_add(2);
        }
        emitter.age += 1;
        if emitter.age == 50 {
            self.emitter = None;
        }
        operations
    }

    /// Draws and updates the beams.
    fn beams(&mut self) -> Vec<EffectOperation> {
        let mut operations = Vec::new();
        for beam in &mut self.beams {
            let (bank, table, last): (SpriteAssetId, &[usize], usize) = if beam.odd {
                (BIMU2, &BIMU2_GROUPS, 7)
            } else {
                (BIMU1, &BIMU1_GROUPS, 15)
            };
            let group = table.get(beam.cursor).cloned().unwrap_or(last).min(last);
            let raw = 0x10 * if beam.age < 47 { 8 } else { 55 - beam.age };
            // Sprite Euler angles compose `Ry * Rx * Rz` around Bevy axes.
            let (yaw, pitch, roll) = beam.rotation.to_euler(EulerRot::YXZ);
            operations.push(sprite_frame(
                bank,
                group,
                self.core,
                // Native Q12 X scale 0x2000 is 2.0.
                Vec2::new(2.0, beam.length),
                color::modulation(raw),
                SpriteOrientation::Euler {
                    basis: SpriteBasis::Frame(BasisFrame::Anchor),
                    angles: VectorSpread::Fixed {
                        value: Vec3::new(pitch, yaw, roll),
                    },
                    rates: VectorSpread::Fixed { value: Vec3::ZERO },
                },
            ));
            beam.cursor += 1;
            if beam.cursor == table.len() {
                beam.cursor -= 4;
            }
            beam.age += 1;
        }
        self.beams.retain(|beam| beam.age < 55);
        operations
    }

    /// Draws and updates the particles, rocks and bursts.
    fn debris(&mut self) -> Vec<EffectOperation> {
        let mut operations = Vec::new();
        for particle in &mut self.particles {
            let raw = if particle.age < 8 {
                0x80
            } else {
                0x80 - 0x10 * (particle.age - 7)
            };
            operations.push(continued(
                sprite_frame(
                    PARTICLE,
                    0,
                    particle.position,
                    Vec2::splat(Q12(particle.scale).to_f32()),
                    color::modulation(raw),
                    SpriteOrientation::Camera,
                ),
                particle.key,
            ));
            particle.position = wrap(particle.position + particle.velocity);
            particle.age += 1;
        }
        self.particles.retain(|particle| particle.age < 15);
        for (point, age, key) in &mut self.bursts {
            operations.push(continued(
                mesh_frame(
                    BAKU,
                    *point,
                    euler_yxz(IVec3::new(0, 0x100 * *age, 0)),
                    0x1000 + 0x100 * *age,
                    color::modulation(0x80 - 6 * *age),
                ),
                *key,
            ));
            *age += 1;
        }
        self.bursts.retain(|(_, age, _)| *age < 20);
        let mut landed = Vec::new();
        for rock in &mut self.rocks {
            let mover = &mut rock.mover;
            let raw = if mover.age <= 12 {
                0x80
            } else {
                0x80 - 0x10 * (mover.age - 12)
            };
            let mesh = ISI.get(rock.variant).cloned().unwrap_or(MeshAssetId(12));
            operations.push(continued(
                mesh_frame(
                    mesh,
                    mover.position,
                    euler_yxz(IVec3::new(0, 0x200 * mover.age, 0x100 * mover.age)),
                    mover.scale,
                    color::modulation(raw),
                ),
                mover.key,
            ));
            mover.position = wrap(mover.position + mover.velocity);
            mover.scale += 0x80;
            if mover.position.y > -100 {
                // The burst starts on the next tick, after the bursts of this tick drew.
                landed.push((mover.position.with_y(0), mover.key.wrapping_add(1)));
                mover.age = 20;
            }
            mover.age += 1;
        }
        self.rocks.retain(|rock| rock.mover.age < 20);
        self.bursts
            .extend(landed.into_iter().map(|(point, key)| (point, 0, key)));
        operations
    }
}

impl EffectBehavior for Kueisa {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut operations = Vec::new();
        if age == 0 {
            let point = context
                .source
                .as_ref()
                .and_then(|source| source.attachments.get(9).cloned().flatten())
                .context("kueisa requires the acting actor's attachment selector 9")?;
            self.core = native(point);
            operations.push(world_frame());
            operations.push(EffectOperation::sound(SoundRecipe::at(
                0x131,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )));
            // Native arena fade 0x1000 is full black until age 79; the return
            // request on age 79 lowers it by 1/20 per battle frame from age 80.
            let samples = (0..RETIRE_AGE + 1 + FADE_TICKS)
                .map(|age| 1.0 - age.saturating_sub(RETIRE_AGE) as f32 / FADE_TICKS as f32)
                .collect();
            operations.push(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(samples),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Mix,
            });
        }
        if age == 13 {
            operations.push(EffectOperation::ScreenOverlay(OverlayRamp::Rise {
                updates: RISE_TICKS,
            }));
        }
        if age == 15 {
            operations.push(EffectOperation::ScreenOverlay(OverlayRamp::Reverse {
                updates: REVERSE_TICKS,
            }));
        }
        // The invocation placement is the target-mask center.
        let target = native(context.origin);
        // Children draw in their creation order: core, ring, emitter, beams, then births.
        if age < 30 {
            operations.extend(self.core(age as i32, target, context));
        }
        if let Some(ring) = self.ring {
            operations.extend(self.ring(ring));
        }
        operations.extend(self.emitter(context));
        operations.extend(self.beams());
        operations.extend(self.debris());
        let mut root = context.branch(None, 0);
        root.start_all(operations)?;
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        let done = age >= 30
            && self.ring.is_none()
            && self.emitter.is_none()
            && self.beams.is_empty()
            && self.particles.is_empty()
            && self.rocks.is_empty()
            && self.bursts.is_empty();
        Ok(Flow::until(age >= RETIRE_AGE + FADE_TICKS && done))
    }
}
