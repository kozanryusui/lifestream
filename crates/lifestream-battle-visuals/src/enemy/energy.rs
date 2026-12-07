//! Defines ENERGY, an energy beam from the acting enemy and an impact at each recipient.
//!
//! [`Energy`] runs a branch for each result recipient, starting four ticks
//! apart. Effect `0x65` (Water Wave, Wrist Laser) plays it. Each branch start
//! clears the stage color and requests a stage fade to Q12 `0xc00` over ten
//! ticks; branch age 45 requests the fade back to zero over ten ticks.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0xfa` at the acting enemy; starts the source glow, the `HADO` beam and the `TAMA` ball from attachment selector 6. |
//! | 7..=13 | Spawns two `HAHEN1` sparks within native `[-600, 599]` of the recipient point each tick. |
//! | 10 | Starts the ground impact, the `WA` ring and twenty fragments at the recipient and plays sound `0x164` at the recipient. |
//! | 11..=32 | Spawns six `JO_A` smoke puffs on a growing ground circle each tick. |
//! | 35 | Reveals the recipient's result. |
//! | 45 | Ends the branch; the root returns after the last branch ends. |
//!
//! # Source parts
//!
//! The parts use the native direction basis `B` of the line from the
//! attacker point to the recipient point and the 3D native length `d` of the
//! line, both narrowed to sixteen bits. Each part draws ten ticks; `a` is the
//! part age.
//!
//! | Part | Placement | Q12 scale | Color |
//! | --- | --- | --- | --- |
//! | `KOU` glow | attacker point, camera facing, group `a & 1` | `0x3000 - 600a` | gray 128 through age 6, then 96, 64 and 32 |
//! | `HADO`, `HADO1` | attacker point, `B` then native Euler `(-0x400, 0, 0)` | `0x2000 - 512a` on X and Z, `trunc(trunc(d * 0x1200 / 3000) * a / 6)` on Y | mixed halfway to black (control `0x800`) |
//! | `TAMA1`, `TAMA2`, `MOTO` | `B * (0, 0, trunc(d * a / 6))` from the attacker point, turned as `HADO` | `0x2000` | unchanged |
//! | `KOU` ball | at the `TAMA` point, camera facing, group `a & 1` | `0x3000` | gray 160 |
//!
//! # Recipient parts
//!
//! The ground impact sits at the recipient's X/Z on the ground for 30 ticks:
//! `SINDOM1` and `HIKARI` turn by native yaw `64a` at Q12 scale
//! `0x1000 + 300a`, and a second `SINDOM1` turns by `-64a` at Q12 scale
//! `0x800 + 280a`. After each of its draws the camera focus moves by native
//! Y `-8` on even and `+8` on odd ages. Each tick of ages `0..=21` it spawns
//! six `JO_A` puffs at random angles on a circle of native radius `80a` at
//! native Y `-150`; they start a tick later, because the original runs their
//! pool first. They play the 8 groups at Q12 scale `0x2800` and gray 64.
//!
//! The `WA` ring sits at native Y `-300` above the recipient's X/Z for 15
//! ticks at Q12 scale `1500a`, mixed toward black by `16a / 255`.
//!
//! A fragment starts on the ground at the recipient's X/Z with the native
//! velocity `(0, m, 0)` turned by native Euler `(x, 0, z)`, where
//! `m = -350 + 2 * (random % 100)` and `x` and `z` are `random % 800 - 400`.
//! After each draw it adds its velocity, bounces at the ground with a negated
//! Y velocity, then adds 20 to the Y velocity. It holds `HAHEN1` group
//! `random % 7` at Q12 scale `0x2000`, rolls by `0x200` angle units per
//! tick, draws gray 128 through age 22 and `16 * (30 - a)` after, and ends
//! after 30 ticks.
//!
//! The `HAHEN1` sparks play their 7 groups at Q12 scale `0x2000`.
//!
//! # Allowed differences
//!
//! - Shared-buffer side effects (category: shared-buffer side effects). The
//!   original keeps one direction basis for every branch, so a later branch
//!   turns the beams of earlier branches. Lifestream gives every branch its
//!   own basis.
//! - Uninitialized values (category: uninitialized values). A fragment's
//!   first roll angle is undefined in the original. Lifestream selects a
//!   random angle.

use super::frames::continued;
use crate::direction_basis;
use crate::native::{word, world, world_float};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{euler_yxz, from_native_matrix};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorSlot, ArenaFadeRecipe, ArenaTarget, CameraOffset, CameraRecipe, EffectAnchor,
        EffectOperation, MeshAnimation, MeshAssetId, MeshRecipe, MeshSample, ParticleDistribution,
        ParticleIntegrator, ParticleRecipe, PointSelection, RadialSample, SoundRecipe, SpriteAngle,
        SpriteAssetId, SpriteChoice, SpriteColor, SpritePlayback, SpriteRecipe, SpriteSample,
        SpriteScale, SpriteTrack, TrackPlane, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::Result;
use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};
use std::{borrow::Cow, sync::Arc};

/// Declares the ENERGY beams and impacts.
pub(crate) static ENERGY: EffectScript = EffectScript {
    name: "energy",
    assets: &ASSETS,
    entries: &EffectScriptEntry::start(&Energy),
};

/// Lists the meshes and sprite banks; the bundle also loads `ELEC1` and
/// `BAKU1`, which no part draws.
///
/// Every mesh descriptor uses flags `0xb1` (additive); `MOTO` and `SINDOM1`
/// use native geometry multiplier 50, the others 25. Sprite palette rows are
/// each table's packed palette `>> 6` minus the palette origin 480. `JO_A`
/// has no texture of its own and draws from the `seffect1` page.
static ASSETS: [EffectAsset; 11] = [
    mesh(HADO.0, 25.0, "ff7/data/battle/special/energy/hado.rsd"),
    mesh(HADO1.0, 25.0, "ff7/data/battle/special/energy/hado1.rsd"),
    mesh(TAMA1.0, 25.0, "ff7/data/battle/special/energy/tama1.rsd"),
    mesh(TAMA2.0, 25.0, "ff7/data/battle/special/energy/tama2.rsd"),
    mesh(MOTO.0, 50.0, "ff7/data/battle/special/energy/moto.rsd"),
    mesh(RING.0, 25.0, "ff7/data/battle/special/energy/wa.rsd"),
    mesh(DOME.0, 50.0, "ff7/data/battle/special/energy/sindom1.rsd"),
    mesh(FLASH.0, 25.0, "ff7/data/battle/special/energy/hikari.rsd"),
    // Packed palette 0x7808 gives row 0.
    EffectAsset::Sprite(SpriteSource::new(
        KOU.0,
        "ff7/data/battle/special/energy/kou.s",
        SpriteTextures::Single("ff7/data/battle/special/energy/energy00.tex"),
        SpriteFrames::Range { start: 0, end: 2 },
        EffectBlend::Additive,
    )),
    // Packed palette 0x78c8 gives row 3.
    EffectAsset::Sprite(SpriteSource {
        palette: HAHEN_PALETTE,
        ..SpriteSource::new(
            HAHEN.0,
            "ff7/data/battle/special/energy/hahen1.s",
            SpriteTextures::Single("ff7/data/battle/special/energy/energy00.tex"),
            SpriteFrames::Range { start: 0, end: 7 },
            EffectBlend::Additive,
        )
    }),
    // Packed palette 0x79c7 gives row 7.
    EffectAsset::Sprite(SpriteSource {
        palette: SMOKE_PALETTE,
        ..SpriteSource::new(
            SMOKE.0,
            "ff7/data/battle/special/energy/jo_a.s",
            SpriteTextures::Single("ff7/data/battle/seffect1.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )
    }),
];

/// Declares an additive mesh with native geometry multiplier `scale`.
const fn mesh(asset: usize, scale: f32, descriptor: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale,
        ..MeshSource::new(asset, descriptor, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Identifies the `HADO` beam mesh.
const HADO: MeshAssetId = MeshAssetId(0);
/// Identifies the `HADO1` beam mesh.
const HADO1: MeshAssetId = MeshAssetId(1);
/// Identifies the `TAMA1` ball mesh.
const TAMA1: MeshAssetId = MeshAssetId(2);
/// Identifies the `TAMA2` ball mesh.
const TAMA2: MeshAssetId = MeshAssetId(3);
/// Identifies the `MOTO` ball mesh.
const MOTO: MeshAssetId = MeshAssetId(4);
/// Identifies the `WA` ring mesh.
const RING: MeshAssetId = MeshAssetId(5);
/// Identifies the `SINDOM1` impact mesh.
const DOME: MeshAssetId = MeshAssetId(6);
/// Identifies the `HIKARI` impact mesh.
const FLASH: MeshAssetId = MeshAssetId(7);

/// Identifies the glow bank.
const KOU: SpriteAssetId = SpriteAssetId(8);
/// Identifies the spark and fragment bank.
const HAHEN: SpriteAssetId = SpriteAssetId(9);
/// Identifies the smoke bank.
const SMOKE: SpriteAssetId = SpriteAssetId(10);

/// Selects the `HAHEN1` palette row.
const HAHEN_PALETTE: u8 = 3;
/// Selects the `JO_A` palette row.
const SMOKE_PALETTE: u8 = 7;

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);

/// Defines the branch age at which a recipient branch ends and requests the fade back.
const BRANCH_TICKS: u32 = 45;

/// Defines the source part lifetime in ticks.
const SOURCE_TICKS: i32 = 10;

/// Defines the branch age that starts the recipient parts.
const IMPACT_AGE: u32 = 10;

/// Defines the ground impact and fragment lifetime in ticks.
const IMPACT_TICKS: i32 = 30;

/// Attacker attachment selector that the beam leaves from.
const ATTACKER: usize = 6;

/// Slot of the saved attacker point.
const ATTACKER_SLOT: usize = 0;

/// Slot of the saved recipient point.
const RECIPIENT_SLOT: usize = 1;

/// Plays recipient-spaced beams, impacts and result reveals.
#[derive(Clone, Copy)]
struct Energy;

impl EffectBehavior for Energy {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            let samples = stage_fade(context.recipients);
            context.branch(None, 0).start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(samples),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Modulate,
            })?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let mut operations = Vec::new();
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
                operations.push(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(ATTACKER_SLOT),
                    anchor: EffectAnchor::source(PointSelection::Attachment(ATTACKER)),
                });
                operations.push(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(RECIPIENT_SLOT),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                });
                operations.push(EffectOperation::sound(SoundRecipe::at(
                    0xfa,
                    EffectAnchor::source(PointSelection::Attachment(0)),
                )));
                if let Some(line) = source
                    .zip(target)
                    .and_then(|(source, target)| Line::new(source, target))
                {
                    line.parts(&mut operations);
                }
            }
            if (age as i32) < SOURCE_TICKS {
                operations.push(continued(source_glow(age as i32), 0));
            }
            if (7..14).contains(&age) {
                for _ in 0..2 {
                    operations.push(spark());
                }
            }
            if age == IMPACT_AGE {
                operations.push(EffectOperation::sound(SoundRecipe::at(
                    0x164,
                    EffectAnchor::recipient(PointSelection::Attachment(0)),
                )));
                operations.extend(impact());
                for _ in 0..20 {
                    operations.push(fragment(&mut context.random));
                }
            }
            // The puffs of impact age i start on branch age IMPACT_AGE + i + 1.
            if (IMPACT_AGE + 1..IMPACT_AGE + 23).contains(&age) {
                let radius = 80 * (age - IMPACT_AGE - 1) as i32;
                for _ in 0..6 {
                    let angle = context.random.random_range(0..4096);
                    operations.push(smoke(angle, radius));
                }
            }
            if age == 35 {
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

/// Returns the stage fade weights from root age 0 for `recipients` branches.
///
/// Branch `k` requests Q12 `0xc00` on root age `4k` and zero on root age
/// `4k + 45`, each over ten ticks. A request steps the fade, held at sixteen
/// fraction bits, by a tenth of the remaining distance on each later tick.
fn stage_fade(recipients: usize) -> Vec<f32> {
    let last = 4 * recipients.saturating_sub(1) as u32 + BRANCH_TICKS + 10;
    let mut value: i64 = 0;
    let mut step: i64 = 0;
    let mut remaining = 0;
    (0..=last)
        .map(|age| {
            for branch in 0..recipients as u32 {
                let target = if age == 4 * branch {
                    Some(0xc00_i64)
                } else if age == 4 * branch + BRANCH_TICKS {
                    Some(0)
                } else {
                    None
                };
                if let Some(target) = target {
                    step = ((target << 16) - value) / 10;
                    remaining = 10;
                }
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

/// Converts a raw sprite gray to a display color; rendering doubles the raw channel and saturates at 255.
fn gray(raw: i32) -> Vec4 {
    let value = color::modulation(raw);
    Vec4::new(value, value, value, 1.0)
}

/// Holds the beam line from the attacker point to the recipient point.
struct Line {
    /// Native direction basis of the line, in Bevy world axes.
    basis: Quat,
    /// Native 3D length of the line, narrowed to sixteen bits.
    length: i32,
}

impl Line {
    /// Builds the line from Bevy world points; absent when the line is vertical or empty.
    fn new(source: Vec3, target: Vec3) -> Option<Self> {
        // Bevy world (x, y, z) converts to native (x, -y, -z) / 0.01; each difference narrows to sixteen bits.
        let narrow = |value: f32| f32::from(value.round() as i16);
        let difference = Vec3::new(
            narrow((target.x - source.x) / BATTLE_SCALE),
            narrow((source.y - target.y) / BATTLE_SCALE),
            narrow((source.z - target.z) / BATTLE_SCALE),
        );
        let basis = direction_basis(difference)?;
        Some(Self {
            basis: from_native_matrix(&basis),
            length: i32::from(difference.length() as i16),
        })
    }

    /// Adds the beam, the ball meshes and the ball glows.
    fn parts(&self, operations: &mut Vec<EffectOperation>) {
        let turn = self.basis * euler_yxz(IVec3::new(-0x400, 0, 0));
        let height = word(self.length * 0x1200 / 3000);
        let beam: Arc<[MeshSample]> = (0..SOURCE_TICKS)
            .map(|age| {
                let width = Q12(0x2000 - 512 * age).to_f32();
                MeshSample {
                    transform: Transform {
                        translation: Vec3::ZERO,
                        rotation: turn,
                        scale: Vec3::new(width, Q12(height * age / 6).to_f32(), width),
                    },
                    // Control 0x800 keeps (255 - (0x800 >> 4)) / 255 of the color.
                    display_mix: color::keep(color::inverse_level(0x800)),
                    ..MeshSample::IDENTITY
                }
            })
            .collect();
        for mesh in [HADO, HADO1] {
            operations.push(EffectOperation::Mesh(MeshRecipe {
                mesh,
                anchor: EffectAnchor::saved(ATTACKER_SLOT),
                animation: MeshAnimation::Samples(beam.clone()),
                ..MeshRecipe::DEFAULT
            }));
        }
        // Native (0, 0, z) along the basis is Bevy (0, 0, -z) at 0.01.
        let points: Vec<Vec3> = (0..SOURCE_TICKS)
            .map(|age| {
                self.basis * Vec3::new(0.0, 0.0, -((self.length * age / 6) as f32) * BATTLE_SCALE)
            })
            .collect();
        let ball: Arc<[MeshSample]> = points
            .iter()
            .map(|point| MeshSample {
                transform: Transform {
                    translation: *point,
                    rotation: turn,
                    // Native Q12 scale 0x2000 is 2.0.
                    scale: Vec3::splat(2.0),
                },
                ..MeshSample::IDENTITY
            })
            .collect();
        for mesh in [TAMA1, TAMA2, MOTO] {
            operations.push(EffectOperation::Mesh(MeshRecipe {
                mesh,
                anchor: EffectAnchor::saved(ATTACKER_SLOT),
                animation: MeshAnimation::Samples(ball.clone()),
                ..MeshRecipe::DEFAULT
            }));
        }
        let samples: Arc<[SpriteSample]> = (0..SOURCE_TICKS)
            .map(|_| SpriteSample {
                offset: Vec2::ZERO,
                // Native Q12 scale 0x3000 is 3.0.
                scale: Vec2::splat(3.0),
                roll: 0.0,
                radial: RadialSample::Offset { distance: 0.0 },
            })
            .collect();
        operations.push(EffectOperation::ParticleBurst(ParticleRecipe {
            sprite: SpriteRecipe {
                anchor: EffectAnchor::saved(ATTACKER_SLOT).unshifted(),
                assets: SpriteChoice::Fixed(KOU),
                playback: SpritePlayback::Cycle {
                    ticks: SOURCE_TICKS as u16,
                },
                color: SpriteColor::Fixed { color: gray(160) },
                track: Some(Arc::new(SpriteTrack {
                    samples,
                    orientation: SpriteAngle::Fixed { angle: 0.0 },
                    plane: TrackPlane::Camera,
                })),
                ..SpriteRecipe::DEFAULT
            },
            distribution: ParticleDistribution::Independent {
                position: VectorSpread::Fixed { value: Vec3::ZERO },
                velocity: VectorSpread::Fixed { value: Vec3::ZERO },
            },
            integrator: ParticleIntegrator::AnchorPath(points.into()),
            ..ParticleRecipe::DEFAULT
        }));
    }
}

/// Builds the source glow drawn on part age `age`.
fn source_glow(age: i32) -> EffectOperation {
    let raw = match age {
        0..7 => 128,
        _ => 128 - 32 * (age - 6),
    };
    EffectOperation::Sprite(SpriteRecipe {
        anchor: EffectAnchor::saved(ATTACKER_SLOT).unshifted(),
        assets: SpriteChoice::Fixed(KOU),
        playback: SpritePlayback::Hold {
            frame: SpriteChoice::Fixed((age & 1) as usize),
            ticks: 1,
        },
        color: SpriteColor::Fixed { color: gray(raw) },
        scale: SpriteScale::uniform(Q12(0x3000 - 600 * age).to_f32()),
        ..SpriteRecipe::DEFAULT
    })
}

/// Builds a `HAHEN1` spark within native `[-600, 599]` of the saved recipient point.
fn spark() -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::saved(RECIPIENT_SLOT).unshifted(),
            assets: SpriteChoice::Fixed(HAHEN),
            palettes: SpriteChoice::Fixed(HAHEN_PALETTE),
            // Native Q12 scale 0x2000 is 2.0.
            scale: SpriteScale::uniform(2.0),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            // Native offsets [-600, 599] per axis become world units at 0.01, with Y and Z negated.
            position: VectorSpread::BoxRange {
                min: Vec3::new(-6.0, -5.99, -5.99),
                max: Vec3::new(5.99, 6.0, 6.0),
            },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    })
}

/// Builds the ground impact meshes, the `WA` ring and the camera focus shake.
fn impact() -> Vec<EffectOperation> {
    let ground = EffectAnchor::saved(RECIPIENT_SLOT).ground();
    let turning = |step: i32, base: i32, growth: i32| -> Arc<[MeshSample]> {
        (0..IMPACT_TICKS)
            .map(|age| MeshSample {
                transform: Transform {
                    translation: Vec3::ZERO,
                    rotation: euler_yxz(IVec3::new(0, step * age, 0)),
                    scale: Vec3::splat(Q12(base + growth * age).to_f32()),
                },
                ..MeshSample::IDENTITY
            })
            .collect()
    };
    let outer = turning(64, 0x1000, 300);
    let inner = turning(-64, 0x800, 280);
    let ring: Arc<[MeshSample]> = (0..15)
        .map(|age| MeshSample {
            transform: Transform {
                // Native Y -300 is Bevy Y 3.0 above the ground.
                translation: Vec3::new(0.0, 300.0 * BATTLE_SCALE, 0.0),
                rotation: Quat::IDENTITY,
                scale: Vec3::splat(Q12(1500 * age).to_f32()),
            },
            // Control 256a keeps (255 - (256a >> 4)) / 255 of the color.
            display_mix: color::keep(color::inverse_level(256 * age)),
            ..MeshSample::IDENTITY
        })
        .collect();
    // The focus moves after the draw of impact age a, so the view shows it
    // from age a + 1. Native Y -8 is Bevy Y +0.08.
    let shake: Vec<CameraOffset> = (0..=IMPACT_TICKS)
        .map(|age| match age {
            0 => CameraOffset::ZERO,
            _ => CameraOffset {
                focus: Vec3::new(0.0, if (age - 1) % 2 == 0 { 0.08 } else { -0.08 }, 0.0),
                ..CameraOffset::ZERO
            },
        })
        .collect();
    let mut operations: Vec<EffectOperation> =
        [(DOME, outer.clone()), (FLASH, outer), (DOME, inner)]
            .into_iter()
            .map(|(mesh, samples)| {
                EffectOperation::Mesh(MeshRecipe {
                    mesh,
                    anchor: ground.clone(),
                    animation: MeshAnimation::Samples(samples),
                    ..MeshRecipe::DEFAULT
                })
            })
            .collect();
    operations.push(EffectOperation::Mesh(MeshRecipe {
        mesh: RING,
        anchor: ground,
        animation: MeshAnimation::Samples(ring),
        ..MeshRecipe::DEFAULT
    }));
    operations.push(EffectOperation::Camera(CameraRecipe {
        ticks: shake.len() as u16,
        samples: Cow::Owned(shake),
    }));
    operations
}

/// Builds a bouncing `HAHEN1` fragment from the recipient's X/Z on the ground.
fn fragment(random: &mut SmallRng) -> EffectOperation {
    let magnitude = -250 + random.random_range(0..100) * 2 - 100;
    let pitch = Angle(random.random_range(0..800) - 400).radians();
    let roll = Angle(random.random_range(0..800) - 400).radians();
    let shape = random.random_range(0..7_usize);
    let spin = random.random_range(0..4096);
    // Native Rx * Rz turns (0, m, 0); the result truncates to whole units.
    let turned = Quat::from_rotation_x(pitch)
        * Quat::from_rotation_z(roll)
        * Vec3::new(0.0, magnitude as f32, 0.0);
    let mut velocity = turned.trunc().as_ivec3();
    let mut position = IVec3::ZERO;
    let mut path = Vec::with_capacity(IMPACT_TICKS as usize);
    let mut samples = Vec::with_capacity(IMPACT_TICKS as usize);
    let mut colors = Vec::with_capacity(IMPACT_TICKS as usize);
    for age in 0..IMPACT_TICKS {
        path.push(world(position));
        samples.push(SpriteSample {
            offset: Vec2::ZERO,
            // Native Q12 scale 0x2000 is 2.0.
            scale: Vec2::splat(2.0),
            // A native roll about camera Z turns the other way about Bevy camera Z.
            roll: -Angle(spin + 0x200 * age).radians(),
            radial: RadialSample::Offset { distance: 0.0 },
        });
        let intensity = if age < 22 { 8 } else { 30 - age };
        colors.push(gray(16 * intensity));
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
            assets: SpriteChoice::Fixed(HAHEN),
            palettes: SpriteChoice::Fixed(HAHEN_PALETTE),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(shape),
                ticks: IMPACT_TICKS as u16,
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
            position: VectorSpread::Fixed { value: Vec3::ZERO },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::AnchorPath(path.into()),
        ..ParticleRecipe::DEFAULT
    })
}

/// Builds a `JO_A` puff at native angle `angle` on the ground circle of native radius `radius`.
///
/// The original runs it in the actor callback pool, so it does not hold the action.
fn smoke(angle: i32, radius: i32) -> EffectOperation {
    let (sin, cos) = Angle(angle).radians().sin_cos();
    let x = Q12::from_f32_round(cos).mul(radius);
    let z = Q12::from_f32_round(sin).mul(radius);
    EffectOperation::detached(EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::saved(RECIPIENT_SLOT).ground().unshifted(),
            assets: SpriteChoice::Fixed(SMOKE),
            palettes: SpriteChoice::Fixed(SMOKE_PALETTE),
            color: SpriteColor::Fixed { color: gray(64) },
            // Native Q12 scale 0x2800 is 2.5.
            scale: SpriteScale::uniform(2.5),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            // Native (x, -150, z) becomes Bevy (x, 150, -z) at 0.01.
            position: VectorSpread::Fixed {
                value: world_float(IVec3::new(x, -150, z)),
            },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    }))
}
