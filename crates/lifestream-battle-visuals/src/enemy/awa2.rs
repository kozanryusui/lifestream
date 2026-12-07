//! Defines AWA2, a bubble stream from the acting enemy to each recipient and a water sheet at the recipient.
//!
//! Hell Bubbles and Bubble play [`AWA2`](crate::enemy::awa2::AWA2). [`Awa2`] starts a recipient
//! branch every four ticks. Each branch captures the acting enemy's attachment selector 8 and the
//! recipient's attachment selector 0 on its age 0.
//!
//! # Timeline
//!
//! Ages are branch ages; branch `n` starts on invocation age `4 * n`.
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Starts the bubble emitter and the `SUNA2` mesh (45 ticks) at the acting enemy. |
//! | 21..=39 | Starts a `BAKU1` burst at independent offsets in `[-700, 699]` from the recipient point. |
//! | 30 | Starts the water sheet (40 ticks) and tints the arena blue. |
//! | 60 | Reveals the recipient's result. |
//! | 70 | Ends the branch. |
//!
//! Invocation age 0 plays sound `0x11f` at the acting enemy. The arena stage
//! color is `(0, 0, 0x20)`; the stage fade rises to `0x1000` over ten ticks
//! from invocation age 30 and falls over ten ticks from invocation age 70.
//! The original's stage fade accepts a request only while no fade runs, so
//! the requests of later branches have no effect.
//!
//! # Bubbles
//!
//! The cast shares one bubble pool. A record holds a radius `random % 800`,
//! an angle `random & 0xfff` and an age. Each live emitter, in branch order,
//! on each tick:
//!
//! 1. Draws every live record of the pool with its own source point, yaw and expansion `e`.
//! 2. Raises `e` by 8.
//! 3. On emitter ages 1..=24, adds four records.
//! 4. Lowers the angle of every live record by `0x80` and raises its age; a record ends at age 25.
//! 5. Ends after emitter age 25 once the pool is empty.
//!
//! A record of age `a`, radius `r` and angle `q` draws at the local point
//! `x = trunc(cos(q) * r * a / 20) * (e + 256) >> 20` and
//! `y = trunc(sin(q) * r * a / 20) * (e + 256) >> 20`, turned about native Y
//! by the source-to-recipient yaw, plus `source + a * trunc((target - source) / 20)`
//! on X and Z. It draws the `MARU` sprite at Q12 scale `0x800 + 64 * a`, at
//! RGB 128 through age 16 and `16 * (25 - a)` after. Overlapping emitters
//! age the same records together and each draws all of them.
//!
//! # Mesh
//!
//! `SUNA2` stands at the source point, turned by native Euler
//! `(-128 * age, yaw - 0x400, 0x400)`, with Q12 axes
//! `((e + 256) * 0x1a00 >> 8, trunc(distance * 0x1500 / 0xaf0), (e + 256) * 0x1a00 >> 8)`
//! where `e` rises by 8 per tick from zero. Its control is `16 * m`; the
//! shared counter `m` rises after the draws of ages 0..=7 and falls after
//! ages 38..=44. A control `k` below 128 keeps `2 * k` of 255.
//!
//! # Water sheet
//!
//! The sheet faces the camera at the recipient point, moved 1000 native
//! units toward the camera, at the shared Q12 scale `s`. It is a strip of 32
//! quads, 1920 native units wide and high. Row boundary `i` lies at
//! `v = floor(7.5 * i)` texels and native local Y `8 * (v - 120)`, and shifts
//! by `8 * (sin(phase + 0x100 * i) * 8 >> 12)` along X. The phase rises by
//! `0x100` per draw. Its gray `g` is the shared intensity. After each draw,
//! `g` rises by 16 on ages 0..=14; on ages 33..=39 `s` falls by 300 and `g`
//! by 30. The counters start at `s = 0xa00` and `g = 0`, so overlapping
//! sheets brighten faster. The packet writes `g | g << 8 | g << 16` as its
//! color word, so a gray above 255 carries into the other channels. A
//! channel `c` below 128 keeps `2 * c` of 255.
//!
//! # Differences
//!
//! - The original pool holds 200 records and drops births while it is full.
//!   Lifestream adds every record (capacity).
//! - The sheet's packed palette `0x7908` selects row 4, which the PC
//!   `MIZU_1` texture lacks; its single palette is the one the original
//!   loads there, so the sheet binds it.
//! - The shared counters assume that the children of the cast update in
//!   creation order. The original updates them in pool slot order, which
//!   can differ when the pool reuses a free slot (slot order).

use super::frames::continued;
use crate::native::{native, world_float};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{
        EffectAsset, MeshSource, QuadSource, QuadWave, SpriteFrames, SpriteSource, SpriteTextures,
        TextureSource,
    },
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe,
        FrameSlot, MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample, MeshTexture,
        ParticleDistribution, ParticleRecipe, PointSelection, SoundRecipe, SpriteAssetId,
        SpriteChoice, SpriteColor, SpritePlayback, SpriteRecipe, SpriteScale, TextureAssetId,
        VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    wave::StripWave,
    BATTLE_SCALE,
};
use lifestream_render::model::ModelDepth;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, sync::Arc};

/// Declares the source mesh, the water sheet, the sprite banks and the dispatch entry.
///
/// `SUNA2` has descriptor flags `0x00b1` (additive) and multiplier 25. The
/// `AWA` texture holds two palette rows from origin 480: `MARU` uses packed
/// palette `0x7808` (row 0) and `BAKU1` uses `0x7848` (row 1).
pub(crate) static AWA2: EffectScript = EffectScript {
    name: "awa2",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                SAND.0,
                "ff7/data/battle/special/awa2/suna2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        // The sheet spans native 8 * 240 units on both axes at the battle scale.
        EffectAsset::Quad(QuadSource {
            asset: SHEET,
            size: Vec2::splat(1920.0 * BATTLE_SCALE),
            uv: Rect {
                min: Vec2::ZERO,
                max: Vec2::splat(240.0 / 256.0),
            },
            cells: UVec2::new(1, 32),
            // Weight one shifts a boundary by up to 64 native units in steps of 8;
            // the phase rises by 0x100 Q12 turns per boundary.
            wave: Some(QuadWave::StripRows {
                wave: StripWave {
                    amplitude: 64.0 * BATTLE_SCALE,
                    step: 256.0 * Angle::RADIANS_PER_UNIT,
                    quantum: 8.0 * BATTLE_SCALE,
                    bias: 0.0,
                },
                rows: &SHEET_ROWS,
            }),
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
        }),
        EffectAsset::Texture(TextureSource {
            asset: SHEET_TEXTURE,
            texture: "ff7/data/battle/mizu_1.tex",
            palette: 0,
        }),
        EffectAsset::Sprite(SpriteSource::new(
            BUBBLE.0,
            "ff7/data/battle/special/awa2/maru.s",
            SpriteTextures::Single("ff7/data/battle/awa.tex"),
            SpriteFrames::Range { start: 0, end: 1 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource {
            palette: 1,
            ..SpriteSource::new(
                BURST.0,
                "ff7/data/battle/special/awa2/baku1.s",
                SpriteTextures::Single("ff7/data/battle/awa.tex"),
                SpriteFrames::Range { start: 0, end: 12 },
                EffectBlend::Additive,
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Lists the sheet's row boundaries as fractions of its 240-texel height: boundary `i` lies at `floor(7.5 * i)` texels.
static SHEET_ROWS: [f32; 33] = {
    let mut rows = [0.0; 33];
    let mut index = 0;
    while index < 33 {
        rows[index] = ((index * 240) / 32) as f32 / 240.0;
        index += 1;
    }
    rows
};

/// Identifies the `SUNA2` mesh.
const SAND: MeshAssetId = MeshAssetId(0);
/// Identifies the water sheet quad.
const SHEET: MeshAssetId = MeshAssetId(1);
/// Identifies the `MIZU_1` sheet texture.
const SHEET_TEXTURE: TextureAssetId = TextureAssetId(0);
/// Identifies the `MARU` bubble bank.
const BUBBLE: SpriteAssetId = SpriteAssetId(0);
/// Identifies the `BAKU1` burst bank.
const BURST: SpriteAssetId = SpriteAssetId(1);
/// Identifies the world-axis frame captured on age 0.
const WORLD: usize = 0;
/// Defines the recipient branch spacing.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);
/// Defines a branch's duration in battle frames.
const BRANCH_TICKS: u32 = 70;
/// Defines the draws of the `SUNA2` mesh.
const MESH_TICKS: i32 = 45;
/// Defines the branch age that starts the water sheet.
const SHEET_AGE: u32 = 30;
/// Defines the draws of the water sheet.
const SHEET_TICKS: i32 = 40;
/// Defines the record age that ends a bubble.
const BUBBLE_TICKS: i32 = 25;
/// Defines the stage fade ramp duration in battle frames.
const FADE_TICKS: i64 = 10;

/// Plays the recipient branches, the shared bubble pool, the arena tint and the result reveals.
///
/// Action bindings must supply the acting actor's attachment selector 8 and
/// each recipient's attachment selector 0.
#[derive(Clone)]
struct Awa2 {
    /// Branch state in recipient order, captured on each branch's age 0.
    branches: Vec<Option<Branch>>,
    /// Live records of the shared bubble pool in allocation order.
    pool: Vec<Bubble>,
    /// Shared `SUNA2` intensity `m`.
    mesh: i32,
    /// Shared water sheet Q12 scale `s`.
    scale: i32,
    /// Shared water sheet gray `g`.
    gray: i32,
    /// Continuity key of the next started bubble.
    keys: u16,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Awa2 = Awa2 {
    branches: Vec::new(),
    pool: Vec::new(),
    keys: 0,
    mesh: 0,
    scale: 0xa00,
    gray: 0,
};

/// Stores a branch's native points and the private state of its emitter and mesh.
#[derive(Clone)]
struct Branch {
    /// Native source point, the acting enemy's attachment selector 8.
    source: IVec3,
    /// Native recipient point, the recipient's attachment selector 0.
    target: IVec3,
    /// Native yaw from the source toward the recipient, `0x1000` per turn.
    yaw: i32,
    /// Native horizontal step `trunc((target - source) / 20)`, Y zero.
    step: IVec3,
    /// Emitter expansion `e`, raised by 8 per emitter tick.
    expansion: i32,
    /// Reports whether the bubble emitter still runs.
    emitting: bool,
}

/// Stores a bubble record of the shared pool.
#[derive(Clone, Copy)]
struct Bubble {
    /// Native radius `random % 800`.
    radius: i32,
    /// Native angle, `0x1000` per turn.
    angle: i32,
    /// Record age in battle frames.
    age: i32,
    /// Continuity key of the record; each branch draws it with key `8 * key + branch`.
    key: u16,
}

/// Builds a one-tick camera-facing sprite of `bank` at native `point`.
fn sprite(bank: SpriteAssetId, point: IVec3, scale: f32, color: f32) -> EffectOperation {
    let palette = if bank == BURST { 1 } else { 0 };
    let playback = if bank == BURST {
        SpritePlayback::Bank
    } else {
        SpritePlayback::Hold {
            frame: SpriteChoice::Fixed(0),
            ticks: 1,
        }
    };
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::frame(WORLD, world_float(point)).unshifted(),
            assets: SpriteChoice::Fixed(bank),
            palettes: SpriteChoice::Fixed(palette),
            playback,
            scale: SpriteScale::uniform(scale),
            color: SpriteColor::gray(color),
            ..SpriteRecipe::DEFAULT
        },
        count: 1,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: Vec3::ZERO },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    })
}

/// Builds a one-tick mesh clip at native `point`.
fn draw(
    mesh: MeshAssetId,
    texture: MeshTexture,
    motion: Option<MeshMotion>,
    point: IVec3,
    sample: MeshSample,
) -> EffectOperation {
    EffectOperation::Mesh(MeshRecipe {
        texture,
        anchor: EffectAnchor::frame(WORLD, world_float(point)).unshifted(),
        mesh,
        motion,
        animation: MeshAnimation::Samples(Arc::new([sample])),
        ..MeshRecipe::DEFAULT
    })
}

/// Returns the arena tint weights from invocation age 30: a rise over ten ticks and a fall from age 70.
///
/// The stage fade is a Q16 accumulator that rises by `0x1000_0000 / 10` per
/// tick to `0xfff`, then falls by `(0xfff << 16) / 10` per tick. Stage fade
/// `f` weighs `min(f >> 4, 255) / 255`.
fn tint() -> Vec<f32> {
    // The fall starts 40 ticks after the rise: invocation age 70 minus 30.
    let guard = 40;
    let top = (FADE_TICKS * (0x1000_0000 / FADE_TICKS)) >> 16;
    (0..=guard + FADE_TICKS)
        .map(|age| {
            let fade = if age < guard {
                (age.min(FADE_TICKS) * (0x1000_0000 / FADE_TICKS)) >> 16
            } else {
                ((top << 16) - (age - guard) * ((top << 16) / FADE_TICKS)) >> 16
            };
            // The fade stays in 0..=0xfff, so the narrowing keeps it.
            color::stage_weight(fade as i32)
        })
        .collect()
}

impl Awa2 {
    /// Runs the bubble emitter of branch `index` on emitter age `age` and returns its sprites.
    fn emit(
        &mut self,
        context: &mut EffectContext,
        index: usize,
        age: u32,
    ) -> Vec<EffectOperation> {
        let Some(branch) = self
            .branches
            .get_mut(index)
            .and_then(|branch| branch.as_mut())
        else {
            return Vec::new();
        };
        if !branch.emitting {
            return Vec::new();
        }
        let (sin_yaw, cos_yaw) = Trig::F32Trunc.sin_cos(Angle(branch.yaw));
        let mut sprites = Vec::with_capacity(self.pool.len());
        for bubble in &self.pool {
            let (sin, cos) = Trig::F32Trunc.sin_cos(Angle(bubble.angle));
            let factor = branch.expansion + 256;
            // The original multiplies 32-bit integers, so a large product wraps.
            let x = (((cos.0 * bubble.radius) * bubble.age) / 20).wrapping_mul(factor) >> 20;
            let y = (((sin.0 * bubble.radius) * bubble.age) / 20).wrapping_mul(factor) >> 20;
            // The yaw turns (x, y, 0) about native Y to (cos * x, y, -sin * x).
            let point = IVec3::new(cos_yaw.mul(x), y, (-sin_yaw).mul(x))
                + branch.source
                + branch.step * bubble.age;
            // RGB 128 through age 16, then 16 * (25 - age).
            let color = color::modulation(if bubble.age < 17 {
                0x80
            } else {
                16 * (25 - bubble.age)
            });
            // Native Q12 scale 0x800 + 64 * age.
            let scale = Q12(0x800 + 64 * bubble.age).to_f32();
            let key = bubble.key.wrapping_mul(8).wrapping_add(index as u16);
            sprites.push(continued(sprite(BUBBLE, point, scale, color), key));
        }
        branch.expansion += 8;
        if (1..=24).contains(&age) {
            for _ in 0..4 {
                let radius = context.random.random_range(0..800);
                let angle = context.random.random_range(0..0x1000);
                self.pool.push(Bubble {
                    radius,
                    angle,
                    age: 0,
                    key: self.keys,
                });
                self.keys = self.keys.wrapping_add(1);
            }
        }
        let live = self.pool.len();
        for bubble in &mut self.pool {
            bubble.angle -= 0x80;
            bubble.age += 1;
        }
        self.pool.retain(|bubble| bubble.age < BUBBLE_TICKS);
        if age + 1 > 25 && live == 0 {
            branch.emitting = false;
        }
        sprites
    }
}

impl EffectBehavior for Awa2 {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            self.branches = vec![None; context.recipients];
            let mut root = context.branch(None, 0);
            root.start(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(WORLD),
                origin: EffectAnchor::INVOCATION,
                // A zero axis mask places the frame at the world origin; heading +Z keeps world axes.
                axes: Vec3::ZERO,
                heading: FrameHeading::Direction(Vec3::Z),
                offset: Vec3::ZERO,
                reach: None,
                floor: false,
            }))?;
            root.start(EffectOperation::sound(SoundRecipe::at(
                0x11f,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )))?;
        }
        if context.age == 30 {
            context.branch(None, 0).start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(tint()),
                    color: color::flat_rgb(IVec3::new(0, 0, 0x20)),
                },
                target: ArenaTarget::Modulate,
            })?;
        }
        let ages = context.recipient_ages(&SPACING)?;
        for (recipient, age) in &ages {
            if *age != 0 {
                continue;
            }
            let source = context
                .source
                .as_ref()
                .and_then(|source| source.attachments.get(8).cloned().flatten())
                .context("awa2 requires the acting actor's attachment selector 8")?;
            let target = context
                .recipient_points
                .get(*recipient)
                .and_then(|point| point.as_ref())
                .and_then(|point| point.attachments.first().cloned().flatten())
                .context("awa2 requires the recipient's attachment selector 0")?;
            let (source, target) = (native(source), native(target));
            let difference = target - source;
            // The yaw turns native +Z toward the recipient: atan2(dx, dz) in 0x1000 units per turn.
            let yaw = ((difference.x as f32).atan2(difference.z as f32) / Angle::RADIANS_PER_UNIT)
                .round() as i32;
            if let Some(slot) = self.branches.get_mut(*recipient) {
                *slot = Some(Branch {
                    source,
                    target,
                    yaw,
                    // The original divides 16-bit words and truncates toward zero.
                    step: IVec3::new(difference.x / 20, 0, difference.z / 20),
                    expansion: 0,
                    emitting: true,
                });
            }
        }
        let mut root = Vec::new();
        // Bubble emitters run first in branch order, then the meshes, then the sheets.
        for (recipient, age) in &ages {
            root.extend(self.emit(context, *recipient, *age));
        }
        for (recipient, age) in &ages {
            let Some(branch) = self.branches.get(*recipient).cloned().flatten() else {
                continue;
            };
            let age = *age as i32;
            if age < MESH_TICKS {
                let difference = branch.target - branch.source;
                let distance = Vec2::new(difference.x as f32, difference.z as f32).length() as i32;
                let width = ((8 * age + 256) * 0x1a00) >> 8;
                root.push(draw(
                    SAND,
                    MeshTexture::Source,
                    None,
                    branch.source,
                    MeshSample {
                        transform: Transform {
                            rotation: euler_yxz(IVec3::new(-128 * age, branch.yaw - 0x400, 0x400)),
                            scale: Vec3::new(
                                width as f32,
                                (distance * 0x1500 / 0xaf0) as f32,
                                width as f32,
                            ) / 4096.0,
                            ..Transform::IDENTITY
                        },
                        display_mix: color::keep(color::modulation(16 * self.mesh)),
                        ..MeshSample::IDENTITY
                    },
                ));
                if age < 8 {
                    self.mesh += 1;
                }
                if age > 37 {
                    self.mesh -= 1;
                }
            }
        }
        for (recipient, age) in &ages {
            let Some(branch) = self.branches.get(*recipient).cloned().flatten() else {
                continue;
            };
            let Some(age) = age.checked_sub(SHEET_AGE).map(|age| age as i32) else {
                continue;
            };
            if age < SHEET_TICKS {
                // The packet color word is g | g << 8 | g << 16; a gray above 255 carries.
                let word = (self.gray | (self.gray << 8) | (self.gray << 16)) as u32;
                let channel = |shift: u32| color::modulation(((word >> shift) & 0xff) as i32);
                root.push(draw(
                    SHEET,
                    MeshTexture::Image(SHEET_TEXTURE),
                    Some(MeshMotion::Camera),
                    branch.target,
                    MeshSample {
                        transform: Transform::from_scale(Vec3::splat(Q12(self.scale).to_f32())),
                        display_mix: Vec4::new(channel(0), channel(8), channel(16), 1.0),
                        // Native view-ray offset -1000 moves the sheet toward the camera.
                        radial: -1000.0 * BATTLE_SCALE,
                        shape: 1.0,
                        phase: Angle(0x100 * age).radians(),
                        ..MeshSample::IDENTITY
                    },
                ));
                if age < 15 {
                    self.gray += 16;
                }
                if age > 32 {
                    self.scale -= 300;
                    self.gray -= 30;
                }
            }
        }
        for (recipient, age) in ages {
            let Some(branch) = self.branches.get(recipient).cloned().flatten() else {
                continue;
            };
            let mut operations = Vec::new();
            if (21..40).contains(&age) {
                let offset = IVec3::new(
                    context.random.random_range(-700..700),
                    context.random.random_range(-700..700),
                    context.random.random_range(-700..700),
                );
                // Native Q12 scale 0x1000 is 1.0; RGB 128 keeps the colors.
                operations.push(sprite(BURST, branch.target + offset, 1.0, 1.0));
            }
            if age == 60 {
                operations.push(EffectOperation::RevealRecipient);
            }
            let mut effect = context.branch(Some(recipient), 0);
            effect.start_all(operations)?;
        }
        let mut effect = context.branch(None, 0);
        effect.start_all(root)?;
        let emitting = self.branches.iter().flatten().any(|branch| branch.emitting);
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)? && !emitting,
        ))
    }
}
