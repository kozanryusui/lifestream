//! Defines COLD1, a cold wind cone from the acting enemy with frost points and an ice burst at each recipient.
//!
//! Cold Breath plays [`COLD1`](crate::enemy::cold1::COLD1) (enemy effect `0x08`). [`Cold1`] runs a
//! branch for each result recipient, starting four ticks apart. The behavior draws every part each
//! tick from native positions. `S` is the attacker's attachment selector 8, `T` the recipient's
//! first attachment and `h` the heading from `S` to `T` on the native X/Z plane, all saved on
//! branch age 0.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Starts the frost points and the 33-tick `HUBUKI1` cone at `S`. |
//! | 20 | Starts the 20-tick `KOURI` ice near `T`. |
//! | 37..=43 | Starts two `BAKU1` sprites near the recipient's current point. |
//! | 40 | Reveals the recipient's result and plays sound `0x95` at the recipient. |
//! | 50 | Ends the branch. |
//!
//! Invocation age 0 plays sound `0xb0` at the acting enemy.
//!
//! # Frost points
//!
//! On branch ages 1..=19 the branch adds eight points with a random radius
//! `q` in `0..512` and a random angle `θ`. A point draws on its ages
//! `a = 1..=24` at
//! `S + a * v + Ry(h) * ((cos(θ) * q * a / 20) >> 12, (sin(θ) * q * a / 20) >> 12, 0)`
//! with `v = (trunc((T - S).x / 20), 0, trunc((T - S).z / 20))`. The draw
//! on age `a` uses the angle `θ - 0x80 * a`. A point is a one-pixel additive corner
//! triangle of gray `16 * min(8, 25 - a)` of 255.
//!
//! # Meshes
//!
//! | Part | Placement | Rotation | Q12 scale | Color |
//! | --- | --- | --- | --- | --- |
//! | `HUBUKI1` | `S` | `(-0x80 * age, h - 0x400, 0x400)` | `(0x1a00, trunc(d * 0x1500 / 0xaf0), 0x1a00)` | Control `16 * I` keeps `min(32 * I, 255)` |
//! | `KOURI` | `T + (-10 * dx, 400, -10 * dz)`, then moves by `(dx, 40, dz)` per tick | None | `0x1e0 * age` | Control `c << 9` keeps `255 - 32 * c` |
//!
//! `d` is the native horizontal distance from `S` to `T` and
//! `(dx, dz) = (sin(h + 0x800) * 30 >> 12, cos(h + 0x800) * 30 >> 12)`. The
//! cone intensity `I` starts at 0, rises by 1 after draws 0..=7 and falls by
//! 1 after draws 26..=32. The ice counter `c` starts at 0 and rises by 1 after
//! draws 13..=19. Rotations are native Euler `Ry * Rx * Rz` angles.
//!
//! # Sprites
//!
//! A `BAKU1` sprite starts at the recipient's current first attachment plus
//! `[-500, 499]` per axis and plays its 16 groups once at Q12 scale `0x1000`
//! and gray 128.
//!
//! # Packed color
//!
//! The ice worker sets a black [packed color](crate#packed-color) and no worker
//! of this effect sets another color, so the cone also draws under black.
//!
//! # Differences
//!
//! - The original keeps the frost points of every branch in one 200-record
//!   pool: each branch's worker draws and ages every record, and a full pool
//!   drops births. Lifestream gives each branch its own points, aged once per
//!   tick (shared branch state, capacity).
//! - The original shares `h`, `I` and `c` between the branches. Lifestream
//!   gives each branch its own values (shared branch state).

use crate::native::{native, word, world};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Q12Vec3, Trig};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        EffectAnchor, EffectOperation, FrameHeading, FrameRecipe, FrameSlot, MeshAnimation,
        MeshAssetId, MeshRecipe, MeshSample, ParticleDistribution, ParticleRecipe, PointParticle,
        PointRecipe, PointSelection, PointShape, SoundRecipe, SpriteAssetId, SpriteChoice,
        SpriteColor, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::{f32::consts::TAU, sync::Arc};

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F64RoundMasked;

/// Declares COLD1's meshes, the burst bank and its dispatch entry.
///
/// `KOURI` geometry lies in the battle directory. `BAKU1` uses packed
/// palette `0x7888` (row 482); its texture holds the single row that this
/// palette addresses, so it draws row 0.
pub(crate) static COLD1: EffectScript = EffectScript {
    name: "cold1",
    assets: &[
        // Native descriptor multipliers 25 precede world-unit conversion.
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                CONE.0,
                "ff7/data/battle/special/cold1/hubuki1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            geometry_directory: Some("ff7/data/battle"),
            ..MeshSource::new(
                ICE.0,
                "ff7/data/battle/special/cold1/kouri.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Sprite(SpriteSource {
            palette: BURST_PALETTE,
            ..SpriteSource::new(
                BURST.0,
                "ff7/data/battle/special/cold1/baku1.s",
                SpriteTextures::Single("ff7/data/battle/special/cold1/baku1.tex"),
                SpriteFrames::Range { start: 0, end: 16 },
                EffectBlend::Additive,
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Selects the `HUBUKI1` cone mesh.
const CONE: MeshAssetId = MeshAssetId(0);
/// Selects the `KOURI` ice mesh.
const ICE: MeshAssetId = MeshAssetId(1);
/// Selects the `BAKU1` bank.
const BURST: SpriteAssetId = SpriteAssetId(0);
/// Defines the `BAKU1` palette row.
const BURST_PALETTE: u8 = 0;
/// Identifies the world-axis frame captured on age 0.
const WORLD: usize = 0;
/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);
/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 50;
/// Defines the frost point age at which a point ends.
const FROST_TICKS: i32 = 25;

/// Holds a frost point.
#[derive(Clone, Copy)]
struct Frost {
    /// Native radius `q`.
    radius: i32,
    /// Native angle `θ`.
    angle: i32,
    /// Point age `a`.
    age: i32,
}

/// Holds the saved inputs and state of a recipient branch.
#[derive(Clone)]
struct Line {
    /// Native attacker point `S`.
    source: IVec3,
    /// Native recipient point `T`.
    target: IVec3,
    /// Native heading `h` from `S` to `T`.
    heading: i32,
    /// Native frost step `v` per point age.
    step: IVec3,
    /// Q12 cone length `trunc(d * 0x1500 / 0xaf0)`.
    length: i32,
    /// Cone intensity `I`.
    cone: i32,
    /// Ice counter `c`.
    ice: i32,
    /// Live frost points in birth order.
    frost: Vec<Frost>,
}

/// Plays the frost points, meshes, sprites and result reveals.
#[derive(Clone)]
struct Cold1 {
    /// Saved inputs per recipient, set on branch age 0.
    lines: Vec<Option<Line>>,
}

/// Supplies the empty state cloned at each start.
static TEMPLATE: Cold1 = Cold1 { lines: Vec::new() };

/// Builds a one-tick mesh at a native world position, or nothing for a zero scale.
///
/// `scale` holds Q12 words per local axis and `kept` is the kept factor of
/// the source colors in `0..=1` under a black packed color.
fn part(
    asset: &MeshAssetId,
    position: IVec3,
    rotation: Quat,
    scale: IVec3,
    kept: f32,
) -> Option<EffectOperation> {
    // A zero Q12 scale collapses the mesh to nothing visible.
    if scale.cmpeq(IVec3::ZERO).any() {
        return None;
    }
    Some(EffectOperation::Mesh(MeshRecipe {
        anchor: EffectAnchor::frame(WORLD, world(position)),
        mesh: *asset,
        animation: MeshAnimation::Samples(Arc::from([MeshSample {
            transform: Transform {
                rotation,
                scale: Q12Vec3(scale).to_vec3(),
                ..Transform::IDENTITY
            },
            display_mix: color::keep(kept),
            ..MeshSample::IDENTITY
        }])),
        ..MeshRecipe::DEFAULT
    }))
}

impl Line {
    /// Draws the frost points, adds the births of branch age `age` and ages the points.
    fn frost(&mut self, context: &mut EffectContext, age: u32) -> Option<EffectOperation> {
        let (cos_h, sin_h) = (TRIG.cos(Angle(self.heading)), TRIG.sin(Angle(self.heading)));
        let points: Vec<PointParticle> = self
            .frost
            .iter()
            .map(|point| {
                let reach = point.radius * point.age / 20;
                let x = TRIG.cos(Angle(point.angle)).mul(reach);
                let y = TRIG.sin(Angle(point.angle)).mul(reach);
                // Native Ry(h) turns (x, y, 0) to (cos h * x, y, -sin h * x).
                let offset = IVec3::new(cos_h.mul(x), y, (-sin_h).mul(x));
                let position = self.source + self.step * point.age + offset;
                let gray = color::flat(16 * 8.min(FROST_TICKS - point.age));
                PointParticle {
                    position: world(position),
                    velocity: Vec3::ZERO,
                    colors: Arc::from([Vec3::splat(gray)]),
                }
            })
            .collect();
        if (1..20).contains(&age) {
            for _ in 0..8 {
                self.frost.push(Frost {
                    radius: context.random.random_range(0..512),
                    angle: context.random.random_range(0..0x1000),
                    age: 0,
                });
            }
        }
        for point in &mut self.frost {
            point.angle -= 0x80;
            point.age += 1;
        }
        self.frost.retain(|point| point.age < FROST_TICKS);
        (!points.is_empty()).then(|| {
            EffectOperation::Points(PointRecipe {
                // A packet triangle spans one window pixel, half a logical pixel.
                shape: PointShape::Corner(0.5),
                ..PointRecipe::new(EffectAnchor::frame(WORLD, Vec3::ZERO), Arc::from(points))
            })
        })
    }
}

impl EffectBehavior for Cold1 {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let mut root = Vec::new();
        if context.age == 0 {
            self.lines = vec![None; context.recipients];
            root.push(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(WORLD),
                origin: EffectAnchor::INVOCATION,
                // A zero axis mask places the frame at the world origin; heading +Z keeps world axes.
                axes: Vec3::ZERO,
                heading: FrameHeading::Direction(Vec3::Z),
                offset: Vec3::ZERO,
                reach: None,
                floor: false,
            }));
            root.push(EffectOperation::sound(SoundRecipe::at(
                0xb0,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )));
        }
        let mut branches: Vec<(usize, EffectOperation)> = Vec::new();
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if age == 0 {
                let source = context
                    .source
                    .as_ref()
                    .and_then(|source| source.attachments.get(8).cloned().flatten());
                let target = context
                    .recipient_points
                    .get(recipient)
                    .and_then(|point| point.as_ref())
                    .map(|point| point.position);
                if let Some(slot) = self.lines.get_mut(recipient) {
                    *slot = source.zip(target).map(|(source, target)| {
                        let source = native(source);
                        let target = native(target);
                        let difference = target - source;
                        // The heading turns native +Z toward the recipient: atan2(dx, dz) in 0x1000 units per turn.
                        let heading = ((difference.x as f32).atan2(difference.z as f32) * 4096.0
                            / TAU)
                            .round() as i32;
                        let distance = (difference.x as f32).hypot(difference.z as f32) as i32;
                        Line {
                            source,
                            target,
                            heading,
                            // The original divides 16-bit words and truncates toward zero.
                            step: IVec3::new(difference.x / 20, 0, difference.z / 20),
                            length: word((distance * 0x1500) / 0xaf0),
                            cone: 0,
                            ice: 0,
                            frost: Vec::new(),
                        }
                    });
                }
            }
            if age == 40 {
                branches.push((recipient, EffectOperation::RevealRecipient));
                branches.push((
                    recipient,
                    EffectOperation::sound(SoundRecipe::at(
                        0x95,
                        EffectAnchor::recipient(PointSelection::Attachment(0)),
                    )),
                ));
            }
            if (37..44).contains(&age) {
                for _ in 0..2 {
                    let offset = IVec3::new(
                        context.random.random_range(-500..500),
                        context.random.random_range(-500..500),
                        context.random.random_range(-500..500),
                    );
                    branches.push((
                        recipient,
                        EffectOperation::ParticleBurst(ParticleRecipe {
                            sprite: SpriteRecipe {
                                anchor: EffectAnchor::recipient(PointSelection::Attachment(0))
                                    .unshifted(),
                                assets: SpriteChoice::Fixed(BURST),
                                palettes: SpriteChoice::Fixed(BURST_PALETTE),
                                scale: SpriteScale::uniform(1.0),
                                color: SpriteColor::gray(color::modulation(128)),
                                ..SpriteRecipe::DEFAULT
                            },
                            count: 1,
                            distribution: ParticleDistribution::Independent {
                                position: VectorSpread::Fixed {
                                    value: world(offset),
                                },
                                velocity: VectorSpread::Fixed { value: Vec3::ZERO },
                            },
                            ..ParticleRecipe::DEFAULT
                        }),
                    ));
                }
            }
            let Some(Some(mut line)) = self.lines.get(recipient).cloned() else {
                continue;
            };
            root.extend(line.frost(context, age));
            let age = age as i32;
            if age < 33 {
                let rotation = euler_yxz(IVec3::new(-0x80 * age, line.heading - 0x400, 0x400));
                root.extend(part(
                    &CONE,
                    line.source,
                    rotation,
                    IVec3::new(0x1a00, line.length, 0x1a00),
                    color::modulation(16 * line.cone),
                ));
                if age < 8 {
                    line.cone += 1;
                }
                if age > 25 {
                    line.cone -= 1;
                }
            }
            let worker = age - 20;
            if (0..20).contains(&worker) {
                let drift = IVec3::new(
                    TRIG.sin(Angle(line.heading + 0x800)).mul(30),
                    40,
                    TRIG.cos(Angle(line.heading + 0x800)).mul(30),
                );
                let start = line.target + IVec3::new(-10 * drift.x, 400, -10 * drift.z);
                root.extend(part(
                    &ICE,
                    start + drift * worker,
                    Quat::IDENTITY,
                    IVec3::splat(0x1e0 * worker),
                    color::inverse_level(line.ice << 9),
                ));
                if worker > 12 {
                    line.ice += 1;
                }
            }
            if let Some(slot) = self.lines.get_mut(recipient) {
                *slot = Some(line);
            }
        }
        let mut effect = context.branch(None, 0);
        effect.start_all(root)?;
        for (recipient, operation) in branches {
            context.branch(Some(recipient), 0).start(operation)?;
        }
        let frosting = self
            .lines
            .iter()
            .flatten()
            .any(|line| !line.frost.is_empty());
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)? && !frosting,
        ))
    }
}
