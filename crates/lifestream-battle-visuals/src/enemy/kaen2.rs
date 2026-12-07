//! Defines KAEN2, three fireballs from the acting enemy to each recipient.
//!
//! [`Kaen2`] runs a branch for each result recipient, starting four ticks
//! apart. Effect `0x3a` (Fire Shell, Gush, S-Mine) plays it.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0, 4, 8 | Plays sound `0x163` at the acting enemy and launches a fireball from its attachment selector 8. |
//! | 1, 5, 9 | Starts the `HASSYA1` launch flash at the attacker point. |
//! | 8, 12, 16 | Starts the `HIT1` flash at the fireball's end point. |
//! | 13..=19 | Starts two drifting `BAKU1` bursts near the recipient point each tick. |
//! | 14 | Plays sound `0x7c` at the recipient and starts eight bouncing `HAHEN` fragments. |
//! | 15 | Reveals the recipient's result. |
//! | 40 | Ends the branch; the root returns after the last branch ends. |
//!
//! The launch flashes, the hit flashes and the bursts start a tick after the
//! original spawns them, because the original runs their pool before the
//! branch's own update.
//!
//! # Fireball
//!
//! A fireball draws eight ticks. On tick `q` it sits at the attacker point
//! plus `q` native steps `trunc((recipient - attacker) / 8)` per axis and
//! draws `SOTO` shape `q + 1` and the `HIKARI1` glow at Q12 scale `0x1000`.
//! The shape turns by the native direction basis of the step, then by native
//! Euler `(-0x400, 0, 0)`, at Q12 scale `(0x800, 0xc00, 0x800)`. The hit flash
//! sits at the end point after eight steps, within native `[-400, 399]` per
//! axis, and the launch flash at the attacker point; both play their 8
//! groups, at Q12 scales `0x3000` and `0x2000`.
//!
//! # Bursts and fragments
//!
//! A burst starts within native `[-600, 599]` of the recipient point with the
//! native velocity `(0, -160, 0)` turned by native Euler `(x, 0, z)`, `x` and
//! `z` in `[-600, 599]`. After each draw it adds its velocity, then loses
//! `trunc(v / 8)` per axis. It plays the 16 `BAKU1` groups at Q12 scale
//! `0x3000`.
//!
//! A fragment starts on the ground within native `[-200, 199]` of the
//! recipient's X/Z with the native velocity `(0, m, 0)` turned by native
//! Euler `(x, 0, z)`, where `m = -350 + 2 * (random % 100)` and `x` and `z`
//! are `random % 800 - 400`. After each draw it adds its velocity, bounces
//! at the ground with a negated Y velocity, then adds 20 to the Y velocity.
//! It holds `HAHEN` group `g = random % 20` for 20 ticks at Q12 scale
//! `0x1400` (`g < 4`) or `0x2000`, rolls by `0x200` angle units per tick and
//! draws gray 128 through age 12, then 16 less per age.
//!
//! # Allowed differences
//!
//! - Uninitialized values (category: uninitialized values). A fragment's
//!   first roll angle comes from an earlier user of its record in the
//!   original. Lifestream selects a random angle.

use crate::direction_basis;
use crate::native::{native_vec, world};
use lifestream_battle::authoring::color;
use lifestream_fixed::Angle;

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{euler_yxz, from_native_matrix};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorSlot, ContinuityKey, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId,
        MeshRecipe, MeshSample, ParticleDistribution, ParticleIntegrator, ParticleRecipe,
        PointSelection, RadialSample, SoundRecipe, SpriteAngle, SpriteAssetId, SpriteChoice,
        SpriteColor, SpritePlayback, SpriteRecipe, SpriteSample, SpriteScale, SpriteTrack,
        TrackPlane, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::Result;
use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};
use std::sync::Arc;

/// Declares the KAEN2 fireballs, bursts and fragments.
pub(crate) static KAEN2: EffectScript = EffectScript {
    name: "kaen2",
    assets: &ASSETS,
    entries: &EffectScriptEntry::start(&KAEN2_START),
};

/// Supplies the state cloned at each invocation.
static KAEN2_START: Kaen2 = Kaen2 { steps: Vec::new() };

/// Lists the `SOTO` shapes with native geometry multiplier 25 and descriptor
/// flags `0xb1` (additive), and the sprite banks.
///
/// Palette rows are each table's packed palette `>> 6` minus the palette origin 480.
static ASSETS: [EffectAsset; 13] = [
    flame(0, "ff7/data/battle/special/kaen2/soto1.rsd"),
    flame(1, "ff7/data/battle/special/kaen2/soto2.rsd"),
    flame(2, "ff7/data/battle/special/kaen2/soto3.rsd"),
    flame(3, "ff7/data/battle/special/kaen2/soto4.rsd"),
    flame(4, "ff7/data/battle/special/kaen2/soto5.rsd"),
    flame(5, "ff7/data/battle/special/kaen2/soto6.rsd"),
    flame(6, "ff7/data/battle/special/kaen2/soto7.rsd"),
    flame(7, "ff7/data/battle/special/kaen2/soto8.rsd"),
    sprite(
        LAUNCH,
        LAUNCH_PALETTE,
        "ff7/data/battle/special/kaen2/hassya1.s",
        KAEN202,
        8,
    ),
    sprite(
        GLOW,
        GLOW_PALETTE,
        "ff7/data/battle/special/kaen2/hikari1.s",
        KAEN202,
        1,
    ),
    sprite(
        HIT,
        HIT_PALETTE,
        "ff7/data/battle/special/kaen2/hit1.s",
        KAEN202,
        8,
    ),
    sprite(
        BURST,
        BURST_PALETTE,
        "ff7/data/battle/special/kaen2/baku1.s",
        "ff7/data/battle/kaen203.tex",
        16,
    ),
    sprite(
        FRAGMENT,
        FRAGMENT_PALETTE,
        "ff7/data/battle/special/kaen2/hahen.s",
        KAEN202,
        20,
    ),
];

/// Defines the VFS path of the effect's main sprite texture.
const KAEN202: &str = "ff7/data/battle/special/kaen2/kaen202.tex";

/// Declares a flame shape with native geometry multiplier 25.
const fn flame(asset: usize, descriptor: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        ..MeshSource::new(asset, descriptor, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Declares sprite table `table` of bank `asset` with palette row `palette` and `groups` groups.
const fn sprite(
    asset: SpriteAssetId,
    palette: u8,
    table: &'static str,
    texture: &'static str,
    groups: usize,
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

/// Identifies the launch flash bank.
const LAUNCH: SpriteAssetId = SpriteAssetId(8);
/// Identifies the fireball glow bank.
const GLOW: SpriteAssetId = SpriteAssetId(9);
/// Identifies the end point flash bank.
const HIT: SpriteAssetId = SpriteAssetId(10);
/// Identifies the recipient burst bank.
const BURST: SpriteAssetId = SpriteAssetId(11);
/// Identifies the ground fragment bank.
const FRAGMENT: SpriteAssetId = SpriteAssetId(12);

/// Selects the launch flash palette row.
const LAUNCH_PALETTE: u8 = 5;
/// Selects the glow palette row.
const GLOW_PALETTE: u8 = 2;
/// Selects the end point flash palette row.
const HIT_PALETTE: u8 = 3;
/// Selects the burst palette row.
const BURST_PALETTE: u8 = 4;
/// Selects the fragment palette row.
const FRAGMENT_PALETTE: u8 = 1;

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);

/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 40;

/// Defines the number of fireball steps between the attacker and the recipient.
const STEPS: u32 = 8;

/// Defines the branch ages that launch a fireball.
const LAUNCHES: [u32; 3] = [0, 4, 8];

/// Attacker attachment selector that the fireballs leave from.
const ATTACKER: usize = 8;

/// Slot of the saved attacker point.
const ATTACKER_SLOT: usize = 0;

/// Slot of the saved recipient point.
const RECIPIENT_SLOT: usize = 1;

/// Plays recipient-spaced fireballs, bursts, fragments and result reveals.
#[derive(Clone)]
struct Kaen2 {
    /// Invocation-owned native fireball step per tick, keyed by recipient index.
    steps: Vec<(usize, IVec3)>,
}

impl EffectBehavior for Kaen2 {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if age == 0 {
                let source = context
                    .source
                    .as_ref()
                    .and_then(|source| source.attachments.get(ATTACKER).cloned().flatten());
                let target = context
                    .recipient_points
                    .get(recipient)
                    .and_then(|point| point.as_ref())
                    .map(|point| point.position);
                if let Some((source, target)) = source.zip(target) {
                    // Division truncates per axis.
                    let difference = native_vec(target - source).round();
                    self.steps
                        .push((recipient, (difference / STEPS as f32).trunc().as_ivec3()));
                }
            }
            let step = self
                .steps
                .iter()
                .find(|(owner, _)| *owner == recipient)
                .map(|(_, step)| *step);
            let mut operations = Vec::new();
            if age == 0 {
                operations.push(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(ATTACKER_SLOT),
                    anchor: EffectAnchor::source(PointSelection::Attachment(ATTACKER)),
                });
                operations.push(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(RECIPIENT_SLOT),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                });
            }
            for launch in LAUNCHES {
                if age == launch {
                    operations.push(EffectOperation::sound(SoundRecipe::at(
                        0x163,
                        EffectAnchor::source(PointSelection::Attachment(0)),
                    )));
                }
                if age == launch + 1 {
                    operations.push(fixed(
                        LAUNCH,
                        LAUNCH_PALETTE,
                        2.0,
                        ATTACKER_SLOT,
                        Vec3::ZERO,
                    ));
                }
                if let Some(step) = step {
                    if (launch..launch + STEPS).contains(&age) {
                        fireball(&mut operations, step, age - launch);
                    }
                    if age == launch + STEPS {
                        let end = world(step * STEPS as i32 + jitter(&mut context.random, 400));
                        operations.push(fixed(HIT, HIT_PALETTE, 3.0, ATTACKER_SLOT, end));
                    }
                }
            }
            if (13..20).contains(&age) {
                for _ in 0..2 {
                    operations.push(burst(&mut context.random));
                }
            }
            if age == 14 {
                operations.push(EffectOperation::sound(SoundRecipe::at(
                    0x7c,
                    EffectAnchor::recipient(PointSelection::Attachment(0)),
                )));
                for _ in 0..8 {
                    operations.push(fragment(&mut context.random));
                }
            }
            if age == 15 {
                operations.push(EffectOperation::RevealRecipient);
            }
            let mut branch = context.branch(Some(recipient), 0);
            branch.start_all(operations)?;
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}

/// Returns independent native offsets in `[-range, range - 1]` per axis.
fn jitter(random: &mut SmallRng, range: i32) -> IVec3 {
    IVec3::new(
        random.random_range(-range..range),
        random.random_range(-range..range),
        random.random_range(-range..range),
    )
}

/// Returns the native vector `(0, magnitude, 0)` turned by native Euler `(x, 0, z)`, truncated per axis.
fn turned(magnitude: i32, x: i32, z: i32) -> IVec3 {
    (Quat::from_rotation_x(Angle(x).radians())
        * Quat::from_rotation_z(Angle(z).radians())
        * Vec3::new(0.0, magnitude as f32, 0.0))
    .trunc()
    .as_ivec3()
}

/// Builds a sprite of bank `asset` with palette row `palette` at Q12 scale `scale` over `0x1000` that plays its groups once at `offset` from slot `slot`.
fn fixed(
    asset: SpriteAssetId,
    palette: u8,
    scale: f32,
    slot: usize,
    offset: Vec3,
) -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::saved(slot).unshifted(),
            palettes: SpriteChoice::Fixed(palette),
            assets: SpriteChoice::Fixed(asset),
            scale: SpriteScale::uniform(scale),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: offset },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    })
}

/// Continuity keys of the fireball shape and its glow.
const FIREBALL_KEY: u16 = 0;

/// Adds the fireball shape and glow of fireball tick `tick` for the native step `step`.
fn fireball(operations: &mut Vec<EffectOperation>, step: IVec3, tick: u32) {
    let offset = world(step * tick as i32);
    // A vertical or zero step has no basis and collapses the shape, so only the glow draws.
    if let Some(basis) = direction_basis(step.as_vec3()) {
        operations.push(EffectOperation::Mesh(MeshRecipe {
            mesh: MeshAssetId(tick as usize % 8),
            anchor: EffectAnchor::saved(ATTACKER_SLOT),
            continuity: Some(ContinuityKey(FIREBALL_KEY)),
            // Native Q12 scales (0x800, 0xc00, 0x800) are (0.5, 0.75, 0.5).
            animation: MeshAnimation::Samples(Arc::from([MeshSample {
                transform: Transform {
                    translation: offset,
                    rotation: from_native_matrix(&basis) * euler_yxz(IVec3::new(-0x400, 0, 0)),
                    scale: Vec3::new(0.5, 0.75, 0.5),
                },
                ..MeshSample::IDENTITY
            }])),
            ..MeshRecipe::DEFAULT
        }));
    }
    operations.push(EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::saved(ATTACKER_SLOT).unshifted(),
            assets: SpriteChoice::Fixed(GLOW),
            palettes: SpriteChoice::Fixed(GLOW_PALETTE),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(0),
                ticks: 1,
            },
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: offset },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        continuity: Some(ContinuityKey(FIREBALL_KEY + 1)),
        ..ParticleRecipe::DEFAULT
    }));
}

/// Builds a drifting `BAKU1` burst near the saved recipient point.
fn burst(random: &mut SmallRng) -> EffectOperation {
    let mut position = jitter(random, 600);
    let x = random.random_range(-600..600);
    let z = random.random_range(-600..600);
    let mut velocity = turned(-160, x, z);
    let path: Vec<Vec3> = (0..16)
        .map(|_| {
            let point = world(position);
            position += velocity;
            // Integer division truncates toward zero.
            velocity -= velocity / 8;
            point
        })
        .collect();
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::saved(RECIPIENT_SLOT).unshifted(),
            assets: SpriteChoice::Fixed(BURST),
            palettes: SpriteChoice::Fixed(BURST_PALETTE),
            // Native Q12 scale 0x3000 is 3.0.
            scale: SpriteScale::uniform(3.0),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            // The path's birth point is its first entry.
            position: VectorSpread::Fixed {
                value: path.first().copied().unwrap_or(Vec3::ZERO),
            },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::AnchorPath(path.into()),
        ..ParticleRecipe::DEFAULT
    })
}

/// Builds a bouncing `HAHEN` fragment on the ground near the saved recipient point.
fn fragment(random: &mut SmallRng) -> EffectOperation {
    let mut position = IVec3::new(
        random.random_range(-200..200),
        0,
        random.random_range(-200..200),
    );
    let magnitude = -250 + random.random_range(0..100) * 2 - 100;
    let x = random.random_range(0..800) - 400;
    let z = random.random_range(0..800) - 400;
    let mut velocity = turned(magnitude, x, z);
    let group = random.random_range(0..20_usize);
    let spin = random.random_range(0..4096);
    // Native Q12 scales 0x1400 and 0x2000 are 1.25 and 2.0.
    let scale = if group < 4 { 1.25 } else { 2.0 };
    let mut path = Vec::with_capacity(20);
    let mut samples = Vec::with_capacity(20);
    let mut colors = Vec::with_capacity(20);
    for age in 0..20 {
        path.push(world(position));
        samples.push(SpriteSample {
            offset: Vec2::ZERO,
            scale: Vec2::splat(scale),
            // A native roll about camera Z turns the other way about Bevy camera Z.
            roll: -Angle(spin + 0x200 * age).radians(),
            radial: RadialSample::Offset { distance: 0.0 },
        });
        let raw = if age <= 12 {
            128
        } else {
            128 - 16 * (age - 12)
        };
        let value = color::modulation(raw);
        colors.push(Vec4::new(value, value, value, 1.0));
        position += velocity;
        if position.y > 0 {
            position.y = 0;
            velocity.y = -velocity.y;
        }
        velocity.y += 20;
    }
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::saved(RECIPIENT_SLOT).ground().unshifted(),
            assets: SpriteChoice::Fixed(FRAGMENT),
            palettes: SpriteChoice::Fixed(FRAGMENT_PALETTE),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(group),
                ticks: 20,
            },
            color: SpriteColor::Track(colors.into()),
            track: Some(Arc::new(SpriteTrack {
                samples: samples.into(),
                orientation: SpriteAngle::Fixed { angle: 0.0 },
                plane: TrackPlane::Camera,
            })),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            // The path's birth point is its first entry.
            position: VectorSpread::Fixed {
                value: path.first().copied().unwrap_or(Vec3::ZERO),
            },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::AnchorPath(path.into()),
        ..ParticleRecipe::DEFAULT
    })
}
