//! Defines HO_DEN, an electric discharge from the acting enemy to each recipient.
//!
//! Energy Ball and Ruby Ray play [`HO_DEN`](crate::enemy::ho_den::HO_DEN) (enemy effect `0x2b`).
//! [`HoDen`] runs a branch for each result recipient, starting four ticks apart, under a darkened
//! arena. The behavior draws every part as a one-tick mesh or sprite from native positions.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Saves the attacker's attachment selector 9, the recipient's first attachment, their direction basis `B` and distance `D`; plays sound `0x1c8` at the acting enemy; starts the arena fade to Q12 `0x1000` over 20 ticks. |
//! | 0..=35 | Draws the `HIKARI1` glow at the attacker point. |
//! | 0, 4, 8 | Starts a 20-tick `ELEC1` worker at the attacker point. |
//! | 20..=35 | Draws the arc and the ball assemblies. |
//! | 20..=27 | Starts a four-tick `HOUDEN` flash at the attacker point. |
//! | 28..=42 | Starts two `BAKU1` sparks at the saved recipient point. |
//! | 35 | Reveals the recipient's result and plays sound `0xfa` at the recipient. |
//! | 44 | Starts the arena fade to zero over 10 ticks. |
//! | 45 | Ends the branch. |
//!
//! # Parts
//!
//! Ages `w` are worker ages. Meshes rotate by native Euler `Ry * Rx * Rz`
//! angles and scale by Q12 words. A mesh control `c` keeps `min(2c, 255) / 255`
//! of the source colors; a sprite gray `g` draws at `min(2g, 255) / 255`.
//!
//! | Part | Placement | Rotation and Q12 scale | Color |
//! | --- | --- | --- | --- |
//! | `HIKARI1` glow | Attacker point | Camera-facing, `0x2000 + 200w`, group `w & 1` | Gray 128 through `w = 27`, then `16 * (36 - w)` |
//! | `ELEC1` inner | Attacker point | `(64w, 128w, 0)`, `0x2000 - 409w` | Control `6w` |
//! | `ELEC1` outer | Attacker point | `(64w, -128w, 0)`, `0x1800 - 307w` | Control `6w` |
//! | Arc `E3..E9` | Attacker point | `B * Rx(-0x400)`, `(0x2000, trunc(s * w / 10), 0x2000)` with `s = trunc(D * 0x1200 / 3000)`; mesh `E(3 + w % 7)` | Control `16 * I` |
//! | `TAMA1`, `TAMA2`, `MOTO` | Attacker point plus `B * (0, 0, trunc(D * w / 10))` | `B * Rx(-0x400)`, `0x2000` | Control `16 * I` |
//! | Ball `HIKARI1` | As the ball meshes | Camera-facing, `0x3000`, group `w & 1` | Gray `20 * I` |
//! | `HOUDEN` | Attacker point | `B * (-0x400, random, 0)` in `Rx * Ry * Rz` order, `0x3000`; mesh `HOUDEN1..4` at random | Control `128 - 32w` |
//! | `BAKU1` | Saved recipient point plus `[-600, 599]` per axis | Camera-facing, `0x2000`, plays its 16 groups once | Gray 128 |
//!
//! The arc and ball assemblies each hold an intensity `I` that starts at 8
//! and falls by 1 after each draw on worker ages 9..=15.
//!
//! # Packed color
//!
//! No worker of this effect sets a [packed color](crate#packed-color) other
//! than black, so the meshes draw under black and a control darkens the source
//! colors.
//!
//! # Differences
//!
//! - The original shares `B` and both intensities between the recipient
//!   branches: a later branch replaces the direction of earlier assemblies and
//!   every assembly lowers the same intensity. Lifestream gives each branch its
//!   own basis and intensities (shared branch state).

use super::frames::continued;
use crate::native::{native, word, world};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Q12Vec3, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{euler_xyz, euler_yxz, from_native_matrix};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe,
        FrameSlot, MeshAnimation, MeshAssetId, MeshRecipe, MeshSample, ParticleDistribution,
        ParticleRecipe, PointSelection, SoundRecipe, SpriteAssetId, SpriteChoice, SpriteColor,
        SpritePlayback, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use crate::direction_basis;

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, sync::Arc};

/// Declares a mesh with the native descriptor multiplier 25.
///
/// Members missing in `textures` resolve beside the descriptor.
const fn mesh(asset: &MeshAssetId, descriptor: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        texture_directory: Some("ff7/data/battle/special/ho_den"),
        ..MeshSource::new(asset.0, descriptor, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Declares HO_DEN's meshes, sprite banks and its dispatch entry.
///
/// The effect directory holds `ELEC1`, `TAMA1`, `TAMA2`, `MOTO` and the
/// textures `E1..E6`; the other meshes and textures load from the battle
/// directory. Packed palettes `0x78c8` and `0x7948` shift to rows 483 and
/// 485; minus the palette origin 480 they give rows 3 and 5.
pub(crate) static HO_DEN: EffectScript = EffectScript {
    name: "ho_den",
    assets: &[
        mesh(&ELEC, "ff7/data/battle/special/ho_den/elec1.rsd"),
        mesh(&HOUDEN[0], "ff7/data/battle/houden1.rsd"),
        mesh(&HOUDEN[1], "ff7/data/battle/houden2.rsd"),
        mesh(&HOUDEN[2], "ff7/data/battle/houden3.rsd"),
        mesh(&HOUDEN[3], "ff7/data/battle/houden4.rsd"),
        mesh(&ARC[0], "ff7/data/battle/e3.rsd"),
        mesh(&ARC[1], "ff7/data/battle/e4.rsd"),
        mesh(&ARC[2], "ff7/data/battle/e5.rsd"),
        mesh(&ARC[3], "ff7/data/battle/e6.rsd"),
        mesh(&ARC[4], "ff7/data/battle/e7.rsd"),
        mesh(&ARC[5], "ff7/data/battle/e8.rsd"),
        mesh(&ARC[6], "ff7/data/battle/e9.rsd"),
        mesh(&BALL[0], "ff7/data/battle/special/ho_den/tama1.rsd"),
        mesh(&BALL[1], "ff7/data/battle/special/ho_den/tama2.rsd"),
        mesh(&BALL[2], "ff7/data/battle/special/ho_den/moto.rsd"),
        EffectAsset::Sprite(SpriteSource {
            palette: GLOW_PALETTE,
            ..SpriteSource::new(
                GLOW.0,
                "ff7/data/battle/special/ho_den/hikari1.s",
                SpriteTextures::Single("ff7/data/battle/ho_den02.tex"),
                SpriteFrames::Range { start: 0, end: 2 },
                EffectBlend::Additive,
            )
        }),
        EffectAsset::Sprite(SpriteSource {
            palette: SPARK_PALETTE,
            ..SpriteSource::new(
                SPARK.0,
                "ff7/data/battle/special/ho_den/baku1.s",
                SpriteTextures::Single("ff7/data/battle/ho_den03.tex"),
                SpriteFrames::Range { start: 0, end: 16 },
                EffectBlend::Additive,
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Selects the `ELEC1` mesh.
const ELEC: MeshAssetId = MeshAssetId(0);
/// Selects the `HOUDEN1..4` flash meshes.
const HOUDEN: [MeshAssetId; 4] = [
    MeshAssetId(1),
    MeshAssetId(2),
    MeshAssetId(3),
    MeshAssetId(4),
];
/// Selects the `E3..E9` arc meshes.
const ARC: [MeshAssetId; 7] = [
    MeshAssetId(5),
    MeshAssetId(6),
    MeshAssetId(7),
    MeshAssetId(8),
    MeshAssetId(9),
    MeshAssetId(10),
    MeshAssetId(11),
];
/// Selects the `TAMA1`, `TAMA2` and `MOTO` ball meshes in draw order.
const BALL: [MeshAssetId; 3] = [MeshAssetId(12), MeshAssetId(13), MeshAssetId(14)];

/// Defines the continuity keys per recipient branch, one per drawn part.
const BRANCH_KEYS: u16 = 16;
/// Selects the `HIKARI1` glow bank.
const GLOW: SpriteAssetId = SpriteAssetId(0);
/// Selects the `BAKU1` spark bank.
const SPARK: SpriteAssetId = SpriteAssetId(1);
/// Defines the `HIKARI1` palette row.
const GLOW_PALETTE: u8 = 3;
/// Defines the `BAKU1` palette row.
const SPARK_PALETTE: u8 = 5;

/// Identifies the world-axis frame captured on age 0.
const WORLD: usize = 0;
/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);
/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 45;
/// Defines the branch age of the arc and ball assemblies' first draw.
const ASSEMBLY_AGE: u32 = 20;

/// Holds the saved inputs of a recipient branch.
#[derive(Clone)]
struct Line {
    /// Native attacker point.
    source: IVec3,
    /// Native recipient point.
    target: IVec3,
    /// Native source-to-recipient direction basis `B`.
    basis: Mat3,
    /// Native 3D distance `D`, saved as a signed 16-bit word.
    distance: i32,
    /// Arc intensity `I`.
    arc: i32,
    /// Ball intensity `I`.
    ball: i32,
}

/// Holds a `HOUDEN` flash.
#[derive(Clone)]
struct Flash {
    /// Recipient index of the branch.
    recipient: usize,
    /// Selected flash mesh.
    mesh: MeshAssetId,
    /// Native Y angle.
    angle: i32,
    /// Number of draws.
    age: i32,
}

/// Plays the recipient branches, the arena fade and the result reveals.
#[derive(Clone)]
struct HoDen {
    /// Saved inputs per recipient, set on branch age 0.
    lines: Vec<Option<Line>>,
    /// Live flashes in birth order.
    flashes: Vec<Flash>,
}

/// Supplies the empty state cloned at each start.
static TEMPLATE: HoDen = HoDen {
    lines: Vec::new(),
    flashes: Vec::new(),
};

/// Builds a one-tick mesh at a native world position, or nothing for a zero scale.
///
/// `rotation` is a native rotation matrix, `scale` holds Q12 words per local
/// axis and `control` keeps [`color::modulation`] of the source colors under
/// a black packed color.
fn part(
    asset: &MeshAssetId,
    position: IVec3,
    rotation: Quat,
    scale: IVec3,
    control: i32,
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
            display_mix: color::keep(color::modulation(control)),
            ..MeshSample::IDENTITY
        }])),
        ..MeshRecipe::DEFAULT
    }))
}

/// Builds a one-tick camera-facing `HIKARI1` sprite at a native world position.
///
/// `scale` is the Q12 scale over `0x1000`.
fn glow(position: IVec3, group: usize, scale: i32, value: i32) -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::frame(WORLD, world(position)).unshifted(),
            assets: SpriteChoice::Fixed(GLOW),
            palettes: SpriteChoice::Fixed(GLOW_PALETTE),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(group),
                ticks: 1,
            },
            scale: SpriteScale::uniform(Q12(scale).to_f32()),
            color: SpriteColor::gray(color::modulation(value)),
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

/// Builds a `BAKU1` spark that plays its groups once at a native world position.
fn spark(position: IVec3) -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::frame(WORLD, world(position)).unshifted(),
            assets: SpriteChoice::Fixed(SPARK),
            palettes: SpriteChoice::Fixed(SPARK_PALETTE),
            // Native Q12 scale 0x2000 is 2.0.
            scale: SpriteScale::uniform(2.0),
            color: SpriteColor::gray(color::modulation(128)),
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

/// Returns the arena darkening weight for each tick from age 0.
///
/// The stage fade is a Q16 accumulator. Branch `n` starts a rise to `0x1000`
/// over 20 ticks at age `4n` and a fall to zero over 10 ticks at age
/// `4n + 44`. Each start computes its per-tick step from the current value. A
/// stage fade `f` weighs `min(f >> 4, 255) / 255`.
fn stage_fade(recipients: usize) -> Vec<f32> {
    let recipients = recipients.max(1) as i64;
    let last = 4 * (recipients - 1) + 44;
    let mut fade: i64 = 0;
    let mut step: i64 = 0;
    let mut remaining: i64 = 0;
    (0..=last + 10)
        .map(|age| {
            if age % 4 == 0 && age / 4 < recipients {
                step = (0x1000_0000 - fade) / 20;
                remaining = 20;
            }
            if age >= 44 && (age - 44) % 4 == 0 && age <= last {
                step = -fade / 10;
                remaining = 10;
            }
            let weight = color::stage_weight((fade >> 16) as i32);
            if remaining > 0 {
                fade += step;
                remaining -= 1;
            }
            weight
        })
        .collect()
}

impl EffectBehavior for HoDen {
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
            root.push(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(stage_fade(context.recipients)),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Mix,
            });
        }
        let mut branches: Vec<(usize, EffectOperation)> = Vec::new();
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if age == 0 {
                branches.push((
                    recipient,
                    EffectOperation::sound(SoundRecipe::at(
                        0x1c8,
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
                if let Some(slot) = self.lines.get_mut(recipient) {
                    *slot = source.zip(target).map(|(source, target)| {
                        let source = native(source);
                        let target = native(target);
                        // The original subtracts and squares signed 16-bit coordinates.
                        let difference = (target - source).as_vec3();
                        Line {
                            source,
                            target,
                            // A vertical or zero direction collapses the parts, as the original's zero basis does.
                            basis: direction_basis(difference).unwrap_or(Mat3::ZERO),
                            distance: word(difference.length() as i32),
                            arc: 8,
                            ball: 8,
                        }
                    });
                }
            }
            if age == 35 {
                branches.push((recipient, EffectOperation::RevealRecipient));
                branches.push((
                    recipient,
                    EffectOperation::sound(SoundRecipe::at(
                        0xfa,
                        EffectAnchor::recipient(PointSelection::Attachment(0)),
                    )),
                ));
            }
            let Some(line) = self.lines.get(recipient).cloned().flatten() else {
                continue;
            };
            let age = age as i32;
            // Each part continues its draw of the previous tick in the root.
            let key = |part: u16| BRANCH_KEYS * recipient as u16 + part;
            let keyed = |operation: Option<EffectOperation>, part: u16| {
                operation.map(|operation| continued(operation, key(part)))
            };
            if age < 36 {
                let value = if age <= 27 { 128 } else { 16 * (36 - age) };
                root.push(continued(
                    glow(line.source, (age & 1) as usize, 0x2000 + 200 * age, value),
                    key(0),
                ));
            }
            for (part_key, birth) in [(1, 0), (3, 4), (5, 8)] {
                let worker = age - birth;
                if (0..20).contains(&worker) {
                    let inner = euler_yxz(IVec3::new(64 * worker, 128 * worker, 0));
                    let outer = euler_yxz(IVec3::new(64 * worker, -128 * worker, 0));
                    root.extend(keyed(
                        part(
                            &ELEC,
                            line.source,
                            inner,
                            IVec3::splat(0x2000 - 409 * worker),
                            6 * worker,
                        ),
                        part_key,
                    ));
                    root.extend(keyed(
                        part(
                            &ELEC,
                            line.source,
                            outer,
                            IVec3::splat(0x1800 - 307 * worker),
                            6 * worker,
                        ),
                        part_key + 1,
                    ));
                }
            }
            let tilted = from_native_matrix(&line.basis) * euler_yxz(IVec3::new(-0x400, 0, 0));
            let worker = age - ASSEMBLY_AGE as i32;
            if (0..16).contains(&worker) {
                // The arc's Q12 length seed is trunc(D * 0x1200 / 3000), saved as a signed 16-bit word.
                let seed = word((line.distance * 0x1200) / 3000);
                let arc = ARC
                    .get((worker % 7) as usize)
                    .cloned()
                    .unwrap_or(MeshAssetId(0));
                root.extend(keyed(
                    part(
                        &arc,
                        line.source,
                        tilted,
                        IVec3::new(0x2000, seed * worker / 10, 0x2000),
                        16 * line.arc,
                    ),
                    7,
                ));
                // The ball travels along the basis Z axis by trunc(D * w / 10) native units.
                let reach = Vec3::new(0.0, 0.0, (line.distance * worker / 10) as f32);
                let ball = line.source + (line.basis * reach).trunc().as_ivec3();
                for (part_key, mesh) in (8..).zip(&BALL) {
                    root.extend(keyed(
                        part(mesh, ball, tilted, IVec3::splat(0x2000), 16 * line.ball),
                        part_key,
                    ));
                }
                root.push(continued(
                    glow(ball, (worker & 1) as usize, 0x3000, 20 * line.ball),
                    key(15),
                ));
                if let Some(Some(line)) = self.lines.get_mut(recipient).filter(|_| worker > 8) {
                    line.arc -= 1;
                    line.ball -= 1;
                }
            }
            if (20..28).contains(&age) {
                let index = context.random.random_range(0..4);
                self.flashes.push(Flash {
                    recipient,
                    mesh: HOUDEN.get(index).cloned().unwrap_or(MeshAssetId(1)),
                    angle: context.random.random_range(0..0x1000),
                    age: 0,
                });
            }
            if (28..43).contains(&age) {
                for _ in 0..2 {
                    let offset = IVec3::new(
                        context.random.random_range(-600..600),
                        context.random.random_range(-600..600),
                        context.random.random_range(-600..600),
                    );
                    root.push(spark(line.target + offset));
                }
            }
        }
        for flash in &mut self.flashes {
            let Some(Some(line)) = self.lines.get(flash.recipient) else {
                continue;
            };
            let rotation =
                from_native_matrix(&line.basis) * euler_xyz(IVec3::new(-0x400, flash.angle, 0));
            root.extend(part(
                &flash.mesh,
                line.source,
                rotation,
                IVec3::splat(0x3000),
                128 - 32 * flash.age,
            ));
            flash.age += 1;
        }
        self.flashes.retain(|flash| flash.age < 4);
        let mut effect = context.branch(None, 0);
        effect.start_all(root)?;
        for (recipient, operation) in branches {
            context.branch(Some(recipient), 0).start(operation)?;
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)? && self.flashes.is_empty(),
        ))
    }
}
