//! Defines KAEN's fireball and GAS's gas cloud from the acting enemy to each recipient.
//!
//! Flame, Fireball, Turk Light, Fire Veil and many other enemy attacks play
//! [`KAEN`](crate::enemy::kaen::KAEN). Cold, St.Elmos Fire and Diamond Fire play
//! [`GAS`](crate::enemy::kaen::GAS) (enemy effect `0x6c`). [`Kaen`] runs a branch for each result
//! recipient, starting four ticks apart. Each branch saves the source and recipient points, flies a
//! flickering mesh toward the recipient and bursts sparks and puffs there.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Saves anchors; plays sound `0x163` and the `HASSYA1` launch flash at the source. |
//! | 0..=7 | Draws a `SOTO` mesh and the `HIKARI1` glow an eighth further toward the recipient each tick. |
//! | 8 | Bursts the end sprite at the mesh's end point, the bouncing `HAHEN` fragments and sound `0xfa`. |
//! | 12..=18 | Spawns a burst sprite near the recipient each tick. |
//! | 15 | Reveals the recipient's result. |
//! | 30 (KAEN), 45 (GAS) | Ends the branch; the root returns after the last branch ends. |
//!
//! | Tree | Mesh Q12 scale X/Y/Z | End sprite | Burst sprite | Fragments |
//! | --- | --- | --- | --- | --- |
//! | KAEN | `0x800, 0xc00, 0x800` | `HIT1` | `JO_C02` | 8 |
//! | GAS | `0x800, 0x1200, 0x800` | `JO_C05` | `BAKU1` | 12 |
//!
//! The `SOTO` meshes of both trees do not set a packed color. Their control
//! `128` keeps all source colors, so the packed color has no effect on them.
//!
//! The source flame mesh cycles through eight shapes, one per tick. The flight
//! starts at the acting enemy's attachment selector 8 and adds the native step
//! `trunc((target - source) / 8)` per axis after each draw, so the hit flash on
//! age 8 can stop short of the saved recipient point. The flame's native
//! rotation is the direction basis of that step (local +Z on the step, local X
//! horizontal) times Euler X `-0x400`; a vertical step collapses the mesh, so
//! only the glow draws then.

use super::frames::continued;
use crate::native::{acceleration, native_vec, world_vec};
use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{angular_rate, euler_yxz, from_native_matrix};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{Branch, EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorSlot, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe, FrameSlot,
        MeshAnimation, MeshAssetId, MeshRecipe, MeshSample, ParticleDistribution, ParticleRecipe,
        ParticleResponse, PointSelection, SoundRecipe, SpriteAngle, SpriteAssetId, SpriteChoice,
        SpriteColor, SpritePlayback, SpriteRecipe, SpriteRotation, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_battle::authoring::{color, BATTLE_RATE};
use lifestream_fixed::Angle;

use crate::direction_basis;

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::sync::Arc;

/// Declares a flame mesh with the native descriptor multiplier 25.
const fn flame(asset: usize, descriptor: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        // Native descriptor multiplier 25 precedes world-unit conversion.
        scale: 25.0,
        ..MeshSource::new(asset, descriptor, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Declares KAEN's flame meshes, sprite banks and its dispatch entry.
pub(crate) static KAEN: EffectScript = EffectScript {
    name: "kaen",
    assets: &[
        flame(0, "ff7/data/battle/special/kaen/soto1.rsd"),
        flame(1, "ff7/data/battle/special/kaen/soto2.rsd"),
        flame(2, "ff7/data/battle/special/kaen/soto3.rsd"),
        flame(3, "ff7/data/battle/special/kaen/soto4.rsd"),
        flame(4, "ff7/data/battle/special/kaen/soto5.rsd"),
        flame(5, "ff7/data/battle/special/kaen/soto6.rsd"),
        flame(6, "ff7/data/battle/special/kaen/soto7.rsd"),
        flame(7, "ff7/data/battle/special/kaen/soto8.rsd"),
        sprite(&GLOW, "ff7/data/battle/special/kaen/hikari1.s", 1),
        sprite(&HIT, "ff7/data/battle/special/kaen/hit1.s", 8),
        sprite(&BURST, "ff7/data/battle/special/kaen/jo_c02.s", 8),
        sprite(&LAUNCH, "ff7/data/battle/special/kaen/hassya1.s", 8),
        sprite(&SPARK, "ff7/data/battle/special/kaen/hahen.s", 20),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Declares GAS's gas meshes, sprite banks and its dispatch entry.
pub(crate) static GAS: EffectScript = EffectScript {
    name: "gas",
    assets: &[
        flame(0, "ff7/data/battle/special/gas/soto1.rsd"),
        flame(1, "ff7/data/battle/special/gas/soto2.rsd"),
        flame(2, "ff7/data/battle/special/gas/soto3.rsd"),
        flame(3, "ff7/data/battle/special/gas/soto4.rsd"),
        flame(4, "ff7/data/battle/special/gas/soto5.rsd"),
        flame(5, "ff7/data/battle/special/gas/soto6.rsd"),
        flame(6, "ff7/data/battle/special/gas/soto7.rsd"),
        flame(7, "ff7/data/battle/special/gas/soto8.rsd"),
        sprite(&GAS_GLOW, "ff7/data/battle/special/gas/hikari1.s", 1),
        sprite(&GAS_END, "ff7/data/battle/special/gas/jo_c05.s", 8),
        sprite(&GAS_BURST, "ff7/data/battle/special/gas/baku1.s", 16),
        sprite(&GAS_LAUNCH, "ff7/data/battle/special/gas/hassya1.s", 8),
        sprite(&GAS_SPARK, "ff7/data/battle/special/gas/hahen.s", 20),
    ],
    entries: &EffectScriptEntry::start(&GAS_TEMPLATE),
};

/// Binds a sprite bank to its texture and palette row.
struct Bank {
    /// Script-local bank identity.
    asset: SpriteAssetId,
    /// VFS texture path of the table's source page.
    texture: &'static str,
    /// Zero-based palette row: the table's packed palette `>> 6` minus the texture's palette origin 480.
    palette: u8,
}

/// Selects the flight glow bank; packed palette rows 482 give row 2.
const GLOW: Bank = Bank {
    asset: SpriteAssetId(0),
    texture: KAEN_TEXTURE,
    palette: 2,
};
/// Selects the end-of-flight hit flash bank; rows 483 give row 3.
const HIT: Bank = Bank {
    asset: SpriteAssetId(1),
    texture: KAEN_TEXTURE,
    palette: 3,
};
/// Selects the flame burst bank near the recipient; rows 503 give row 23.
///
/// The burst table has no texture of its own and draws from the hitmark page.
const BURST: Bank = Bank {
    asset: SpriteAssetId(2),
    texture: "ff7/data/battle/seffect3.tex",
    palette: 23,
};
/// Selects the launch flash bank at the source; rows 485 give row 5.
const LAUNCH: Bank = Bank {
    asset: SpriteAssetId(3),
    texture: KAEN_TEXTURE,
    palette: 5,
};
/// Selects the bouncing spark bank; rows 481 give row 1.
const SPARK: Bank = Bank {
    asset: SpriteAssetId(4),
    texture: KAEN_TEXTURE,
    palette: 1,
};

/// Defines the VFS path of KAEN's sprite texture.
const KAEN_TEXTURE: &str = "ff7/data/battle/special/kaen/kaen202.tex";

/// Selects GAS's flight glow bank; packed palette rows 482 give row 2.
const GAS_GLOW: Bank = Bank {
    asset: SpriteAssetId(0),
    texture: GAS_TEXTURE,
    palette: 2,
};
/// Selects GAS's end-of-flight `JO_C05` puff bank; rows 499 give row 19.
///
/// The puff table has no texture of its own and draws from the hitmark page.
const GAS_END: Bank = Bank {
    asset: SpriteAssetId(1),
    texture: "ff7/data/battle/seffect3.tex",
    palette: 19,
};
/// Selects GAS's `BAKU1` burst bank near the recipient; rows 484 give row 4.
const GAS_BURST: Bank = Bank {
    asset: SpriteAssetId(2),
    texture: "ff7/data/battle/gas03.tex",
    palette: 4,
};
/// Selects GAS's launch flash bank at the source; rows 485 give row 5.
const GAS_LAUNCH: Bank = Bank {
    asset: SpriteAssetId(3),
    texture: GAS_TEXTURE,
    palette: 5,
};
/// Selects GAS's bouncing fragment bank; rows 481 give row 1.
const GAS_SPARK: Bank = Bank {
    asset: SpriteAssetId(4),
    texture: GAS_TEXTURE,
    palette: 1,
};

/// Defines the VFS path of GAS's main sprite texture.
const GAS_TEXTURE: &str = "ff7/data/battle/gas02.tex";

/// Holds the values in which KAEN and GAS differ.
struct Variant {
    /// Glow bank drawn with the flight mesh.
    glow: &'static Bank,
    /// Sprite bank born at the flight's end point.
    end: &'static Bank,
    /// Sprite bank born near the recipient on branch ages 12..=18.
    burst: &'static Bank,
    /// Launch flash bank at the source.
    launch: &'static Bank,
    /// Bouncing fragment bank.
    spark: &'static Bank,
    /// Flight mesh scale per mesh-local axis: the native Q12 scale divided by `0x1000`.
    mesh_scale: Vec3,
    /// Number of bouncing fragments born at the end of the flight.
    sparks: usize,
    /// Branch age at which a recipient branch ends, in battle frames.
    branch_ticks: u32,
}

/// Defines KAEN's values: Q12 mesh scale `(0x800, 0xc00, 0x800)`, eight fragments and 30 frames.
static KAEN_VARIANT: Variant = Variant {
    glow: &GLOW,
    end: &HIT,
    burst: &BURST,
    launch: &LAUNCH,
    spark: &SPARK,
    mesh_scale: Vec3::new(0.5, 0.75, 0.5),
    sparks: 8,
    branch_ticks: 30,
};

/// Defines GAS's values: Q12 mesh scale `(0x800, 0x1200, 0x800)`, twelve fragments and 45 frames.
static GAS_VARIANT: Variant = Variant {
    glow: &GAS_GLOW,
    end: &GAS_END,
    burst: &GAS_BURST,
    launch: &GAS_LAUNCH,
    spark: &GAS_SPARK,
    mesh_scale: Vec3::new(0.5, 1.125, 0.5),
    sparks: 12,
    branch_ticks: 45,
};

/// Declares a sprite table displaying its first `groups` groups in order.
const fn sprite(bank: &Bank, table: &'static str, groups: usize) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource {
        palette: bank.palette,
        ..SpriteSource::new(
            bank.asset.0,
            table,
            SpriteTextures::Single(bank.texture),
            SpriteFrames::Range {
                start: 0,
                end: groups,
            },
            EffectBlend::Additive,
        )
    })
}

/// Plays recipient-spaced fireballs, impact bursts and result reveals.
#[derive(Clone)]
struct Kaen {
    /// Values of the played tree.
    variant: &'static Variant,
    /// Native flight step per tick of each started branch, keyed by recipient index.
    steps: Vec<(usize, Vec3)>,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Kaen = Kaen {
    variant: &KAEN_VARIANT,
    steps: Vec::new(),
};

/// Supplies GAS's empty invocation state cloned at each start.
static GAS_TEMPLATE: Kaen = Kaen {
    variant: &GAS_VARIANT,
    steps: Vec::new(),
};

/// Identifies the world-aligned frame at the flight's start point.
const FLIGHT: usize = 0;

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);

/// Defines the number of flight steps between the source and the recipient.
const STEPS: u32 = 8;

/// Returns the flame mesh pose for the native flight step `step`.
///
/// The native rotation is the direction basis of `step` times Euler X
/// `-0x400`, which turns the stretched local Y axis onto the flight direction.
/// `scale` is the variant's mesh scale. Returns `None` for a zero or vertical
/// step.
fn flame_pose(step: &Vec3, scale: Vec3) -> Option<MeshSample> {
    let basis = direction_basis(*step)?;
    Some(MeshSample {
        transform: Transform {
            rotation: from_native_matrix(&basis) * euler_yxz(IVec3::new(-0x400, 0, 0)),
            scale,
            ..Transform::IDENTITY
        },
        ..MeshSample::IDENTITY
    })
}

impl EffectBehavior for Kaen {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let variant = self.variant;
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            // Draw spark selectors before the branch borrows the context.
            let selectors: Vec<usize> = if age == STEPS {
                (0..variant.sparks)
                    .map(|_| context.random.random_range(0..20))
                    .collect()
            } else {
                Vec::new()
            };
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
                if let Some((source, target)) = source.zip(target) {
                    // Division truncates per axis.
                    let difference = native_vec(target - source);
                    self.steps
                        .push((recipient, (difference / STEPS as f32).trunc()));
                }
            }
            let step = self
                .steps
                .iter()
                .find(|(owner, _)| *owner == recipient)
                .map(|(_, step)| *step)
                .unwrap_or(Vec3::ZERO);
            let mut branch = context.branch(Some(recipient), 0);
            if age == 0 {
                // A Z heading gives the frame world axes at the flight's start point.
                branch.start(EffectOperation::CaptureFrame(FrameRecipe {
                    slot: FrameSlot(FLIGHT),
                    origin: EffectAnchor::source(PointSelection::Attachment(8)).unshifted(),
                    axes: Vec3::ONE,
                    heading: FrameHeading::Direction(Vec3::Z),
                    offset: Vec3::ZERO,
                    reach: None,
                    floor: false,
                }))?;
                // The source uses the actor's attacker selector and the recipient its target selector.
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(0),
                    anchor: EffectAnchor::source(PointSelection::Attachment(8)),
                })?;
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(1),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                })?;
                branch.start(EffectOperation::sound(SoundRecipe::at(
                    0x163,
                    EffectAnchor::saved(0),
                )))?;
                // Native Q12 scale 0x2000 is 2.0.
                branch.start(EffectOperation::Sprite(SpriteRecipe {
                    anchor: EffectAnchor::saved(0).unshifted(),
                    scale: SpriteScale::uniform(2.0),
                    assets: SpriteChoice::Fixed(variant.launch.asset),
                    palettes: SpriteChoice::Fixed(variant.launch.palette),
                    ..SpriteRecipe::DEFAULT
                }))?;
            }
            if age < STEPS {
                flight(
                    &mut branch,
                    along(&step, age),
                    flame_pose(&step, variant.mesh_scale),
                    variant.glow,
                    age,
                )?;
            }
            if age == STEPS {
                impact(&mut branch, along(&step, STEPS), variant, &selectors)?;
            }
            if (12..19).contains(&age) {
                // Native jitter [-600, 599] per axis becomes about +/-6 world units at 0.01.
                // Native Q12 scale 0x3000 is 3.0. The bursts run in the actor callback
                // pool and do not hold the action.
                branch.start(EffectOperation::detached(EffectOperation::ParticleBurst(
                    jittered(EffectAnchor::saved(1), variant.burst, 3.0, 6.0),
                )))?;
            }
            if age == 15 {
                branch.start(EffectOperation::RevealRecipient)?;
            }
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, variant.branch_ticks)?,
        ))
    }
}

/// Returns the flight point after `age` native steps in the world-aligned flight frame.
fn along(step: &Vec3, age: u32) -> EffectAnchor {
    let offset = world_vec(*step * age as f32);
    EffectAnchor::frame(FLIGHT, offset).unshifted()
}

/// Draws the flame mesh with pose `pose` and the `glow` sprite at the flight point `anchor` of flight step `age` in `0..8`.
///
/// The mesh shape follows `age`; both visuals last a tick and continue their
/// draws of the previous flight step. A missing pose draws the glow only.
fn flight(
    branch: &mut Branch<'_>,
    anchor: EffectAnchor,
    pose: Option<MeshSample>,
    glow: &Bank,
    age: u32,
) -> Result<()> {
    if let Some(pose) = pose {
        branch.start(continued(
            EffectOperation::Mesh(MeshRecipe {
                anchor: anchor.clone(),
                mesh: MeshAssetId(age as usize),
                animation: MeshAnimation::Samples(Arc::from([pose])),
                ..MeshRecipe::DEFAULT
            }),
            0,
        ))?;
    }
    branch.start(continued(
        EffectOperation::Sprite(SpriteRecipe {
            anchor: anchor.unshifted(),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(0),
                ticks: 1,
            },
            assets: SpriteChoice::Fixed(glow.asset),
            palettes: SpriteChoice::Fixed(glow.palette),
            ..SpriteRecipe::DEFAULT
        }),
        1,
    ))
}

/// Plays the variant's end sprite at the flight's end point `end`, the impact sound and the ground sparks.
///
/// `selectors` holds a frame selector in `0..20` for each spark.
fn impact(
    branch: &mut Branch<'_>,
    end: EffectAnchor,
    variant: &Variant,
    selectors: &[usize],
) -> Result<()> {
    branch.start(EffectOperation::sound(SoundRecipe::at(
        0xfa,
        EffectAnchor::saved(1),
    )))?;
    // Native jitter [-400, 399] per axis becomes about +/-4 world units; Q12 scale 0x3000 is 3.0.
    branch.start(EffectOperation::ParticleBurst(jittered(
        end,
        variant.end,
        3.0,
        4.0,
    )))?;
    for &selector in selectors {
        // Selectors 0..=3 use Q12 scale 0x1400 (1.25); larger selectors use 0x2000 (2.0).
        let scale = if selector <= 3 { 1.25 } else { 2.0 };
        branch.start(EffectOperation::ParticleBurst(ParticleRecipe {
            sprite: SpriteRecipe {
                anchor: EffectAnchor::saved(1).ground().unshifted(),
                playback: SpritePlayback::Hold {
                    frame: SpriteChoice::Fixed(selector),
                    ticks: 20,
                },
                scale: SpriteScale::uniform(scale),
                rotation: SpriteRotation {
                    phase: SpriteAngle::Random,
                    // Native roll +0x200 per tick; view Y reverses, so it turns negative.
                    speed: -angular_rate(0x200 as f32),
                },
                // Native intensity 128 holds through age 12, then falls by 16 per tick to 16 at age 19.
                color: SpriteColor::Fade {
                    from: Vec4::ONE,
                    to: Vec3::splat(color::modulation(16)).extend(1.0),
                    start: 12,
                    end: 19,
                },
                assets: SpriteChoice::Fixed(variant.spark.asset),
                palettes: SpriteChoice::Fixed(variant.spark.palette),
                ..SpriteRecipe::DEFAULT
            },
            count: 1,
            distribution: ParticleDistribution::Independent {
                // Native X/Z offsets [-200, 199] become +/-2 world units at ground height.
                position: VectorSpread::BoxRange {
                    min: Vec3::new(-2.0, 0.0, -1.99),
                    max: Vec3::new(1.99, 0.0, 2.0),
                },
                velocity: VectorSpread::TiltedAxis {
                    axis: Dir3::Y,
                    // Native magnitudes 152..350 per tick.
                    magnitude: Vec2::new(152.0, 350.0) * BATTLE_SCALE * BATTLE_RATE,
                    spread: Vec3::new(
                        400.0 * Angle::RADIANS_PER_UNIT,
                        0.0,
                        400.0 * Angle::RADIANS_PER_UNIT,
                    ),
                },
            },
            // Native gravity 0x14 per tick squared points down.
            acceleration: acceleration(IVec3::new(0, 0x14, 0)),
            response: ParticleResponse::Plane {
                height: 0.0,
                restitution: 1.0,
            },
            ..ParticleRecipe::DEFAULT
        }))?;
    }
    Ok(())
}

/// Builds a sprite of `bank` at `anchor` with an independent per-axis offset.
///
/// `scale` is the dimensionless sprite scale; `jitter` is the offset half-width
/// in Bevy world units. The sprite plays its bank once.
fn jittered(anchor: EffectAnchor, bank: &Bank, scale: f32, jitter: f32) -> ParticleRecipe {
    ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: anchor.unshifted(),
            scale: SpriteScale::uniform(scale),
            assets: SpriteChoice::Fixed(bank.asset),
            palettes: SpriteChoice::Fixed(bank.palette),
            ..SpriteRecipe::DEFAULT
        },
        count: 1,
        distribution: ParticleDistribution::Independent {
            // Native offsets [-n, n - 1] per axis negate Y and Z in Bevy axes.
            position: VectorSpread::BoxRange {
                min: Vec3::new(-jitter, 0.01 - jitter, 0.01 - jitter),
                max: Vec3::new(jitter - 0.01, jitter, jitter),
            },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    }
}
