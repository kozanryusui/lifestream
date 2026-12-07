//! Defines Meteorain's charge ring, rising sparks, flash, meteors, impacts and smoke.
//!
//! [`Meteorain`] runs a timeline for the acting actor and a meteor for each of
//! the first eight result occurrences. Each meteor flies from the acting
//! actor's point to a jittered ground point at its recipient after a random
//! delay. The results show on a fixed schedule, independent of the meteors.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Starts the arena modulation by raw RGB `(84, 28, 4)`. |
//! | 1 | Starts the 21-frame charge ring ([`CHARGE_RING`]) on the ground below the acting actor; sound `0x21b`. |
//! | 25 | Starts eight rising sparks above the acting actor; sound `0x30`. |
//! | 28 | Starts the 28-frame camera-facing flash at the acting actor; sound `0x188`. |
//! | 40 | Saves the acting actor's point and schedules a meteor for each occurrence. |
//! | 51 + 3 * n | Reveals occurrence `n`. |
//! | 76 | Ends the effect after the last meteor's smoke births. |
//!
//! # Meteor timeline
//!
//! Meteor `n` waits `random % 9 + 1 + n / 2` frames after age 40, then starts at
//! the next frame.
//!
//! | Meteor age | Operations |
//! | --- | --- |
//! | 0..=5 | Draws the rock, the flame and the stage shadow below them, moving from the acting actor's saved point toward the ground point; births a red dot per frame. |
//! | 5 | Starts the two rotating impact domes, the dark ground disc and sound `0xfa`. |
//! | 7..=12 | Births two BOMB_A smoke sprites per frame around the ground point. |
//!
//! # Sizes and shared meteor state
//!
//! The charge ring and the flash scale with the acting actor's size, the
//! ground point jitter with the recipient's size (native units, world extent
//! times 100). All meteors share a rock turn and a flame U shift that change
//! after every meteor draw ([`flight`]).
//!
//! # Differences from the original
//!
//! - The shared rock turn and flame U shift start from zero on every cast; the
//!   original keeps them from the previous cast (shared state between casts).
//!   Meteors that draw on the same frame count in occurrence order; the
//!   original counts them in callback slot order.
//! - The dots' random green byte changes once per battle frame; the original
//!   samples it on every draw, also while paused (a randomness detail).

mod data;

use crate::native::{velocity_vec, world_vec};
use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{
        AtlasSource, AtlasVariant, EffectAsset, LmdGeometry, LmdSource, MeshSource, SpriteFrames,
        SpriteSource, SpriteTextures,
    },
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorRadial, AnchorSlot, ArenaFadeRecipe, ArenaTarget, ContinuityKey, EffectAnchor,
        EffectOperation, FrameHeading, FrameRecipe, FrameSlot, MeshAnimation, MeshAssetId,
        MeshMotion, MeshRecipe, MeshSample, ParticleDistribution, ParticleIntegrator,
        ParticleRecipe, PointMotion, PointParticle, PointRecipe, PointSelection, PointShape,
        PolygonBlend, ResultSlot, SoundRecipe, SoundVoice, SpriteAssetId, SpriteChoice,
        SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    table::{MeshTable, TexturedFace},
};
use lifestream_battle::authoring::{color, BATTLE_RATE, BATTLE_SCALE};
use lifestream_fixed::{Angle, Q12};
use lifestream_render::model::ModelDepth;

use anyhow::Result;
use bevy::prelude::*;
use lifestream_types::SoundChannel;
use rand::rngs::SmallRng;
use rand::RngExt;
use std::sync::Arc;

const IMPACT_SOUND: u16 = 0xfa;

/// Declares Meteorain's meshes, textures and sprite banks.
pub(crate) static METEORAIN: EffectScript = EffectScript {
    name: "meteorain",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            // Descriptor flags 0xb4 draw the mesh opaque.
            scale: 100.0,
            ..MeshSource::new(
                ROCK,
                "ff7/data/battle/limit2/meteo_r/meteo_1.rsd",
                MeshBlend::Fixed(EffectBlend::Opaque),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            texture_directory: Some("ff7/data/battle/limit2/meteo_r"),
            scale: 100.0,
            cull: false,
            ..MeshSource::new(
                FLAME,
                "ff7/data/battle/meteo_2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 100.0,
            ..MeshSource::new(
                DOME,
                "ff7/data/battle/limit2/meteo_r/exp_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 100.0,
            ..MeshSource::new(
                CONE,
                "ff7/data/battle/limit2/meteo_r/exp_2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 100.0,
            ..MeshSource::new(
                DISC,
                "ff7/data/battle/limit2/meteo_r/exp_3.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 100.0,
            ..MeshSource::new(
                FLASH,
                "ff7/data/battle/limit2/meteo_r/flash_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Lmd(LmdSource {
            asset: MeshAssetId(RING),
            mesh: LmdGeometry::Table(&CHARGE_RING),
            // The 256x128 image occupies texture-page rows 128..=255.
            uv_size: Some(UVec2::new(256, 128)),
            held_quads: 0,
            texture: Some("ff7/data/battle/limit2/meteo_r/air_1.tex"),
            shape: None,
            scale: 1.0,
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
            palette: 0,
        }),
        EffectAsset::Shadow(MeshAssetId(SHADOW)),
        EffectAsset::Sprite(SpriteSource::new(
            SMOKE,
            "ff7/data/battle/limit2/meteo_r/bomb_a.s",
            SpriteTextures::Single("ff7/data/battle/limit2/meteo_r/bomb_a.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )),
        EffectAsset::Atlas(AtlasSource {
            texture: "ff7/data/battle/seffect1.tex",
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
            // Native corners -16..16 convert at scale 0.01.
            origin: Vec2::splat(-0.16),
            size: Vec2::splat(0.32),
            // The template spans texels 0..=31 from each half-texel origin.
            uv_size: Vec2::splat(31.0),
            variants: &[AtlasVariant {
                asset: SpriteAssetId(SPARK),
                // Each frame writes U = age * 32 into the 32 x 32 template at V 160.
                frames: &[
                    [0, 160],
                    [32, 160],
                    [64, 160],
                    [96, 160],
                    [128, 160],
                    [160, 160],
                    [192, 160],
                    [224, 160],
                ],
            }],
            palettes: &[0],
        }),
    ],
    entries: &EffectScriptEntry::start(&START),
};

/// Starts each invocation without scheduled meteors.
static START: Meteorain = Meteorain {
    meteors: Vec::new(),
};

/// Identifies the meteor rock mesh.
const ROCK: usize = 0;

/// Identifies the meteor flame mesh.
const FLAME: usize = 1;

/// Identifies the impact dome mesh.
const DOME: usize = 2;

/// Identifies the impact cone mesh.
const CONE: usize = 3;

/// Identifies the dark impact disc mesh.
const DISC: usize = 4;

/// Identifies the camera-facing flash mesh.
const FLASH: usize = 5;

/// Identifies the charge ring.
const RING: usize = 6;

/// Identifies the stage shadow mesh below each meteor.
const SHADOW: usize = 7;

/// Lists the charge ring's 24 quads with the UVs that the original assigns before the first draw.
///
/// Quad `k` joins the inner and outer vertex of edge `k` to those of edge
/// `k + 1` (modulo 24): edge 0 is vertices 0 and 1, edge `k` vertices `2k + 1`
/// and `2k`. The quads run from native `-Z` toward `+X`. The original sorts the quads by the angle of their center
/// from native `-Z` toward `+X`, which keeps this order, and spreads U from 255
/// down to 0 by angle: `256 / 24 = 10` texels for the first `24 - 256 % 24 = 8`
/// quads and 11 for the others, clamped at zero. The inner edge has page V 255
/// and the outer edge V 128; the image starts at page row 128, so they become
/// image rows 127 and 0.
static CHARGE_RING: MeshTable = MeshTable {
    positions: &data::CHARGE_RING_POSITIONS,
    textured: &RING_FACES,
    colored: &[],
};

/// Holds the charge ring quads of [`CHARGE_RING`].
static RING_FACES: [TexturedFace; 24] = ring_faces();

/// Builds the charge ring quads of [`CHARGE_RING`] at compile time.
const fn ring_faces() -> [TexturedFace; 24] {
    let mut faces = [const {
        TexturedFace::Quad {
            vertices: [0; 4],
            uv: [[0; 2]; 4],
            brightness: 255,
        }
    }; 24];
    let mut high: i32 = 255;
    let mut index = 0;
    while index < 24 {
        let step = if index < 8 { 10 } else { 11 };
        let low = if high - step < 0 { 0 } else { high - step };
        // Vertex 0 is inner and 1 outer; later pairs list the outer point first.
        let (inner, outer) = if index == 0 {
            (0, 1)
        } else {
            (2 * index as u16 + 1, 2 * index as u16)
        };
        let (next_inner, next_outer) = if index == 23 {
            (0, 1)
        } else {
            (2 * index as u16 + 3, 2 * index as u16 + 2)
        };
        faces[index] = TexturedFace::Quad {
            vertices: [inner, outer, next_inner, next_outer],
            uv: [
                [high as u8, 127],
                [high as u8, 0],
                [low as u8, 127],
                [low as u8, 0],
            ],
            brightness: 255,
        };
        high = low;
        index += 1;
    }
    faces
}

/// Identifies the eight-group BOMB_A smoke bank.
const SMOKE: usize = 0;

/// Identifies the eight-frame rising spark atlas.
const SPARK: usize = 1;

/// Defines the age that saves the acting actor's point and schedules the meteors.
const METEOR_AGE: u32 = 40;

/// Defines the age that reveals the first occurrence; later ones follow every three frames.
const REVEAL_AGE: u32 = 51;

/// Defines the age that ends the effect.
const END_AGE: u32 = 76;

/// Selects the acting actor's point saved at the meteor age.
const LAUNCH: usize = 0;

/// Selects the meteor's ground point saved at the meteor age.
const GROUND: usize = 1;

/// Selects the frame at the meteor's current position that faces its travel.
const FLIGHT_FRAME: usize = 1;

/// Defines a meteor's flight frames.
const FLIGHT_TICKS: u32 = 6;

/// Plays the Meteorain timeline and its meteors.
#[derive(Clone)]
struct Meteorain {
    /// Meteors scheduled at the meteor age, in occurrence order.
    meteors: Vec<Meteor>,
}

/// Retains the random inputs of a meteor.
#[derive(Clone)]
struct Meteor {
    /// Invocation age of the meteor's first frame.
    start: u32,
    /// Dimensionless scale from native Q12 `0x500..0x7ff`.
    scale: f32,
    /// Meteor draws of the cast before each of this meteor's six draws.
    ///
    /// The rock turn and the flame's U offset are shared by all meteors and
    /// change after every meteor draw.
    draws: [u32; 6],
}

impl EffectBehavior for Meteorain {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        // The acting actor's size in native units: world units times 100.
        let size = context
            .source
            .as_ref()
            .map_or(0, |source| (source.extent * 100.0).round() as i32);
        match age {
            0 => context.branch(None, 0).start(EffectOperation::ArenaFade {
                recipe: darkening(),
                target: ArenaTarget::Modulate,
            })?,
            1 => {
                let mut effect = context.branch(None, 0);
                effect.start(EffectOperation::Mesh(charge_ring(size)))?;
                effect.start(EffectOperation::sound(SoundRecipe::at(
                    0x21b,
                    EffectAnchor::source(PointSelection::Attachment(0)),
                )))?;
            }
            25 => {
                let sparks = rising_sparks(context);
                let mut effect = context.branch(None, 0);
                for spark in sparks {
                    effect.start(EffectOperation::ParticleBurst(spark))?;
                }
                effect.start(EffectOperation::Sound {
                    voice: SoundVoice::Channel(SoundChannel::Channel2),
                    recipe: SoundRecipe::at(
                        0x30,
                        EffectAnchor::source(PointSelection::Attachment(0)),
                    ),
                })?;
            }
            28 => {
                let mut effect = context.branch(None, 0);
                effect.start(EffectOperation::Mesh(flash(size)))?;
                effect.start(EffectOperation::sound(SoundRecipe::at(
                    0x188,
                    EffectAnchor::source(PointSelection::Attachment(0)),
                )))?;
            }
            METEOR_AGE => self.schedule(context)?,
            _ => {}
        }
        for (index, meteor) in self.meteors.iter().enumerate() {
            if let Some(local) = age.checked_sub(meteor.start) {
                play_meteor(context, index, meteor, local)?;
            }
        }
        if let Some(offset) = age.checked_sub(REVEAL_AGE) {
            let index = (offset / 3) as usize;
            if offset % 3 == 0 && index < context.recipients.min(9) {
                context
                    .branch(None, 0)
                    .start(EffectOperation::RevealResult(ResultSlot(index)))?;
            }
        }
        Ok(Flow::until(age >= END_AGE))
    }
}

impl Meteorain {
    /// Saves the launch point and the ground points, and samples each meteor's delay and scale.
    ///
    /// The ground point is the occurrence's recipient point projected to the
    /// ground, jittered by `random % (2 * r) - r` native units on X and Z with
    /// `r = min(size + 288, 1900)` for the recipient's native size.
    fn schedule(&mut self, context: &mut EffectContext) -> Result<()> {
        for index in 0..context.recipients.min(8) {
            // World units times 100 give the recipient's native size.
            let size = context
                .recipient_points
                .get(index)
                .and_then(|point| point.as_ref())
                .map_or(0, |point| (point.extent * 100.0).round() as i32);
            let reach = (size + 288).min(1900);
            let delay = context.random.random_range(0..9) + 1 + (index as u32 >> 1);
            let scale = Q12(context.random.random_range(0x500..0x800)).to_f32();
            let jitter = Vec2::new(
                context.random.random_range(-reach..reach) as f32,
                context.random.random_range(-reach..reach) as f32,
            );
            let mut branch = context.branch(Some(index), 0);
            // Anchor slots are branch-local, so each meteor branch saves the launch point.
            branch.start(EffectOperation::CaptureAnchor {
                slot: AnchorSlot(LAUNCH),
                anchor: EffectAnchor::source(PointSelection::Attachment(0)),
            })?;
            branch.start(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(0),
                origin: EffectAnchor::recipient(PointSelection::Attachment(0)),
                axes: Vec3::new(1.0, 0.0, 1.0),
                heading: FrameHeading::Axis {
                    toward: EffectAnchor::source(PointSelection::Attachment(0)),
                    axis: Vec3::X,
                },
                // Native X/Z jitter converts at scale 0.01; its sign does not matter.
                offset: Vec3::new(jitter.x * BATTLE_SCALE, 0.0, jitter.y * BATTLE_SCALE),
                reach: None,
                floor: false,
            }))?;
            branch.start(EffectOperation::CaptureAnchor {
                slot: AnchorSlot(GROUND),
                anchor: EffectAnchor::frame(0, Vec3::ZERO),
            })?;
            self.meteors.push(Meteor {
                // The delay counter runs out on frame `delay`; the meteor starts on the next one.
                start: METEOR_AGE + delay + 1,
                scale,
                draws: [0; 6],
            });
        }
        // Meteors draw in occurrence order within a frame.
        let starts: Vec<u32> = self.meteors.iter().map(|meteor| meteor.start).collect();
        for (index, meteor) in self.meteors.iter_mut().enumerate() {
            for (draw, count) in meteor.draws.iter_mut().enumerate() {
                let frame = meteor.start + draw as u32;
                *count = starts
                    .iter()
                    .enumerate()
                    .map(|(other, start)| {
                        let end = if other < index { frame + 1 } else { frame };
                        end.saturating_sub(*start).min(FLIGHT_TICKS)
                    })
                    .sum();
            }
        }
        Ok(())
    }
}

/// Starts the operations of meteor `index` at meteor age `local`.
///
/// Impact sizes derive from the meteor's native Q12 scale:
/// `size = scale * 700 / 0xa00 * 1.5`. The domes start with a Q12 scale step of
/// `size * 0x1000 / 0x4b0` and the disc grows by `size * 0x1000 / 0x834` per frame.
fn play_meteor(
    context: &mut EffectContext,
    index: usize,
    meteor: &Meteor,
    local: u32,
) -> Result<()> {
    let ground = EffectAnchor::frame(0, Vec3::ZERO);
    let size = meteor.scale * 4096.0 * 700.0 / 2560.0 * 1.5;
    let mut impacts = Vec::new();
    if local == 5 {
        for mesh in [DOME, CONE] {
            impacts.push(MeshRecipe {
                mesh: MeshAssetId(mesh),
                anchor: ground.clone(),
                animation: MeshAnimation::Samples(dome_samples(size / 1200.0, &mut context.random)),
                ..MeshRecipe::DEFAULT
            });
        }
        impacts.push(disc(size / 2100.0));
    }
    let dot = (local < 6).then(|| flight_dot(&mut context.random, meteor.scale));
    let mut branch = context.branch(Some(index), 0);
    if let Some(dot) = dot {
        // The frame stands at the meteor's position on this frame and faces its travel.
        branch.start(EffectOperation::CaptureFrame(FrameRecipe {
            slot: FrameSlot(FLIGHT_FRAME),
            origin: EffectAnchor::between(LAUNCH, GROUND, local as f32 / 6.0),
            axes: Vec3::ONE,
            heading: FrameHeading::Line(EffectAnchor::frame(0, Vec3::ZERO)),
            offset: Vec3::ZERO,
            reach: None,
            floor: false,
        }))?;
        branch.start(EffectOperation::Points(dot))?;
        for mesh in [ROCK, FLAME] {
            branch.start(EffectOperation::Mesh(flight(mesh, meteor, local)))?;
        }
        branch.start(EffectOperation::Mesh(shadow(meteor, local)))?;
    }
    match local {
        5 => {
            for impact in impacts {
                branch.start(EffectOperation::Mesh(impact))?;
            }
            branch.start(EffectOperation::sound(SoundRecipe::at(
                IMPACT_SOUND,
                ground,
            )))?;
        }
        7..=12 => {
            // Smoke radius = scale * 0x500 / 0xa00 native units, at scale 0.01.
            let radius = meteor.scale * 4096.0 * 0.5 * BATTLE_SCALE;
            branch.start(EffectOperation::ParticleBurst(ParticleRecipe {
                sprite: SpriteRecipe {
                    anchor: EffectAnchor {
                        // Native view offset -(scale >> 3) for Q12 scales near 0x2400.
                        radial: AnchorRadial::Fixed {
                            distance: -(0x2400 as f32 / 8.0) * BATTLE_SCALE,
                        },
                        ..ground
                    },
                    // Native Q12 scales 0x2000..0x27ff span 2.0..2.5.
                    scale: SpriteScale::UniformRange {
                        min: Q12(0x2000).to_f32(),
                        max: Q12(0x27ff).to_f32(),
                    },
                    assets: SpriteChoice::Fixed(SpriteAssetId(SMOKE)),
                    ..SpriteRecipe::DEFAULT
                },
                count: 2,
                distribution: ParticleDistribution::Independent {
                    position: VectorSpread::BoxRange {
                        min: Vec3::new(-radius, 0.0, -radius),
                        max: Vec3::new(radius, radius, radius),
                    },
                    velocity: VectorSpread::Fixed { value: Vec3::ZERO },
                },
                ..ParticleRecipe::DEFAULT
            }))?;
        }
        _ => {}
    }
    Ok(())
}

/// Samples the red dot that a meteor births on a flight frame.
///
/// The dot starts at native meteor-local `(sin a * 1000 >> 12, cos a * 1000 >> 12,
/// random(1000))` for a random angle `a` (`0x1000` per turn), under the meteor's
/// Q12 `scale`; local Z points against the travel. Its native velocity per frame
/// is `-c / 3` (truncated) for each component `c` of the scaled offset with
/// local Z zero, so it moves toward the flight line on its first three frames.
/// It draws five frames as an opaque one-window-pixel dot (half a logical
/// pixel) of raw red 255 with a random green byte per frame. Native `(x, y, z)`
/// converts to Bevy frame axes `(x, -y, -z) * 0.01`; native units per frame
/// convert to units per second by `* 0.01 * 30`.
fn flight_dot(random: &mut SmallRng, scale: f32) -> PointRecipe {
    let radians = random.random_range(0..0x1000) as f32 * Angle::RADIANS_PER_UNIT;
    let x = ((radians.sin() * 4096.0).trunc() * 1000.0 / 4096.0).floor();
    let y = ((radians.cos() * 4096.0).trunc() * 1000.0 / 4096.0).floor();
    let z = random.random_range(0..1000) as f32;
    let velocity = (-Vec3::new(x, y, 0.0) * scale / 3.0).trunc();
    let colors = (0..5)
        .map(|_| Vec3::new(1.0, color::flat(random.random_range(0..256)), 0.0))
        .collect::<Vec<_>>();
    let point = PointParticle {
        position: world_vec(Vec3::new(x, y, z) * scale),
        velocity: velocity_vec(velocity),
        colors: colors.into(),
    };
    PointRecipe {
        shape: PointShape::Corner(0.5),
        blend: PolygonBlend::Opaque,
        motion: PointMotion {
            moves: 3,
            ..PointMotion::DEFAULT
        },
        ..PointRecipe::new(
            EffectAnchor::frame(FLIGHT_FRAME, Vec3::ZERO),
            Arc::from([point]),
        )
    }
}

/// Defines the meteor mesh of flight frame `local` in `0..6` as a one-frame clip.
///
/// The mesh stands in [`FLIGHT_FRAME`] at the meteor's position on this frame:
/// local `+Z` points along the travel and local X stays horizontal, as the
/// original's direction basis of the reversed velocity does after the
/// conversion to Bevy axes. The rock adds the shared native Euler turn
/// `n * (0x80, 0x100, 0x180)` (`Ry * Rx * Rz`), with `n` the cast's earlier
/// meteor draws; the flame shifts its image by half its width in U when `n` is
/// odd. Both use the meteor's uniform scale. The clip continues the meteor's
/// draw of the previous frame, so the meteor and its turn move smoothly; the
/// U shift does not blend.
fn flight(mesh: usize, meteor: &Meteor, local: u32) -> MeshRecipe {
    let draws = meteor.draws.get(local as usize).map_or(0, |draws| *draws);
    let turn = if mesh == ROCK {
        euler_yxz(IVec3::new(0x80, 0x100, 0x180) * draws as i32)
    } else {
        Quat::IDENTITY
    };
    let shift = if mesh == FLAME && draws % 2 == 1 {
        0.5
    } else {
        0.0
    };
    let sample = MeshSample {
        transform: Transform::from_rotation(turn).with_scale(Vec3::splat(meteor.scale)),
        texture_offset: Vec2::new(shift, 0.0),
        ..MeshSample::IDENTITY
    };
    MeshRecipe {
        mesh: MeshAssetId(mesh),
        anchor: EffectAnchor::frame(FLIGHT_FRAME, Vec3::ZERO),
        animation: MeshAnimation::Samples(Arc::from([sample])),
        continuity: Some(ContinuityKey(mesh as u16)),
        ..MeshRecipe::DEFAULT
    }
}

/// Defines the stage shadow below the meteor on flight frame `local` as a one-frame clip.
///
/// The shadow lies flat at the meteor's X/Z on ground height zero. Its uniform
/// Q12 scale is `scale * 0x1000 / 0xa00` for the meteor's Q12 scale, so the
/// dimensionless scale is the meteor's scale times `0x1000 / 0xa00 = 1.6`.
/// The clip continues the shadow's draw of the previous frame.
fn shadow(meteor: &Meteor, local: u32) -> MeshRecipe {
    MeshRecipe {
        mesh: MeshAssetId(SHADOW),
        anchor: EffectAnchor::between(LAUNCH, GROUND, local as f32 / 6.0).ground(),
        animation: MeshAnimation::Samples(Arc::from([MeshSample::scaled(
            meteor.scale * 4096.0 / 2560.0,
        )])),
        continuity: Some(ContinuityKey(SHADOW as u16)),
        ..MeshRecipe::DEFAULT
    }
}

/// Samples an impact mesh's 16 frames from its first scale step.
///
/// The scale grows by a step that loses a quarter each frame. The yaw starts at
/// a random angle and turns by `300..=539` native units per frame in a random
/// direction, losing a fifth each frame. Native yaw around the downward axis
/// turns the opposite way around Bevy's upward Y. RGB holds 128 through frame 7,
/// then falls by 16 per frame.
fn dome_samples(step: f32, random: &mut SmallRng) -> Arc<[MeshSample]> {
    let mut yaw = random.random_range(0..0x1000) as f32;
    let mut speed = random.random_range(300..540) as f32;
    if random.random_bool(0.5) {
        speed = -speed;
    }
    let mut scale = 0.0;
    let mut step = step;
    (0..16_u32)
        .map(|age| {
            let kept = color::modulation(0x80 - (age.saturating_sub(8) * 16) as i32);
            let sample = MeshSample {
                transform: Transform::from_rotation(Quat::from_rotation_y(
                    -yaw * Angle::RADIANS_PER_UNIT,
                ))
                .with_scale(Vec3::splat(scale)),
                display_mix: color::keep(kept),
                ..MeshSample::IDENTITY
            };
            yaw += speed;
            speed -= speed / 5.0;
            scale += step;
            step -= step / 4.0;
            sample
        })
        .collect()
}

/// Defines the dark ground disc that grows by `step` per frame over 12 frames.
///
/// The disc draws at the full source color through frame 3, then mixes toward
/// black by `(age - 4) * 0x200 / 0x1000` per frame.
fn disc(step: f32) -> MeshRecipe {
    let samples: Vec<MeshSample> = (0..12_u32)
        .map(|age| MeshSample {
            transform: Transform::from_scale(Vec3::splat(step * (age + 1) as f32)),
            display_mix: Vec4::new(
                0.0,
                0.0,
                0.0,
                age.saturating_sub(4) as f32 * Q12(0x200).to_f32(),
            ),
            ..MeshSample::IDENTITY
        })
        .collect();
    MeshRecipe {
        mesh: MeshAssetId(DISC),
        anchor: EffectAnchor::frame(0, Vec3::ZERO),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Defines the arena modulation curve over 76 frames.
///
/// The Q12 stage fade rises by `0x90` per frame to `0x900`, holds through frame
/// 66, then falls by `0x120` per frame and ends at zero on frame 75. The stage
/// color is raw RGB `(84, 28, 4)`.
fn darkening() -> ArenaFadeRecipe {
    let samples: Vec<f32> = (0..76_u32)
        .map(|age| {
            let fade = match age {
                0..16 => age * 0x90,
                16..67 => 0x900,
                67..75 => 0x900 - (age - 67) * 0x120,
                _ => 0,
            };
            color::stage_weight(fade as i32)
        })
        .collect();
    ArenaFadeRecipe {
        samples: samples.into(),
        color: color::flat_rgb(IVec3::new(84, 28, 4)),
    }
}

/// Defines the 21-frame charge ring on the ground below the acting actor.
///
/// `size` is the acting actor's native size. The Q12 X/Z scale starts at
/// `s = (size + 288) * 0x1000 / 750` and grows by `s / 9` after each frame; the
/// Q12 Y scale starts at zero and grows by `2 * (s / 9)` after frames 0..=8.
/// The native yaw speed starts at `-288` per frame and loses `speed >> 6` after
/// each frame. RGB holds 128 through frame 12, then falls by 16 per frame.
fn charge_ring(size: i32) -> MeshRecipe {
    let start = Q12::ratio(size + 288, 750).0;
    let growth = start / 9;
    let (mut width, mut height) = (start, 0);
    let (mut yaw, mut speed) = (0_i32, -288_i32);
    let samples: Vec<MeshSample> = (0..21_u32)
        .map(|age| {
            let kept = color::modulation(0x80 - (age.saturating_sub(12) * 16) as i32);
            let sample = MeshSample {
                // Native yaw around the downward axis turns the opposite way around Bevy's Y.
                transform: Transform::from_rotation(Quat::from_rotation_y(-Angle(yaw).radians()))
                    .with_scale(Vec3::new(width as f32, height as f32, width as f32) / 4096.0),
                display_mix: color::keep(kept),
                ..MeshSample::IDENTITY
            };
            yaw += speed;
            speed -= speed >> 6;
            width += growth;
            if age < 9 {
                height += 2 * growth;
            }
            sample
        })
        .collect();
    MeshRecipe {
        mesh: MeshAssetId(RING),
        anchor: EffectAnchor::source(PointSelection::Attachment(0)).ground(),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Samples the eight rising sparks born at the acting actor's point.
///
/// Spark `i` starts with an X/Z jitter of `-200..=199` native units. Each spark
/// starts higher than the previous one by `150 + random % 60 + 4 * i` native
/// units. Its Q12 scale is `0x2000 - i * 0x200` and its view offset is the
/// scale divided by eight. Its upward speed `80 + i + random % 30` native units
/// per frame converts as `0.01 * 30` world units per second and loses `1/16`
/// each frame.
fn rising_sparks(context: &mut EffectContext) -> Vec<ParticleRecipe> {
    let mut height = 0.0;
    (0..8_u16)
        .map(|index| {
            let rise = height;
            height += (150 + context.random.random_range(0..60) + 4 * index) as f32 * BATTLE_SCALE;
            let scale = (0x2000 - index * 0x200) as f32;
            let speed = f32::from(80 + index);
            ParticleRecipe {
                sprite: SpriteRecipe {
                    anchor: EffectAnchor {
                        radial: AnchorRadial::Fixed {
                            distance: -scale / 8.0 * BATTLE_SCALE,
                        },
                        ..EffectAnchor::source(PointSelection::Attachment(0))
                    },
                    scale: SpriteScale::uniform(scale / 4096.0),
                    assets: SpriteChoice::Fixed(SpriteAssetId(SPARK)),
                    ..SpriteRecipe::DEFAULT
                },
                distribution: ParticleDistribution::Independent {
                    position: VectorSpread::BoxRange {
                        min: Vec3::new(-2.0, rise, -2.0),
                        max: Vec3::new(1.99, rise, 1.99),
                    },
                    velocity: VectorSpread::BoxRange {
                        min: Vec3::new(0.0, speed * BATTLE_SCALE * BATTLE_RATE, 0.0),
                        max: Vec3::new(0.0, (speed + 29.0) * BATTLE_SCALE * BATTLE_RATE, 0.0),
                    },
                },
                velocity_scale: Vec3::new(1.0, 15.0 / 16.0, 1.0),
                integrator: ParticleIntegrator::PositionFirst,
                ..ParticleRecipe::DEFAULT
            }
        })
        .collect()
}

/// Defines the 28-frame camera-facing flash at the acting actor's point.
///
/// `size` is the acting actor's native size. The Q12 scale starts at
/// `(size + 576) * 0x8000 / 1000` and shrinks by `((size + 576) * 0x7000 / 1000) >> 3`
/// after frames 0..=7. The source color mixes toward black by `0x1000 - age * 0x2aa`
/// for frames 0 through 5, draws at full color through frame 16, then mixes back
/// by `(age - 17) * 0x199`. The native view offset -576 converts to 5.76 world
/// units toward the camera.
fn flash(size: i32) -> MeshRecipe {
    let start = (size + 576) * 0x8000 / 1000;
    let step = ((size + 576) * 0x7000 / 1000) >> 3;
    let samples: Vec<MeshSample> = (0..28_u32)
        .map(|age| {
            let black = match age {
                0..6 => 0x1000 - age * 0x2aa,
                6..17 => 0,
                _ => (age - 17) * 0x199,
            };
            MeshSample {
                transform: Transform::from_scale(Vec3::splat(
                    Q12(start - step * age.min(8) as i32).to_f32(),
                )),
                display_mix: Vec4::new(0.0, 0.0, 0.0, Q12(black as i32).to_f32().min(1.0)),
                radial: -5.76,
                ..MeshSample::IDENTITY
            }
        })
        .collect();
    MeshRecipe {
        mesh: MeshAssetId(FLASH),
        anchor: EffectAnchor::source(PointSelection::Attachment(0)),
        motion: Some(MeshMotion::Camera),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}
