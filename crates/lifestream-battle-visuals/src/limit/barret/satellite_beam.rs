//! Defines Satellite Beam's lock-on markers, sky beams and ground impacts.
//!
//! [`SatelliteBeam`] runs a single timeline for the whole recipient group. The
//! lock-on stage marks the recipients one after another in recipient order. The
//! strike stage drops six beams five frames apart: the first beams hit the
//! recipients, the remaining beams hit random points near the recipients' center.
//! Eleven smaller beams fall on random points in between.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 18 | Plays sound `0x246`. |
//! | 18 + 5k | Saves recipient k's point (k in ascending identity order) and starts the crosshair, which slides from the camera-local point `(0, 0, 5000)` to it over five frames. |
//! | 23 + 5k | Starts the `SITE` brackets and the `LOCK_ON` marks on recipient k. |
//! | 90 + 3j, j < 11 | Drops a background `SBEAM` with an `NEKKOU` glow at a random point. |
//! | 90 + 5i, i < 6 | Drops strike beam i on the recipient at enemy slot `4 + i`, or on a random point. |
//! | 91 + 5i | Starts the `CSBOMBER`, `S_BEAM` and `IMPULSE1` blast, the rising `IMPULSE2` wave, 15 tumbling `ROCKS` and the `NEKKOU` glow, and reveals that recipient. |
//! | 129 | Ends the effect after the last births. |
//!
//! Lock-on markers end when their start age minus 18 plus their own age exceeds 64.
//!
//! # Coordinate space
//!
//! The markers use logical pixels of the 320x240 viewport. They sit at the
//! forward view depth of native 8 * 512 = 4096 units (40.96 world units), where
//! a pixel spans 8 native units or 0.08 world units, as in the original.
//!
//! # Differences from the original
//!
//! - The crosshair's start point uses the battle camera's eye and focus of its
//!   birth tick; the original uses the composed battle view, which also holds
//!   effect camera offsets.

use super::charged_shot::native_path;
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};

use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, QuadSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{Branch, EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorSlot, BasisFrame, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe,
        FrameSlot, MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample,
        ParticleIntegrator, ParticleRecipe, PointSelection, RadialSample, SoundRecipe, SpanAxis,
        SpanRecipe, SpanRoll, SpriteAngle, SpriteAssetId, SpriteBasis, SpriteChoice, SpriteColor,
        SpriteOrientation, SpritePlayback, SpriteRecipe, SpriteSample, SpriteScale, SpriteTrack,
        TrackPlane, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_render::model::ModelDepth;

use crate::sprite_euler;

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::{collections::BTreeMap, sync::Arc};

const LOCK_ON_SOUND: u16 = 0x246;

/// Declares the marker, beam and blast meshes, the sprite banks and the dispatch entry.
pub(crate) static SATELLITE_BEAM: EffectScript = EffectScript {
    name: "satellite_beam",
    assets: &[
        // Every native descriptor multiplier is 100 and precedes world-unit conversion.
        EffectAsset::Mesh(MeshSource {
            scale: 100.0,
            // The descriptor draws the mesh opaque.
            depth: ModelDepth::Overlay,
            cull: false,
            ..MeshSource::new(
                0,
                "ff7/data/battle/site.rsd",
                MeshBlend::Fixed(EffectBlend::Opaque),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 100.0,
            ..MeshSource::new(
                1,
                "ff7/data/battle/sbeam.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 100.0,
            ..MeshSource::new(
                2,
                "ff7/data/battle/impulse1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 100.0,
            ..MeshSource::new(
                3,
                "ff7/data/battle/impulse2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 100.0,
            ..MeshSource::new(
                4,
                "ff7/data/battle/s_beam.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 100.0,
            ..MeshSource::new(
                5,
                "ff7/data/battle/csbomber.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 100.0,
            ..MeshSource::new(
                6,
                "ff7/data/battle/nekkou.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        // A white unit quad draws the one-pixel crosshair lines.
        EffectAsset::Quad(QuadSource {
            asset: MeshAssetId(7),
            size: Vec2::ONE,
            uv: Rect {
                min: Vec2::ZERO,
                max: Vec2::ONE,
            },
            cells: UVec2::ONE,
            wave: None,
            blend: EffectBlend::Opaque,
            depth: ModelDepth::Overlay,
        }),
        EffectAsset::Sprite(SpriteSource::new(
            0,
            "ff7/data/battle/lock_on.s",
            SpriteTextures::Single("ff7/data/battle/s_beam00.tex"),
            SpriteFrames::Range { start: 0, end: 2 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            1,
            "ff7/data/battle/rocks.s",
            SpriteTextures::Single("ff7/data/battle/s_beam00.tex"),
            SpriteFrames::Indices(&[0]),
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&SATELLITE_BEAM_START),
};

/// Supplies the state cloned at each Satellite Beam invocation.
static SATELLITE_BEAM_START: SatelliteBeam = SatelliteBeam {
    marks: BTreeMap::new(),
};

/// Marks the recipients, drops the beams and reveals each recipient at its strike.
#[derive(Clone)]
struct SatelliteBeam {
    /// Invocation-owned `LOCK_ON` birth offsets in logical pixels, keyed by recipient index.
    marks: BTreeMap<usize, Vec2>,
}

/// Defines the age that plays the sound and starts the lock-on stage.
const LOCK_AGE: u32 = 18;

/// Defines the lock-on stage clock limit: markers end when stage age exceeds 64.
const LOCK_LIMIT: u32 = 64;

/// Defines the age that starts the strike stage.
const STRIKE_AGE: u32 = 90;

/// Defines the number of strike beams.
const STRIKES: u32 = 6;

/// Defines the number of background beams.
const BACKGROUND: u32 = 11;

/// Defines the age that ends the effect after the last rising wave birth: `90 + 25 + 1 + 12 + 1`.
const RETURN_AGE: u32 = 129;

/// Defines the marker view depth: native 8 * 512 = 4096 units are 40.96 world units.
const MARKER_DEPTH: f32 = 4096.0 * BATTLE_SCALE;

/// Converts a logical pixel at [`MARKER_DEPTH`] to world units: 8 native units per pixel.
const PIXEL: f32 = 8.0 * BATTLE_SCALE;

/// Defines the sky beam's mesh-local length from its base to its top, in world units.
///
/// `SBEAM` spans native Y `-275.2` up to its base; the descriptor multiplier 100
/// and the battle scale give `275.2` world units.
const BEAM_LENGTH: f32 = 275.2;

/// Identifies the recipient branch's saved crosshair start, the camera-local point `(0, 0, 5000)`.
const CROSS_START: usize = 0;

/// Identifies the recipient branch's saved point that the markers use.
const CROSS_TARGET: usize = 1;

/// Lists the crosshair's covered start-to-target fractions on ages 0 through 4.
///
/// Age `k` covers `1 - (1 - 1/5)(1 - 2/5)...(1 - k/5)`.
const SLIDE: [f32; 5] = [0.0, 0.2, 0.52, 0.808, 0.9616];

/// Returns the recipient that strike `strike` hits: the recipient at formation slot `4 + strike`.
///
/// The original walks enemy slots 4 through 9 in ascending order; a slot without
/// a selected recipient gets a random point.
fn struck(context: &EffectContext, strike: usize) -> Option<usize> {
    context.recipient_points.iter().position(|point| {
        point
            .as_ref()
            .is_some_and(|point| usize::from(point.identity) == 4 + strike)
    })
}

/// Returns the first occurrence of each recipient actor in ascending identity order.
pub(super) fn by_identity(context: &EffectContext) -> Vec<usize> {
    let mut actors: Vec<(u16, usize)> = Vec::new();
    for (recipient, point) in context.recipient_points.iter().enumerate() {
        if let Some(point) = point {
            if actors
                .iter()
                .all(|(identity, _)| *identity != point.identity)
            {
                actors.push((point.identity, recipient));
            }
        }
    }
    actors.sort_by_key(|(identity, _)| *identity);
    actors.into_iter().map(|(_, recipient)| recipient).collect()
}

/// Identifies the frame slot of strike beam i as `STRIKE_FRAME + i`.
const STRIKE_FRAME: usize = 100;

/// Identifies the frame slot of background beam j as `BACKGROUND_FRAME + j`.
const BACKGROUND_FRAME: usize = 200;

impl EffectBehavior for SatelliteBeam {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == LOCK_AGE {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe::center(LOCK_ON_SOUND)))?;
        }
        if let Some(stage) = age
            .checked_sub(LOCK_AGE)
            .filter(|stage| *stage <= LOCK_LIMIT)
        {
            // The recipients are marked in ascending identity order.
            let order = by_identity(context);
            for (rank, recipient) in order.into_iter().enumerate() {
                // Recipient k is marked at stage age 5k; its markers start five frames later.
                let Some(start) = u32::try_from(rank).ok().and_then(|k| k.checked_mul(5)) else {
                    continue;
                };
                if let Some(local) = stage.checked_sub(start) {
                    crosshair(&mut context.branch(Some(recipient), 0), local)?;
                }
                if let Some(local) = stage.checked_sub(start + 5) {
                    brackets(&mut context.branch(Some(recipient), 0), local)?;
                    if local == 0 {
                        // The mark offsets are drawn once at birth: X 80..=119, Y 60..=89 pixels.
                        let reach = Vec2::new(
                            context.random.random_range(80..120) as f32,
                            context.random.random_range(60..90) as f32,
                        );
                        self.marks.insert(recipient, reach);
                    }
                    let reach = self.marks.get(&recipient).cloned().unwrap_or(Vec2::ZERO);
                    marks(&mut context.branch(Some(recipient), 0), local, reach)?;
                }
            }
        }
        // Native beam pitch is -0x100 when the acting actor's yaw lies within a
        // quarter turn of zero and 0x100 otherwise. Bevy facing +Z is native yaw zero.
        let facing = context
            .source
            .as_ref()
            .map(|source| source.rotation * Vec3::Z);
        let pitch = if facing.is_some_and(|facing| facing.z < 0.0) {
            0x100
        } else {
            -0x100
        } as f32
            * Angle::RADIANS_PER_UNIT;
        if let Some(offset) = age.checked_sub(STRIKE_AGE) {
            if offset % 3 == 0 && offset / 3 < BACKGROUND {
                let slot = BACKGROUND_FRAME + (offset / 3) as usize;
                self.random_frame(context, slot)?;
                let mut effect = context.branch(None, 0);
                // Background beams hold X/Z scale 0x200 for five frames, then fall to zero over five.
                // They move 300 native units toward the camera along their view ray.
                beam(&mut effect, slot, pitch, 10, -300.0, |age| {
                    Q12((0x200 - age.saturating_sub(5) * 0x200 / 5) as i32).to_f32()
                })?;
                glow(&mut effect, slot, 0x800)?;
            }
            if offset % 5 == 0 && offset / 5 < STRIKES {
                let strike = (offset / 5) as usize;
                let slot = STRIKE_FRAME + strike;
                if let Some(recipient) = struck(context, strike) {
                    context
                        .branch(Some(recipient), 0)
                        .start(EffectOperation::CaptureFrame(FrameRecipe {
                            slot: FrameSlot(slot),
                            origin: EffectAnchor::recipient(PointSelection::Attachment(0)).ground(),
                            axes: Vec3::ONE,
                            heading: FrameHeading::Axis {
                                toward: EffectAnchor::recipient(PointSelection::Attachment(0)),
                                axis: Vec3::Z,
                            },
                            offset: Vec3::ZERO,
                            reach: None,
                            floor: false,
                        }))?;
                } else {
                    self.random_frame(context, slot)?;
                }
                let recipient = struck(context, strike);
                // Strike beams hold X/Z scale 0x800 for ten frames, then fall to zero over five.
                // They move 1000 native units toward the camera along their view ray.
                beam(
                    &mut context.branch(recipient, 0),
                    slot,
                    pitch,
                    15,
                    -1000.0,
                    |age| Q12((0x800 - age.saturating_sub(10) * 0x800 / 5) as i32).to_f32(),
                )?;
            }
            if let Some(blast) = offset.checked_sub(1) {
                if blast % 5 == 0 && blast / 5 < STRIKES {
                    let strike = (blast / 5) as usize;
                    self.blast(context, strike, STRIKE_FRAME + strike)?;
                }
            }
            // Strike i's rising wave births child e on blast age e, for e in 0..13.
            for strike in 0..STRIKES {
                let Some(wave) = offset.checked_sub(1 + 5 * strike) else {
                    continue;
                };
                if wave < 13 {
                    let recipient = struck(context, strike as usize);
                    rising(
                        &mut context.branch(recipient, 0),
                        STRIKE_FRAME + strike as usize,
                        wave,
                    )?;
                }
            }
        }
        Ok(Flow::until(age >= RETURN_AGE))
    }
}

impl SatelliteBeam {
    /// Captures a frame at a random point within 3000 native units of the recipients' center in X and Z.
    fn random_frame(&self, context: &mut EffectContext, slot: usize) -> Result<()> {
        let offset = Vec3::new(
            context.random.random_range(-3000..3000) as f32,
            0.0,
            context.random.random_range(-3000..3000) as f32,
        ) * BATTLE_SCALE;
        context
            .branch(None, 0)
            .start(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(slot),
                origin: EffectAnchor::INVOCATION.ground(),
                axes: Vec3::ONE,
                heading: FrameHeading::Axis {
                    toward: EffectAnchor::INVOCATION,
                    axis: Vec3::Z,
                },
                offset,
                reach: None,
                floor: false,
            }))
    }

    /// Starts strike i's blast, rocks and glow and reveals its recipient.
    fn blast(&self, context: &mut EffectContext, strike: usize, slot: usize) -> Result<()> {
        let recipient = struck(context, strike);
        {
            let mut effect = context.branch(recipient, 0);
            // The blast scale is age * 0x1000 / 20; its black mix is zero through
            // age 4, then (age - 5) * 0x1000 / 15. `IMPULSE1` doubles the scale.
            for (mesh, factor) in [(5, 1.0), (4, 1.0), (2, 2.0)] {
                let samples: Vec<_> = (0..20u32)
                    .map(|age| MeshSample {
                        transform: Transform::from_scale(Vec3::splat(
                            Q12::ratio(age as i32, 20).to_f32() * factor,
                        )),
                        display_mix: Vec4::new(
                            0.0,
                            0.0,
                            0.0,
                            Q12::ratio(age.saturating_sub(5) as i32, 15).to_f32(),
                        ),
                        ..MeshSample::IDENTITY
                    })
                    .collect();
                effect.start(EffectOperation::Mesh(MeshRecipe {
                    mesh: MeshAssetId(mesh),
                    anchor: EffectAnchor::frame(slot, Vec3::ZERO),
                    animation: MeshAnimation::Samples(samples.into()),
                    ..MeshRecipe::DEFAULT
                }))?;
            }
            glow(&mut effect, slot, 0x2000)?;
            if recipient.is_some() {
                effect.start(EffectOperation::RevealRecipient)?;
            }
        }
        for _ in 0..15 {
            let yaw = context.random.random_range(0..0x1000) as f32 * Angle::RADIANS_PER_UNIT;
            let roll = -Angle(context.random.random_range(0..0x200) + 0x200).radians();
            let speed = context.random.random_range(500..800) as f32;
            // Native Ry(yaw) * Rz(roll) applied to (speed, 0, 0) converts to Bevy
            // Ry(-yaw) * Rz(-roll) applied to (speed, 0, 0), in native units per frame.
            // Each frame moves, damps by 0xf00 / 0x1000 and then adds native gravity 60.
            let velocity = Quat::from_rotation_y(-yaw)
                * Quat::from_rotation_z(-roll)
                * Vec3::new(speed, 0.0, 0.0);
            let path = native_path(velocity, 15, 0xf00, 60);
            context
                .branch(recipient, 0)
                .start(EffectOperation::ParticleBurst(ParticleRecipe {
                    sprite: SpriteRecipe {
                        assets: SpriteChoice::Fixed(SpriteAssetId(1)),
                        playback: SpritePlayback::Hold {
                            frame: SpriteChoice::Fixed(0),
                            ticks: 15,
                        },
                        // Native RGB 128 holds through age 9, then falls by 128 / 5 per frame to 26 at age 14.
                        color: SpriteColor::Fade {
                            from: Vec4::ONE,
                            to: Vec3::splat(color::modulation(26)).extend(1.0),
                            start: 10,
                            end: 14,
                        },
                        anchor: EffectAnchor::frame(slot, Vec3::ZERO).unshifted(),
                        // The sheet turns in world axes by native Euler (age * ix, age * iy, 0)
                        // with increments 0..=63 per frame.
                        orientation: SpriteOrientation::Euler {
                            basis: SpriteBasis::Frame(BasisFrame::Anchor),
                            angles: VectorSpread::Fixed { value: Vec3::ZERO },
                            rates: VectorSpread::BoxRange {
                                min: sprite_euler(Vec3::new(0.0, 63.0, 0.0)),
                                max: sprite_euler(Vec3::new(63.0, 0.0, 0.0)),
                            },
                        },
                        ..SpriteRecipe::DEFAULT
                    },
                    integrator: ParticleIntegrator::Path(path),
                    ..ParticleRecipe::DEFAULT
                }))?;
        }
        Ok(())
    }
}

/// Draws a sky beam from the frame origin, tilted by `pitch` around world X and turned toward the camera.
///
/// `width` returns the dimensionless X/Z scale at each of the `ticks` ages; the
/// length scale is native Q12 `0x800`. `shift` moves the beam along its view ray
/// by native units; negative values move toward the camera.
fn beam(
    effect: &mut Branch,
    slot: usize,
    pitch: f32,
    ticks: u32,
    shift: f32,
    width: impl Fn(u32) -> f32,
) -> Result<()> {
    // Native Rx(pitch) applied to the up axis (0, -1, 0) converts to Bevy (0, cos, sin).
    let axis = Vec3::new(0.0, pitch.cos(), pitch.sin());
    let samples: Vec<_> = (0..ticks)
        .map(|age| MeshSample {
            transform: Transform::from_scale(Vec3::new(width(age), 1.0, width(age))),
            radial: shift * BATTLE_SCALE,
            ..MeshSample::IDENTITY
        })
        .collect();
    effect.start(EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(1),
        anchor: EffectAnchor::frame(slot, Vec3::ZERO),
        animation: MeshAnimation::Samples(samples.into()),
        motion: Some(MeshMotion::Span(SpanRecipe {
            target: EffectAnchor::frame(slot, Vec3::ZERO),
            axis: SpanAxis::Y,
            length: BEAM_LENGTH,
            // Native Q12 length scale 0x800 halves the beam.
            offset: axis * BEAM_LENGTH * 0.5,
            roll: SpanRoll::Camera {
                normal: SpanAxis::Z,
            },
        })),
        ..MeshRecipe::DEFAULT
    }))
}

/// Draws a ten-frame `NEKKOU` ground glow at the frame origin with native Q12 birth scale `scale`.
fn glow(effect: &mut Branch, slot: usize, scale: u32) -> Result<()> {
    // The glow scale is scale * (0x200 + progress * 0xe00) with progress age / 10 in
    // Q12; its RGB falls from 128 by (progress * 128) >> 12.
    let samples: Vec<_> = (0..10u32)
        .map(|age| {
            let progress = Q12::ratio(age as i32, 10).0;
            MeshSample {
                transform: Transform::from_scale(Vec3::splat(
                    Q12(Q12(0x200 + Q12(progress).mul(0xe00)).mul(scale as i32)).to_f32(),
                )),
                display_mix: color::keep(color::modulation(0x80 - Q12(progress).mul(0x80))),
                ..MeshSample::IDENTITY
            }
        })
        .collect();
    effect.start(EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(6),
        anchor: EffectAnchor::frame(slot, Vec3::ZERO),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }))
}

/// Draws rising wave child `wave` of a strike for its remaining frames.
///
/// Child `wave` sits `wave * 100` native units above the frame origin with
/// native Q12 scale `0x400 + wave * 0xc00 / 13`. Children 11 and 12 skip
/// their first one and two frames.
fn rising(effect: &mut Branch, slot: usize, wave: u32) -> Result<()> {
    let scale = Q12((0x400 + wave * 0xc00 / 13) as i32).to_f32();
    // Each child draws until its age reaches three; its black mix is age * 0x1000 / 3.
    let samples: Vec<_> = (wave.saturating_sub(10)..3)
        .map(|age| MeshSample {
            transform: Transform::from_scale(Vec3::splat(scale)),
            display_mix: Vec4::new(0.0, 0.0, 0.0, Q12::ratio(age as i32, 3).to_f32()),
            ..MeshSample::IDENTITY
        })
        .collect();
    effect.start(EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(3),
        anchor: EffectAnchor::frame(
            slot,
            Vec3::new(0.0, wave as f32 * 100.0 * BATTLE_SCALE, 0.0),
        ),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }))
}

/// Draws the crosshair's horizontal and vertical lines for marker age `local`.
///
/// The lines are one pixel wide. Their half-length is 320 pixels through age 4,
/// shrinks to 16 pixels over ages 5 through 9 and holds 16 pixels afterward.
fn crosshair(effect: &mut Branch, local: u32) -> Result<()> {
    if local == 0 {
        effect.start(EffectOperation::CaptureAnchor {
            slot: AnchorSlot(CROSS_START),
            // Native camera-local (0, 0, 5000) converts to Bevy (0, 0, -50).
            anchor: EffectAnchor::eye(Vec3::new(0.0, 0.0, -5000.0 * BATTLE_SCALE)),
        })?;
        effect.start(EffectOperation::CaptureAnchor {
            slot: AnchorSlot(CROSS_TARGET),
            anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
        })?;
    }
    // The original overwrites its position with lerp(position, target, age / 5) on
    // ages 0..=4, so the covered fractions are 1 - prod(1 - k / 5).
    let fraction = SLIDE.get(local as usize).copied().unwrap_or(1.0);
    let half = match local {
        0..5 => 320.0,
        5..10 => 320.0 + (16.0 - 320.0) * (local - 5) as f32 / 5.0,
        _ => 16.0,
    };
    for size in [Vec2::new(half * 2.0, 1.0), Vec2::new(1.0, half * 2.0)] {
        effect.start(EffectOperation::Mesh(MeshRecipe {
            anchor: EffectAnchor::between(CROSS_START, CROSS_TARGET, fraction),
            ..marker(7, Transform::from_scale((size * PIXEL).extend(1.0)))
        }))?;
    }
    Ok(())
}

/// Draws the four `SITE` bracket corners for marker age `local`.
///
/// The corners close from 80 and 60 pixels to the center over ages 0 through 4.
/// Ages 8, 10 and 12 draw nothing.
fn brackets(effect: &mut Branch, local: u32) -> Result<()> {
    if matches!(local, 8 | 10 | 12) {
        return Ok(());
    }
    let reach = if local < 5 {
        Vec2::new(
            (0x50 - local * 0x50 / 5) as f32,
            (0x3c - local * 0x3c / 5) as f32,
        )
    } else {
        Vec2::ZERO
    };
    // Each corner reflects the upper-right bracket across the screen axes; native
    // screen Y points down, so the upper corners use a negative native offset.
    for corner in [
        Vec2::new(1.0, 1.0),
        Vec2::new(-1.0, 1.0),
        Vec2::new(-1.0, -1.0),
        Vec2::new(1.0, -1.0),
    ] {
        effect.start(EffectOperation::Mesh(marker(
            0,
            Transform {
                translation: (reach * corner * PIXEL).extend(0.0),
                // Native Q12 scale 512 draws the bracket at an eighth of its size.
                scale: (corner / 8.0).extend(1.0 / 8.0),
                ..Transform::IDENTITY
            },
        )))?;
    }
    Ok(())
}

/// Builds a single-frame marker clip on the camera ray through the recipient point saved at the crosshair's birth.
fn marker(mesh: usize, transform: Transform) -> MeshRecipe {
    MeshRecipe {
        mesh: MeshAssetId(mesh),
        anchor: EffectAnchor::saved(CROSS_TARGET),
        animation: MeshAnimation::Samples(Arc::from([MeshSample {
            transform,
            ..MeshSample::IDENTITY
        }])),
        motion: Some(MeshMotion::ViewDepth(MARKER_DEPTH)),
        ..MeshRecipe::DEFAULT
    }
}

/// Draws the two `LOCK_ON` marks for marker age `local`.
///
/// `reach` holds the birth offsets in pixels. Over ages 0 through 4 the marks
/// close on the center along a sine-bent path and shrink from scale 1 to 0.5.
fn marks(effect: &mut Branch, local: u32, reach: Vec2) -> Result<()> {
    let (offset, scale) = if local < 5 {
        let age = local as f32;
        // Native X is reach - reach * age / 5 - sin(age * 0x800 / 5) * 50 / 0x1000.
        let bend = (((local << 11) / 5) as f32 * Angle::RADIANS_PER_UNIT).sin() * 50.0;
        (
            Vec2::new(
                reach.x - (reach.x * age / 5.0).trunc() - bend,
                reach.y - (reach.y * age / 5.0).trunc(),
            ),
            Q12((0x1000 - local * 0x800 / 5) as i32).to_f32(),
        )
    } else {
        (Vec2::ZERO, 0.5)
    };
    // Group 0 sits at (+x, +y) and group 1 at (-x, -y) in native screen axes; native Y points down.
    for (group, sign) in [(0, 1.0), (1, -1.0)] {
        effect.start(EffectOperation::Sprite(SpriteRecipe {
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(group),
                ticks: 1,
            },
            anchor: EffectAnchor::recipient(PointSelection::Attachment(0)).unshifted(),
            scale: SpriteScale::uniform(scale),
            track: Some(Arc::new(SpriteTrack {
                plane: TrackPlane::Camera,
                samples: Arc::from([SpriteSample {
                    offset: Vec2::new(offset.x, -offset.y) * sign * PIXEL,
                    scale: Vec2::ONE,
                    roll: 0.0,
                    radial: RadialSample::CameraDepth {
                        depth: MARKER_DEPTH,
                        factor: 1.0,
                    },
                }]),
                orientation: SpriteAngle::Fixed { angle: 0.0 },
            })),
            ..SpriteRecipe::DEFAULT
        }))?;
    }
    Ok(())
}
