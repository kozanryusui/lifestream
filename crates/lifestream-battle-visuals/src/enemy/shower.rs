//! Defines SHOWER, a water spray from the acting enemy that rains on each recipient.
//!
//! Shower plays [`SHOWER`](crate::enemy::shower::SHOWER) (enemy effect `0x50`). [`Shower`] runs a
//! branch for each result recipient, starting four ticks apart. The behavior moves the spray pairs
//! and droplets in native units and draws each of them as a one-tick sprite.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Saves the attacker's attachment selector 9 and the recipient's first attachment; plays sound `0x11f` at the acting enemy. |
//! | 0..=31 | Starts a spray pair at the saved attacker point. |
//! | 32 | Plays sound `0x10b` at the recipient. |
//! | 41..=47 | Starts a `BAKU1` and a `JO_C01` burst at the recipient's current point. |
//! | 48 | Starts the 60-tick `HIKARI` mesh at the saved recipient point. |
//! | 48..=82 | Starts two droplets below the saved recipient point. |
//! | 90 | Reveals the recipient's result. |
//! | 100 | Ends the branch; the root returns after the last branch, pair and droplet end. |
//!
//! # Spray pairs
//!
//! A pair born on branch age `b` has the radius
//! `r = 320 + (sin(b * 64) * 320 >> 12)` and a random angle `a` in
//! `0..0x1000`. Its native velocity is the forward step
//! `(0, 0, trunc(horizontal distance / 24))` turned by
//! `Ry(heading) * Rz(0x200) * Ry(trunc(-sin(b * 0x88) / 16))`, where the
//! heading points from the saved attacker point to the saved recipient point.
//! Each tick it draws `DOKU1` group `b >> 1` at Q12 scale `0x2000` at its
//! position and `MIZU` at the native XY offset `(cos(a) * r >> 12, sin(a) * r >> 12, 0)`
//! at Q12 scale `5r`, then moves by its velocity and adds `0x100` to `a`. It
//! ends after 32 draws, twice the `DOKU1` group count.
//!
//! # Recipient bursts
//!
//! | Sprite | Placement about the current point | Q12 scale | Texture |
//! | --- | --- | --- | --- |
//! | `BAKU1` | Native XY radius 800 at angle `(age - 40) * 0x200 - 0x400` | `0x3000` | `DOKU01` |
//! | `JO_C01` | Native offset in `[-300, 299]` per axis | `0x2000` | stage page `seffect3` |
//!
//! Both play their groups once at gray 128.
//!
//! # Light and droplets
//!
//! The `HIKARI` mesh sits at the saved recipient point in camera axes. On mesh
//! age `m` its Q12 scale is `0x800 + 200 * m` and its rotation is native
//! `Rx(-0x400)` in camera axes. It draws with a black packed color and control
//! `m << 6`: its source colors scale by `255 - 4m` out of 255.
//!
//! A droplet starts at the saved recipient X/Z at native Y 0, with a horizontal
//! velocity `(sin(d) * 60 >> 12, cos(d) * 60 >> 12)` at a random angle `d`, a
//! native Y velocity `-150 - random % 50` and a Q12 scale `0x600`, `0x700` or
//! `0x800`. Each tick it draws `TAMA` at gray 128 through its age 21 and
//! `(30 - age) * 16` afterward, then moves by its velocity and adds 10 to its
//! Y velocity. It ends after 30 draws.
//!
//! # Differences
//!
//! - Pairs and droplets draw on their birth tick. The original draws a child
//!   on its birth update only when its callback slot follows the parent's
//!   slot (slot order).

use super::frames::continued;
use crate::native::{native, word, world};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorSlot, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe, FrameSlot,
        MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample, ParticleDistribution,
        ParticleRecipe, PointSelection, SoundRecipe, SpriteAssetId, SpriteChoice, SpriteColor,
        SpritePlayback, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::sync::Arc;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F64RoundMasked;

/// Declares a sprite table of `groups` groups on `texture` with palette row `palette`.
const fn sprite(
    asset: &SpriteAssetId,
    table: &'static str,
    texture: &'static str,
    groups: usize,
    palette: u8,
) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource {
        palette,
        ..SpriteSource::new(
            asset.0,
            table,
            SpriteTextures::Single(texture),
            SpriteFrames::Range {
                start: 0,
                end: groups,
            },
            EffectBlend::Additive,
        )
    })
}

/// Declares SHOWER's light mesh, sprite banks and its dispatch entry.
///
/// Packed palettes `0x7808`, `0x7848`, `0x7888`, `0x78c8` and `0x7e07` shift
/// to rows 480, 481, 482, 483 and 504; minus the palette origin 480 they give
/// rows 0, 1, 2, 3 and 24.
pub(crate) static SHOWER: EffectScript = EffectScript {
    name: "shower",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 25 precedes world-unit conversion.
            scale: 25.0,
            ..MeshSource::new(
                LIGHT.0,
                "ff7/data/battle/special/shower/hikari.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        sprite(
            &POISON,
            "ff7/data/battle/special/shower/doku1.s",
            "ff7/data/battle/special/shower/doku00.tex",
            16,
            0,
        ),
        sprite(
            &BURST,
            "ff7/data/battle/special/shower/baku1.s",
            "ff7/data/battle/special/shower/doku01.tex",
            12,
            BURST_PALETTE,
        ),
        sprite(
            &WATER,
            "ff7/data/battle/special/shower/mizu.s",
            "ff7/data/battle/special/shower/doku02.tex",
            1,
            WATER_PALETTE,
        ),
        sprite(
            &DROP,
            "ff7/data/battle/special/shower/tama.s",
            "ff7/data/battle/special/shower/doku02.tex",
            1,
            DROP_PALETTE,
        ),
        sprite(
            &SPARK,
            "ff7/data/battle/special/shower/jo_c01.s",
            "ff7/data/battle/seffect3.tex",
            8,
            SPARK_PALETTE,
        ),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Selects the `HIKARI` light mesh.
const LIGHT: MeshAssetId = MeshAssetId(0);
/// Selects the `DOKU1` pair bank.
const POISON: SpriteAssetId = SpriteAssetId(0);
/// Selects the `BAKU1` burst bank.
const BURST: SpriteAssetId = SpriteAssetId(1);
/// Selects the `MIZU` orbit bank.
const WATER: SpriteAssetId = SpriteAssetId(2);
/// Selects the `TAMA` droplet bank.
const DROP: SpriteAssetId = SpriteAssetId(3);
/// Selects the `JO_C01` spark bank.
const SPARK: SpriteAssetId = SpriteAssetId(4);
/// Defines the `BAKU1` palette row.
const BURST_PALETTE: u8 = 1;
/// Defines the `MIZU` palette row.
const WATER_PALETTE: u8 = 2;
/// Defines the `TAMA` palette row.
const DROP_PALETTE: u8 = 3;
/// Defines the `JO_C01` palette row.
const SPARK_PALETTE: u8 = 24;

/// Identifies the world-axis frame captured on age 0.
const WORLD: usize = 0;
/// Identifies the branch slot that saves the recipient point on branch age 0.
const TARGET: usize = 0;
/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);
/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 100;
/// Defines the branch age of the light mesh birth.
const LIGHT_AGE: u32 = 48;
/// Defines the light mesh duration in ticks.
const LIGHT_TICKS: u32 = 60;
/// Defines the number of pair draws: twice the 16 `DOKU1` groups.
const PAIR_TICKS: u32 = 32;
/// Defines the number of droplet draws.
const DROP_TICKS: i32 = 30;

/// Holds the saved points of a recipient branch.
#[derive(Clone)]
struct Line {
    /// Native attacker point.
    source: IVec3,
    /// Native recipient point.
    target: IVec3,
}

/// Holds a spray pair.
#[derive(Clone)]
struct Pair {
    /// Native position.
    position: IVec3,
    /// Native velocity per tick.
    velocity: IVec3,
    /// `DOKU1` group, half the birth age.
    group: usize,
    /// Native orbit radius `r`.
    radius: i32,
    /// Native orbit angle.
    angle: i32,
    /// Number of draws.
    age: u32,
    /// Continuity key of the `DOKU1` sprite; the orbiting water uses the next key.
    key: u16,
}

/// Holds a droplet.
#[derive(Clone)]
struct Droplet {
    /// Native position.
    position: IVec3,
    /// Native velocity per tick.
    velocity: IVec3,
    /// Q12 sprite scale.
    scale: i32,
    /// Number of draws.
    age: i32,
    /// Continuity key of the droplet sprite.
    key: u16,
}

/// Plays the spray pairs, recipient bursts, lights, droplets and result reveals.
#[derive(Clone)]
struct Shower {
    /// Saved points per recipient, set on branch age 0.
    lines: Vec<Option<Line>>,
    /// Live pairs in birth order.
    pairs: Vec<Pair>,
    /// Live droplets in birth order.
    drops: Vec<Droplet>,
    /// Continuity key of the next started pair or droplet.
    keys: u16,
}

/// Supplies the empty state cloned at each start.
static TEMPLATE: Shower = Shower {
    lines: Vec::new(),
    pairs: Vec::new(),
    drops: Vec::new(),
    keys: 0,
};

/// Returns the palette row that `bank` declares.
fn palette(bank: &SpriteAssetId) -> u8 {
    [
        (BURST, BURST_PALETTE),
        (WATER, WATER_PALETTE),
        (DROP, DROP_PALETTE),
        (SPARK, SPARK_PALETTE),
    ]
    .into_iter()
    .find(|(id, _)| id == bank)
    .map_or(0, |(_, row)| row)
}

/// Builds a one-tick camera-facing sprite of `group` of `bank` at a native world position.
///
/// `scale` is the Q12 scale over `0x1000`.
fn dot(
    bank: SpriteAssetId,
    group: usize,
    position: IVec3,
    scale: i32,
    gray_value: i32,
) -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::frame(WORLD, world(position)).unshifted(),
            palettes: SpriteChoice::Fixed(palette(&bank)),
            assets: SpriteChoice::Fixed(bank),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(group),
                ticks: 1,
            },
            scale: SpriteScale::uniform(Q12(scale).to_f32()),
            color: SpriteColor::gray(color::modulation(gray_value)),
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

/// Builds a burst of `bank` that plays its groups once at the recipient's current point plus a native offset.
///
/// `scale` is the Q12 scale over `0x1000`.
fn burst(bank: SpriteAssetId, offset: IVec3, scale: i32) -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::recipient(PointSelection::Attachment(0)).unshifted(),
            palettes: SpriteChoice::Fixed(palette(&bank)),
            assets: SpriteChoice::Fixed(bank),
            scale: SpriteScale::uniform(Q12(scale).to_f32()),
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
    })
}

/// Builds the `HIKARI` light at the saved recipient point in camera axes.
fn light() -> EffectOperation {
    let samples: Vec<MeshSample> = (0..LIGHT_TICKS as i32)
        .map(|age| {
            // Control age << 6 with a black packed color keeps 255 - (control >> 4) of the source colors.
            MeshSample {
                transform: Transform {
                    rotation: euler_yxz(IVec3::new(-0x400, 0, 0)),
                    scale: Vec3::splat(Q12(0x800 + 200 * age).to_f32()),
                    ..Transform::IDENTITY
                },
                display_mix: color::keep(color::inverse_level(age << 6)),
                ..MeshSample::IDENTITY
            }
        })
        .collect();
    EffectOperation::Mesh(MeshRecipe {
        anchor: EffectAnchor::saved(TARGET),
        mesh: LIGHT,
        animation: MeshAnimation::Samples(Arc::from(samples)),
        motion: Some(MeshMotion::Camera),
        ..MeshRecipe::DEFAULT
    })
}

/// Returns the native velocity of the pair born on branch age `birth` along `line`.
fn pair_velocity(line: &Line, birth: i32) -> IVec3 {
    // The original subtracts and squares signed 16-bit coordinates.
    let dx = word(line.target.x - line.source.x);
    let dz = word(line.target.z - line.source.z);
    let speed = ((dx * dx + dz * dz) as f32).sqrt() as i32 / 24;
    let angle = Angle::RADIANS_PER_UNIT;
    let heading = (dx as f32).atan2(dz as f32);
    let sway = ((-TRIG.sin(Angle(birth * 0x88))).0 / 16) as f32 * angle;
    // Native column-vector rotations Ry(heading) * Rz(0x200) * Ry(sway) turn the forward step.
    let step = Quat::from_rotation_y(heading)
        * Quat::from_rotation_z(512.0 * angle)
        * Quat::from_rotation_y(sway)
        * Vec3::new(0.0, 0.0, speed as f32);
    step.trunc().as_ivec3()
}

impl EffectBehavior for Shower {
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
        }
        let mut branches: Vec<(usize, EffectOperation)> = Vec::new();
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if age == 0 {
                branches.push((
                    recipient,
                    EffectOperation::CaptureAnchor {
                        slot: AnchorSlot(TARGET),
                        anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                    },
                ));
                branches.push((
                    recipient,
                    EffectOperation::sound(SoundRecipe::at(
                        0x11f,
                        EffectAnchor::source(PointSelection::Attachment(0)),
                    )),
                ));
                let source = context
                    .source
                    .as_ref()
                    .and_then(|source| source.attachments.get(9).cloned().flatten());
                let target = context
                    .recipient_points
                    .get(recipient)
                    .and_then(|point| point.as_ref())
                    .map(|point| point.position);
                if let Some(line) = self.lines.get_mut(recipient) {
                    *line = source.zip(target).map(|(source, target)| Line {
                        source: native(source),
                        target: native(target),
                    });
                }
            }
            let line = self.lines.get(recipient).cloned().flatten();
            if let Some(line) = line.as_ref().filter(|_| age < PAIR_TICKS) {
                let birth = age as i32;
                self.pairs.push(Pair {
                    position: line.source,
                    velocity: pair_velocity(line, birth),
                    group: (age >> 1) as usize,
                    radius: TRIG.sin(Angle(birth << 6)).mul(0x140) + 0x140,
                    angle: context.random.random_range(0..0x1000),
                    age: 0,
                    key: self.keys,
                });
                self.keys = self.keys.wrapping_add(2);
            }
            if age == 32 {
                branches.push((
                    recipient,
                    EffectOperation::sound(SoundRecipe::at(
                        0x10b,
                        EffectAnchor::recipient(PointSelection::Attachment(0)),
                    )),
                ));
            }
            if (41..48).contains(&age) {
                let angle = (age as i32 - 40) * 0x200 - 0x400;
                let ring = IVec3::new(
                    TRIG.cos(Angle(angle)).mul(800),
                    TRIG.sin(Angle(angle)).mul(800),
                    0,
                );
                branches.push((recipient, burst(BURST, ring, 0x3000)));
                let jitter = IVec3::new(
                    context.random.random_range(-300..300),
                    context.random.random_range(-300..300),
                    context.random.random_range(-300..300),
                );
                branches.push((recipient, burst(SPARK, jitter, 0x2000)));
            }
            if age == LIGHT_AGE {
                branches.push((recipient, light()));
            }
            let drops = LIGHT_AGE..LIGHT_AGE + 35;
            if let Some(line) = line.as_ref().filter(|_| drops.contains(&age)) {
                for _ in 0..2 {
                    let direction = context.random.random_range(0..0x1000);
                    let rise = context.random.random_range(0..50);
                    let size = context.random.random_range(0..3);
                    self.drops.push(Droplet {
                        position: IVec3::new(line.target.x, 0, line.target.z),
                        velocity: IVec3::new(
                            TRIG.sin(Angle(direction)).mul(60),
                            -150 - rise,
                            TRIG.cos(Angle(direction)).mul(60),
                        ),
                        scale: 0x600 + (size << 8),
                        age: 0,
                        key: self.keys,
                    });
                    self.keys = self.keys.wrapping_add(1);
                }
            }
            if age == 90 {
                branches.push((recipient, EffectOperation::RevealRecipient));
            }
        }
        for pair in &mut self.pairs {
            root.push(continued(
                dot(POISON, pair.group, pair.position, 0x2000, 128),
                pair.key,
            ));
            let orbit = pair.position
                + IVec3::new(
                    TRIG.cos(Angle(pair.angle)).mul(pair.radius),
                    TRIG.sin(Angle(pair.angle)).mul(pair.radius),
                    0,
                );
            root.push(continued(
                dot(WATER, 0, orbit, 5 * pair.radius, 128),
                pair.key.wrapping_add(1),
            ));
            pair.position += pair.velocity;
            pair.angle += 0x100;
            pair.age += 1;
        }
        self.pairs.retain(|pair| pair.age < PAIR_TICKS);
        for drop in &mut self.drops {
            let value = if drop.age < 22 {
                128
            } else {
                (30 - drop.age) * 16
            };
            root.push(continued(
                dot(DROP, 0, drop.position, drop.scale, value),
                drop.key,
            ));
            drop.position += drop.velocity;
            drop.velocity.y += 10;
            drop.age += 1;
        }
        self.drops.retain(|drop| drop.age < DROP_TICKS);
        let mut effect = context.branch(None, 0);
        effect.start_all(root)?;
        for (recipient, operation) in branches {
            context.branch(Some(recipient), 0).start(operation)?;
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?
                && self.pairs.is_empty()
                && self.drops.is_empty(),
        ))
    }
}
