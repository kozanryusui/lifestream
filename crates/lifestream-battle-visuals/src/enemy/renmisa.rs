//! Defines RENMISA's missiles, impact meshes, smoke and debris.
//!
//! [`Renmisa`] runs a branch for each result recipient, starting four ticks
//! apart. Each branch computes two missile paths from the acting enemy's
//! attachment selector 9 to the recipient and plays the ground impact. Each
//! missile publishes a distinct visual slot so its exhaust and smoke follow its
//! own pose while both missiles are active.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Saves anchors; launches the first missile. |
//! | 5 | Launches the second missile 150 native units higher. |
//! | 0..=24 | Each missile draws its exhaust and ten exhaust sparks per tick for 20 ticks. |
//! | 6..=24 | Each missile leaves alternating smoke groups. |
//! | 20 | Plays the impact rings, camera pulse and twenty fragments. |
//! | 21..=42 | Starts six ground smoke sprites per tick on a widening ring. |
//! | 50 | Reveals the recipient's result. |
//! | 60 | Ends the branch; the root returns after the last branch ends. |
//!
//! # Missiles and debris
//!
//! [`MissileFlight`] holds a missile's integer path: `step >> 2` plus a
//! falling extra Y for six updates, then the full step with native Y `-10`.
//! Exhaust sparks are one-window-pixel dots of raw RGB `(128, 64, 32)` at the
//! exhaust point plus `random % 400 - 200` per axis, drawn for a frame. Each
//! fragment starts with a turned vertical velocity and bounces at native ground
//! Y zero before gravity. The ground smoke sprites are actor-pool children of
//! assembly ages 0..=21, so they draw from the following tick.
//!
//! # Differences
//!
//! - The game leaves a fragment's roll word uninitialized; the definition
//!   starts it at a random angle. Category: uninitialized values.
//! - Concurrent impact assemblies share the game's intensity word. Each
//!   assembly here owns its color progression. Category: shared-buffer side
//!   effects.

use super::frames::continued;
use crate::native::{native_vec, world_vec};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{angular_rate, spin_rate};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{Branch, EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorSlot, CameraOffset, CameraRecipe, EffectAnchor, EffectOperation, MeshAnimation,
        MeshAssetId, MeshRecipe, MeshSample, ParticleDistribution, ParticleIntegrator,
        ParticleRecipe, PointParticle, PointRecipe, PointSelection, PointShape, SoundRecipe,
        SpriteAngle, SpriteAssetId, SpriteChoice, SpriteColor, SpritePlayback, SpriteRecipe,
        SpriteRotation, SpriteScale, VectorSpread, VisualSlot,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, sync::Arc};

/// Declares RENMISA's assets and its two dispatch entries, which play the same timeline.
///
/// Palette rows are each table's packed palette `>> 6` minus the texture's
/// palette origin 480.
pub(crate) static RENMISA: EffectScript = EffectScript {
    name: "renmisa",
    assets: &[
        // Native descriptor multipliers precede world-unit conversion: 25 for
        // MISAIRU, WA and HIKARI, 50 for SINDOM1.
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                0,
                "ff7/data/battle/special/renmisa/misairu.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                1,
                "ff7/data/battle/special/renmisa/wa.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 50.0,
            ..MeshSource::new(
                2,
                "ff7/data/battle/special/renmisa/sindom1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                3,
                "ff7/data/battle/special/renmisa/hikari.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        // Packed palette rows 480 give row 0.
        EffectAsset::Sprite(SpriteSource {
            palette: BANKS.exhaust,
            ..SpriteSource::new(
                0,
                "ff7/data/battle/special/renmisa/hunsya.s",
                SpriteTextures::Single("ff7/data/battle/renzok00.tex"),
                SpriteFrames::Range { start: 0, end: 3 },
                EffectBlend::Additive,
            )
        }),
        // Packed palette rows 481 give row 1.
        EffectAsset::Sprite(SpriteSource {
            palette: BANKS.smoke,
            ..SpriteSource::new(
                1,
                "ff7/data/battle/special/renmisa/kemu1.s",
                SpriteTextures::Single("ff7/data/battle/renzok00.tex"),
                SpriteFrames::Range { start: 0, end: 6 },
                EffectBlend::Additive,
            )
        }),
        // Packed palette rows 483 give row 3.
        EffectAsset::Sprite(SpriteSource {
            palette: FRAGMENT_PALETTE,
            ..SpriteSource::new(
                2,
                "ff7/data/battle/special/renmisa/hahen1.s",
                SpriteTextures::Single("ff7/data/battle/renzok00.tex"),
                SpriteFrames::Range { start: 0, end: 7 },
                EffectBlend::Additive,
            )
        }),
        // Packed palette rows 487 give row 7.
        EffectAsset::Sprite(SpriteSource {
            palette: SMOKE_RING_PALETTE,
            ..SpriteSource::new(
                3,
                "ff7/data/battle/special/renmisa/jo_a.s",
                SpriteTextures::Single("ff7/data/battle/seffect1.tex"),
                SpriteFrames::Range { start: 0, end: 8 },
                EffectBlend::Additive,
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Plays recipient-spaced missile launches, impacts and result reveals.
#[derive(Clone)]
struct Renmisa {
    /// Missile paths of the started branches, keyed by recipient index, in launch order.
    flights: Vec<(usize, [MissileFlight; 2])>,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Renmisa = Renmisa {
    flights: Vec::new(),
};

/// Lists the branch ages that launch the two missiles.
const LAUNCHES: [u32; 2] = [0, 5];

/// Defines the fragment count of an impact.
const FRAGMENTS: usize = 20;

/// Defines a fragment's draw count.
const FRAGMENT_TICKS: usize = 30;

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);

/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 60;

/// Defines a missile's unit-quaternion orientation at half scale.
///
/// Native rotation `(-0x400, -0x400, 0)` composes as `Rx * Ry * Rz`, so the Y
/// turn applies first. With the `(x, -y, -z)` axis flip this is
/// `Quat::from_euler(EulerRot::XYZ, -PI / 2, PI / 2, 0)`.
const MISSILE_POSE: MeshSample = MeshSample {
    transform: Transform {
        rotation: Quat::from_xyzw(-0.5, 0.5, -0.5, 0.5),
        scale: Vec3::splat(0.5),
        ..Transform::IDENTITY
    },
    ..MeshSample::IDENTITY
};

/// Defines missile impact focus offsets in Bevy world units over 30 battle ticks.
const IMPACT_CAMERA: CameraRecipe = CameraRecipe {
    ticks: 30,
    samples: Cow::Borrowed(&[
        CameraOffset {
            focus: Vec3::new(0.0, 0.08, 0.0),
            ..CameraOffset::ZERO
        },
        CameraOffset::ZERO,
    ]),
};

/// Selects the exhaust and smoke palette rows.
const BANKS: MissileBanks = MissileBanks {
    exhaust: 0,
    smoke: 1,
};

/// Selects the HAHEN1 fragment palette row.
const FRAGMENT_PALETTE: u8 = 3;

/// Selects the JO_A ground smoke palette row.
const SMOKE_RING_PALETTE: u8 = 7;

/// Selects the palette rows of a missile's exhaust and smoke banks.
///
/// Missile definitions declare the exhaust bank as sprite bank 0 and the smoke
/// bank as bank 1.
pub(super) struct MissileBanks {
    /// Zero-based palette row bound to the exhaust bank.
    pub exhaust: u8,
    /// Zero-based palette row bound to the smoke bank.
    pub smoke: u8,
}

/// Defines the branch age that starts the impact.
const IMPACT_AGE: u32 = 20;

/// Defines the impact point on the ground below the saved recipient attachment.
const IMPACT: EffectAnchor = EffectAnchor::saved(1).ground();

impl EffectBehavior for Renmisa {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if age == 0 {
                let source = context
                    .source
                    .as_ref()
                    .and_then(|source| source.attachments.get(9).cloned().flatten());
                let target = context
                    .recipient_points
                    .get(recipient)
                    .and_then(|point| point.as_ref())
                    .map(|point| point.position);
                if let Some((source, target)) = source.zip(target) {
                    let flights = LAUNCHES.map(|delay| MissileFlight::new(source, target, delay));
                    self.flights.push((recipient, flights));
                }
            }
            let flights = self
                .flights
                .iter()
                .find(|(owner, _)| *owner == recipient)
                .map(|(_, flights)| flights.clone());
            let sparks = LAUNCHES.map(|delay| {
                if (delay..delay + 20).contains(&age) {
                    spark_offsets(context)
                } else {
                    Vec::new()
                }
            });
            let fragments = if age == IMPACT_AGE {
                (0..FRAGMENTS).map(|_| fragment(context)).collect()
            } else {
                Vec::new()
            };
            let mut branch = context.branch(Some(recipient), 0);
            if age == 0 {
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(0),
                    anchor: launcher(),
                })?;
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(1),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                })?;
            }
            if let Some(flights) = &flights {
                for (slot, ((delay, flight), sparks)) in
                    LAUNCHES.iter().zip(flights).zip(&sparks).enumerate()
                {
                    missile(&mut branch, age, &BANKS, slot, *delay, flight, sparks)?;
                }
            }
            branch.start_all(fragments)?;
            impact(&mut branch, age)?;
            if age == 50 {
                branch.start(EffectOperation::RevealRecipient)?;
            }
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}

/// Holds a missile's native path, facing and exhaust offset, computed at branch age 0.
///
/// Native positions are offsets from the acting enemy's attachment selector 9;
/// they convert to Bevy `(x, -y, -z) * 0.01`.
#[derive(Clone)]
pub(super) struct MissileFlight {
    /// Native missile positions from the source point, one per draw.
    points: Vec<Vec3>,
    /// Missile facing in Bevy world axes: native +Z turned toward the recipient's X/Z.
    facing: Quat,
    /// Native exhaust offset from the missile: `(0, 0, -100)` turned by the heading.
    exhaust: Vec3,
}

impl MissileFlight {
    /// Computes the path from Bevy world `source` toward `target` for a missile born `delay` ticks into its branch.
    ///
    /// The missile starts `30 * delay` native units above the source. The step
    /// `trunc((target - source) / 15)` uses the unraised source. During the first
    /// six updates the missile moves by `step >> 2` per axis plus an extra Y that
    /// starts at 50 and loses 5 per update; afterward it moves by the full step
    /// with native Y `-10`.
    pub(super) fn new(source: Vec3, target: Vec3, delay: u32) -> Self {
        let difference = native_vec(target - source);
        let step = (difference / 15.0).trunc();
        let heading = difference.x.atan2(difference.z);
        let mut position = Vec3::new(0.0, -30.0 * delay as f32, 0.0);
        let mut extra = 50.0;
        let mut points = Vec::with_capacity(MISSILE_TICKS);
        for update in 0..MISSILE_TICKS {
            points.push(position);
            if update < 6 {
                // An arithmetic shift by two rounds toward negative infinity.
                position += (step / 4.0).floor() + Vec3::new(0.0, extra, 0.0);
                extra -= 5.0;
            } else {
                position += step + Vec3::new(0.0, -10.0, 0.0);
            }
        }
        // Native +Z turns about Y by the heading; Bevy negates native Z.
        let direction = Vec3::new(heading.sin(), 0.0, -heading.cos());
        Self {
            points,
            facing: Quat::from_rotation_arc(Vec3::NEG_Z, direction),
            exhaust: Vec3::new(-100.0 * heading.sin(), 0.0, -100.0 * heading.cos()).floor(),
        }
    }
}

/// Defines a missile's draw count.
const MISSILE_TICKS: usize = 20;

/// Defines the point sparks drawn around the exhaust on each missile draw.
pub(super) const SPARKS: usize = 10;

/// Samples the native exhaust spark offsets of a missile draw: `random % 400 - 200` per axis.
pub(super) fn spark_offsets(context: &mut EffectContext) -> Vec<Vec3> {
    (0..SPARKS)
        .map(|_| {
            Vec3::new(
                (context.random.random_range(0..400) - 200) as f32,
                (context.random.random_range(0..400) - 200) as f32,
                (context.random.random_range(0..400) - 200) as f32,
            )
        })
        .collect()
}

/// Selects the acting enemy's attachment selector 9 without the camera-ray offset.
pub(super) fn launcher() -> EffectAnchor {
    EffectAnchor::source(PointSelection::Attachment(9)).unshifted()
}

/// Defines the continuity keys per missile slot: the exhaust and 12 smoke sprites.
const MISSILE_KEYS: u16 = 13;

/// Launches a missile from the acting enemy's attachment selector 9 along `flight`.
///
/// `age` is the recipient branch age. The missile starts `delay` ticks into the
/// branch and draws for 20 ticks. It publishes its pose to visual slot `slot`
/// for its exhaust and smoke. `sparks` holds the native exhaust spark offsets
/// of this draw from [`spark_offsets`]. The definition declares mesh 0 and the
/// sprite banks that `banks` describes.
pub(super) fn missile(
    branch: &mut Branch<'_>,
    age: u32,
    banks: &MissileBanks,
    slot: usize,
    delay: u32,
    flight: &MissileFlight,
    sparks: &[Vec3],
) -> Result<()> {
    let Some(age) = age.checked_sub(delay) else {
        return Ok(());
    };
    if age == 0 {
        branch.start(EffectOperation::sound(SoundRecipe::at(
            0x82,
            EffectAnchor::saved(0),
        )))?;
        let rotation = flight.facing * MISSILE_POSE.transform.rotation;
        let samples: Arc<[MeshSample]> = flight
            .points
            .iter()
            .map(|point| MeshSample {
                transform: Transform {
                    translation: world_vec(*point),
                    rotation,
                    scale: MISSILE_POSE.transform.scale,
                },
                ..MeshSample::IDENTITY
            })
            .collect();
        branch.start(EffectOperation::Mesh(MeshRecipe {
            anchor: launcher(),
            visual: Some(VisualSlot(slot)),
            mesh: MeshAssetId(0),
            animation: MeshAnimation::Samples(samples),
            ..MeshRecipe::DEFAULT
        }))?;
    }
    // The half-scale missile basis maps local -Y to heading-relative +Z.
    let exhaust = EffectAnchor::visual(slot, Vec3::new(0.0, -2.0, 0.0));
    if let Some(point) = flight.points.get(age as usize) {
        let mut body = branch.birth(age);
        // The exhaust and smoke draws continue their draws of the previous tick.
        body.start(continued(
            EffectOperation::Sprite(SpriteRecipe {
                anchor: exhaust,
                scale: SpriteScale::uniform(2.0),
                playback: SpritePlayback::Hold {
                    frame: SpriteChoice::Cycle(&[0, 1, 2]),
                    ticks: 1,
                },
                assets: SpriteChoice::Fixed(SpriteAssetId(0)),
                palettes: SpriteChoice::Fixed(banks.exhaust),
                ..SpriteRecipe::DEFAULT
            }),
            MISSILE_KEYS * slot as u16,
        ))?;
        // Each draw submits one-window-pixel dots of raw RGB (128, 64, 32) for a frame.
        let points: Arc<[PointParticle]> = sparks
            .iter()
            .map(|offset| PointParticle {
                position: world_vec(*point + flight.exhaust + *offset),
                velocity: Vec3::ZERO,
                colors: Arc::from([color::flat_rgb(IVec3::new(128, 64, 32))]),
            })
            .collect();
        if !points.is_empty() {
            body.start(EffectOperation::Points(PointRecipe {
                shape: PointShape::Corner(0.5),
                ..PointRecipe::new(launcher(), points)
            }))?;
        }
    }
    if (6..20).contains(&age) {
        // Smoke groups alternate between tight and wide spacing on successive ticks.
        let spacing = if (age - 6) % 2 == 0 { 0.8 } else { 1.6 };
        for index in 0..12_usize {
            branch.start(continued(
                EffectOperation::Sprite(SpriteRecipe {
                    anchor: EffectAnchor::visual(
                        slot,
                        Vec3::new(0.0, -2.0 - 2.0 * spacing * index as f32, 0.0),
                    ),
                    scale: SpriteScale::uniform(2.0),
                    playback: SpritePlayback::Hold {
                        frame: SpriteChoice::Fixed(index / 2),
                        ticks: 1,
                    },
                    assets: SpriteChoice::Fixed(SpriteAssetId(1)),
                    palettes: SpriteChoice::Fixed(banks.smoke),
                    ..SpriteRecipe::DEFAULT
                }),
                MISSILE_KEYS * slot as u16 + 1 + index as u16,
            ))?;
        }
    }
    Ok(())
}

/// Plays the ground impact below the saved recipient point at branch age 20.
///
/// `age` is the recipient branch age. Smoke rings continue through age 42.
fn impact(branch: &mut Branch<'_>, age: u32) -> Result<()> {
    if age == IMPACT_AGE {
        branch.start(EffectOperation::sound(SoundRecipe::at(
            0x176,
            EffectAnchor::saved(1),
        )))?;
        branch.start(EffectOperation::Mesh(MeshRecipe {
            anchor: IMPACT,
            mesh: MeshAssetId(1),
            animation: MeshAnimation::Tween {
                ticks: 15,
                from: MeshSample {
                    transform: Transform::from_xyz(0.0, 3.0, 0.0).with_scale(Vec3::splat(0.0)),
                    ..MeshSample::IDENTITY
                },
                to: MeshSample {
                    transform: Transform::from_xyz(0.0, 3.0, 0.0)
                        .with_scale(Vec3::splat(14.0 * Q12(1500).to_f32())),
                    display_mix: Vec4::new(0.0, 0.0, 0.0, 14.0 / 16.0),
                    ..MeshSample::IDENTITY
                },
                color_delay: 0,
            },
            ..MeshRecipe::DEFAULT
        }))?;
        branch.start(EffectOperation::Mesh(ring(2, 1.0, 300.0, 64, 0.875, 15)))?;
        // Clamp the signed Q12 color control until intensity reaches eight.
        branch.start(EffectOperation::Mesh(ring(3, 1.0, 300.0, 64, 0.75, 23)))?;
        branch.start(EffectOperation::Mesh(ring(2, 0.5, 280.0, -64, 0.875, 15)))?;
        branch.start(EffectOperation::Camera(IMPACT_CAMERA))?;
    }
    // The smoke children of assembly ages 0..=21 join the actor pool, draw from the
    // following tick and do not hold the action.
    if (IMPACT_AGE + 1..IMPACT_AGE + 23).contains(&age) {
        // Ring radius grows by the body index, so each tick starts a wider ring.
        branch
            .birth(age - IMPACT_AGE - 1)
            .start(EffectOperation::detached(EffectOperation::ParticleBurst(
                ParticleRecipe {
                    sprite: SpriteRecipe {
                        anchor: IMPACT,
                        scale: SpriteScale::uniform(2.5),
                        color: SpriteColor::gray(128.0 / 255.0),
                        assets: SpriteChoice::Fixed(SpriteAssetId(3)),
                        palettes: SpriteChoice::Fixed(SMOKE_RING_PALETTE),
                        ..SpriteRecipe::DEFAULT
                    },
                    count: 6,
                    distribution: ParticleDistribution::Independent {
                        position: VectorSpread::HorizontalRing {
                            radius: 0.0,
                            step: 0.8,
                            height: 1.5,
                        },
                        velocity: VectorSpread::Fixed { value: Vec3::ZERO },
                    },
                    ..ParticleRecipe::DEFAULT
                },
            )))?;
    }
    Ok(())
}

/// Returns a fragment's native start velocity `trunc(Rx(x) * Rz(z) * (0, m, 0))`.
///
/// The magnitude is `m = -250 + 2 * (random % 100) - 100` and the angles are
/// `random % 800 - 400` in `0x1000` units per turn.
pub(super) fn fragment_velocity(context: &mut EffectContext) -> Vec3 {
    let magnitude = -250 + 2 * context.random.random_range(0..100) - 100;
    let x = Angle(context.random.random_range(0..800) - 400).radians();
    let z = Angle(context.random.random_range(0..800) - 400).radians();
    (Mat3::from_rotation_x(x) * Mat3::from_rotation_z(z) * Vec3::new(0.0, magnitude as f32, 0.0))
        .trunc()
}

/// Builds a fragment that bursts from the ground below the saved recipient point.
///
/// The native velocity comes from [`fragment_velocity`]. After each draw the fragment moves, reflects a positive native Y to zero
/// with a negated Y velocity, then gains 20 native units of Y velocity. It
/// holds the random group `random % 7` for 30 draws.
fn fragment(context: &mut EffectContext) -> EffectOperation {
    let mut velocity = fragment_velocity(context);
    let group = context.random.random_range(0..7);
    let mut position = Vec3::ZERO;
    let mut path = Vec::with_capacity(FRAGMENT_TICKS);
    for _ in 0..FRAGMENT_TICKS {
        path.push(world_vec(position));
        position += velocity;
        if position.y > 0.0 {
            position.y = 0.0;
            velocity.y = -velocity.y;
        }
        velocity.y += 20.0;
    }
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: IMPACT,
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(group),
                ticks: FRAGMENT_TICKS as u16,
            },
            scale: SpriteScale::uniform(2.0),
            rotation: SpriteRotation {
                phase: SpriteAngle::Random,
                // Native view Y reverses, so roll +0x200 becomes negative camera-local Z.
                speed: -angular_rate(0x200 as f32),
            },
            // Native RGB (intensity * 16) holds 128 through age 21, then 30 - age falls to 16.
            color: SpriteColor::Fade {
                from: Vec4::ONE,
                to: Vec3::splat(color::modulation(16)).extend(1.0),
                start: 22,
                end: 29,
            },
            assets: SpriteChoice::Fixed(SpriteAssetId(2)),
            palettes: SpriteChoice::Fixed(FRAGMENT_PALETTE),
            ..SpriteRecipe::DEFAULT
        },
        count: 1,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: Vec3::ZERO },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::Path(path.into()),
        ..ParticleRecipe::DEFAULT
    })
}

/// Defines a spinning ground ring that grows over 30 ticks and darkens after a delay.
///
/// `scale` is the birth scale; `growth` is the native Q12 scale added per tick,
/// so the final scale is `scale + 29 * growth / 4096`. `spin` is the native
/// rate about native Y in angle units per tick. `darken` is the final black weight in `0..=1`, reached
/// after `delay` ticks of constant color.
fn ring(mesh: usize, scale: f32, growth: f32, spin: i32, darken: f32, delay: u16) -> MeshRecipe {
    MeshRecipe {
        anchor: IMPACT,
        spin: spin_rate(IVec3::new(0, spin, 0)),
        mesh: MeshAssetId(mesh),
        animation: MeshAnimation::Tween {
            ticks: 30,
            from: MeshSample::scaled(scale),
            to: MeshSample {
                display_mix: Vec4::new(0.0, 0.0, 0.0, darken),
                ..MeshSample::scaled(scale + 29.0 * growth / 4096.0)
            },
            color_delay: delay,
        },
        ..MeshRecipe::DEFAULT
    }
}
