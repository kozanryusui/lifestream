//! Defines TANE, a volley of bouncing seeds from the acting enemy with hits at each recipient.
//!
//! Seed Shot plays [`TANE`](crate::enemy::tane::TANE) (enemy effect `0x07`). [`Tane`] runs a branch
//! for each result recipient, starting four ticks apart. The behavior moves the seeds in native
//! units and draws each of them as a one-tick mesh. `S` is the attacker's attachment selector 8 and
//! `T` the recipient's first attachment, both saved on branch age 0.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0..=14 | Starts two seeds near `S`. |
//! | 9..=27 | Starts a `HIT1` sprite near the recipient. |
//! | 15 | Reveals the recipient's result. |
//! | 40 | Ends the branch. |
//!
//! Invocation age 0 plays sound `0x64` at the acting enemy.
//!
//! # Seeds
//!
//! A seed starts at `S` plus a local offset of `[-150, 149]` in X and Y and
//! `[-50, 49]` in Z, turned about native Y by the heading from `S` to `T`. Its
//! native velocity is `trunc((T - S) / 8)` per axis and its native Euler angles
//! are `(-0x400, heading, 0)`. It draws at Q12 scale `0x200` for 30 ticks and
//! moves after each draw:
//!
//! - After its age-8 draw, its X/Z velocity becomes
//!   `(cos(r) * m >> 8, sin(r) * m >> 8)` with a random angle `r` and
//!   `m = random % 6`, its Y velocity becomes `-0x100` and its X and Y angles
//!   become random.
//! - From age 9, its X angle rises by `0x80` and its Y velocity by `0x34`
//!   before it moves.
//! - A move that leaves the native Y above zero sets Y to zero and the Y
//!   velocity to `-(v >> 1)`.
//!
//! Half of the seeds, chosen at random, draw `TANE1` with control 128, which
//! keeps their source colors. The others draw `TANE2` with control 0, which
//! keeps none. Both draw opaque.
//!
//! # Hits
//!
//! A hit sits at the recipient's first attachment plus `[-400, 399]` per
//! axis, moved by the recipient's size toward the camera. It plays the 8
//! `HIT1` groups once at Q12 scale `0x1000` and gray 128.
//!
//! # Packed color
//!
//! No worker of this effect sets a [packed color](crate#packed-color) other
//! than black, so the seeds draw under black and `TANE2` seeds at control 0
//! draw black.
//!
//! # Differences
//!
//! - The original reads the hit point selector and the size through the
//!   global single-result actor, which holds a stale actor when the action
//!   has several result rows. Lifestream uses the branch recipient
//!   (shared-state side effect).

use super::frames::continued;
use crate::native::{native, word, world};
use lifestream_battle::authoring::color;
use lifestream_fixed::{vector, Angle, Trig};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        EffectAnchor, EffectOperation, FrameHeading, FrameRecipe, FrameSlot, MeshAnimation,
        MeshAssetId, MeshRecipe, MeshSample, ParticleDistribution, ParticleRecipe, PointSelection,
        SoundRecipe, SpriteAssetId, SpriteChoice, SpriteColor, SpriteRecipe, SpriteScale,
        VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::sync::Arc;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F64RoundMasked;

/// Declares an opaque seed mesh with the native descriptor multiplier 25.
const fn seed(asset: &MeshAssetId, descriptor: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        // Descriptor flags 0x00b4 draw the mesh opaque.
        ..MeshSource::new(asset.0, descriptor, MeshBlend::Fixed(EffectBlend::Opaque))
    })
}

/// Declares TANE's seed meshes, the hit bank and its dispatch entry.
///
/// `HIT1` uses packed palette `0x78c8` (row 483); its texture holds the
/// single row that this palette addresses, so it draws row 0.
pub(crate) static TANE: EffectScript = EffectScript {
    name: "tane",
    assets: &[
        seed(&BRIGHT, "ff7/data/battle/tane1.rsd"),
        seed(&DARK, "ff7/data/battle/tane2.rsd"),
        EffectAsset::Sprite(SpriteSource {
            palette: HIT_PALETTE,
            ..SpriteSource::new(
                HIT.0,
                "ff7/data/battle/special/tane/hit1.s",
                SpriteTextures::Single("ff7/data/battle/special/tane/hit1.tex"),
                SpriteFrames::Range { start: 0, end: 8 },
                EffectBlend::Additive,
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Selects the `TANE1` seed mesh, drawn with its source colors.
const BRIGHT: MeshAssetId = MeshAssetId(0);
/// Selects the `TANE2` seed mesh, drawn black.
const DARK: MeshAssetId = MeshAssetId(1);
/// Selects the `HIT1` bank.
const HIT: SpriteAssetId = SpriteAssetId(0);
/// Defines the `HIT1` palette row.
const HIT_PALETTE: u8 = 0;
/// Identifies the world-axis frame captured on age 0.
const WORLD: usize = 0;
/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);
/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 40;
/// Defines the number of seed draws.
const SEED_TICKS: i32 = 30;

/// Holds a seed.
#[derive(Clone)]
struct Seed {
    /// Selected seed mesh.
    mesh: MeshAssetId,
    /// Native position.
    position: IVec3,
    /// Native velocity per tick.
    velocity: IVec3,
    /// Native Euler X and Y angles.
    angles: IVec2,
    /// Number of draws.
    age: i32,
    /// Continuity key of the seed mesh.
    key: u16,
}

/// Plays the seeds, hits and result reveals.
#[derive(Clone)]
struct Tane {
    /// Saved `S` and `T` per recipient, set on branch age 0.
    lines: Vec<Option<(IVec3, IVec3)>>,
    /// Live seeds in birth order.
    seeds: Vec<Seed>,
    /// Continuity key of the next started seed.
    keys: u16,
}

/// Supplies the empty state cloned at each start.
static TEMPLATE: Tane = Tane {
    lines: Vec::new(),
    seeds: Vec::new(),
    keys: 0,
};

/// Builds a hit at the recipient's first attachment plus a native offset.
///
/// The recipient anchor moves the hit by the recipient's size toward the camera.
fn hit(offset: IVec3) -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
            assets: SpriteChoice::Fixed(HIT),
            palettes: SpriteChoice::Fixed(HIT_PALETTE),
            scale: SpriteScale::uniform(1.0),
            color: SpriteColor::Fixed { color: Vec4::ONE },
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
    })
}

impl EffectBehavior for Tane {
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
                0x64,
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
                    *slot = source
                        .zip(target)
                        .map(|(source, target)| (native(source), native(target)));
                }
            }
            if age == 15 {
                branches.push((recipient, EffectOperation::RevealRecipient));
            }
            if (9..28).contains(&age) {
                let offset = IVec3::new(
                    context.random.random_range(-400..400),
                    context.random.random_range(-400..400),
                    context.random.random_range(-400..400),
                );
                branches.push((recipient, hit(offset)));
            }
            let Some((source, target)) = self.lines.get(recipient).cloned().flatten() else {
                continue;
            };
            if age < 15 {
                let difference = target - source;
                // The heading turns native +Z toward the recipient: atan2(dx, dz) in 0x1000 units per turn.
                let heading =
                    Angle::units_from_radians((difference.x as f32).atan2(difference.z as f32))
                        .round() as i32;
                let (cos, sin) = (TRIG.cos(Angle(heading)), TRIG.sin(Angle(heading)));
                for _ in 0..2 {
                    let x = context.random.random_range(-150..150);
                    let y = context.random.random_range(-150..150);
                    let z = context.random.random_range(-50..50);
                    // Native Ry(heading) turns (x, y, z) to (cos x + sin z, y, -sin x + cos z).
                    let (x, z) = vector::rotate_xz(sin, cos, x, z);
                    let offset = IVec3::new(x, y, z);
                    let mesh = if context.random.random_range(0..2) == 1 {
                        BRIGHT
                    } else {
                        DARK
                    };
                    self.seeds.push(Seed {
                        mesh,
                        position: source + offset,
                        // The original divides 16-bit words and truncates toward zero.
                        velocity: difference / 8,
                        angles: IVec2::new(-0x400, heading),
                        age: 0,
                        key: self.keys,
                    });
                    self.keys = self.keys.wrapping_add(1);
                }
            }
        }
        for seed in &mut self.seeds {
            // TANE1 keeps its colors at control 128; TANE2 keeps none at control 0.
            let kept = color::modulation(if seed.mesh == BRIGHT { 0x80 } else { 0 });
            root.push(continued(
                EffectOperation::Mesh(MeshRecipe {
                    anchor: EffectAnchor::frame(WORLD, world(seed.position)),
                    mesh: seed.mesh,
                    animation: MeshAnimation::Samples(Arc::from([MeshSample {
                        transform: Transform {
                            rotation: euler_yxz(IVec3::new(seed.angles.x, seed.angles.y, 0)),
                            // Native Q12 scale 0x200 is 0.125.
                            scale: Vec3::splat(0.125),
                            ..Transform::IDENTITY
                        },
                        display_mix: color::keep(kept),
                        ..MeshSample::IDENTITY
                    }])),
                    ..MeshRecipe::DEFAULT
                }),
                seed.key,
            ));
            if seed.age == 8 {
                let angle = context.random.random_range(0..0x1000);
                let magnitude = context.random.random_range(0..6);
                seed.velocity = IVec3::new(
                    word((TRIG.cos(Angle(angle)).0 * magnitude) >> 8),
                    -0x100,
                    word((TRIG.sin(Angle(angle)).0 * magnitude) >> 8),
                );
                seed.angles = IVec2::new(
                    context.random.random_range(0..0x1000),
                    context.random.random_range(0..0x1000),
                );
            }
            if seed.age > 8 {
                seed.angles.x += 0x80;
                seed.velocity.y += 0x34;
            }
            seed.position += seed.velocity;
            if seed.position.y > 0 {
                seed.velocity.y = -(seed.velocity.y >> 1);
                seed.position.y = 0;
            }
            seed.age += 1;
        }
        self.seeds.retain(|seed| seed.age < SEED_TICKS);
        let mut effect = context.branch(None, 0);
        effect.start_all(root)?;
        for (recipient, operation) in branches {
            context.branch(Some(recipient), 0).start(operation)?;
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)? && self.seeds.is_empty(),
        ))
    }
}
