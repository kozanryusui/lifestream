//! Defines the strike visuals of Tifa's seven Limits.
//!
//! Effect `0x15` loads the strike assets; its `start` entry draws nothing. Actor
//! opcode `9d` starts entries `beat_rush` through `final_heaven` as visual invocations bound
//! to the acting actor (slot 0) and the first target (slot 1). The actor stream's
//! target event reveals the results, so these entries hold no action continuation.
//!
//! | Entry | Limit | Owner | Visuals |
//! | --- | --- | --- | --- |
//! | `beat_rush` | Beat Rush | [`strike`] | Fist ribbons, HIT_1 at the fist |
//! | `somersault` | Somersault | [`strike`] | Leg trail, burst, HIT_1 and HIT_3 at the target |
//! | `waterkick` | Waterkick | [`strike`] | Ground arc trail, burst, HIT_1, HIT_2 and two rings |
//! | `meteodrive` | Meteodrive | [`grapple`] | Target flip over the fist, RING_2, HIT_2, camera shake |
//! | `dolphin_blow` | Dolphin Blow | [`grapple`] | WATER_1 and WATER_2 meshes, HIT_3 column |
//! | `meteor_strike` | Meteor Strike | [`grapple`] | Jump with the target, slam, METEO_1, EXP_1, SONIC_1, RING_2 |
//! | `final_heaven` | Final Heaven | [`final_heaven`] | Glow, inward lines, arena darkening, rocks, explosions, target launch |
//!
//! # Coordinates
//!
//! Native world offsets `(x, y, z)` convert to Bevy `(x, -y, -z)` at
//! [`BATTLE_SCALE`], also in a model point's frame, whose axes are converted the
//! same way. Native speeds in units per frame convert to world
//! units per second by `0.01 * 30`. Q12 scales divide by `0x1000`.
//!
//! # Actor flashes
//!
//! The strikes start Tifa's ground flashes on fixed owner ages. Meteodrive,
//! Dolphin Blow and Meteor Strike add two `SEFFECT1` sparks at Tifa's model
//! point `0x17` on those ages; Meteor Strike adds two more at point `0x10`.
//!
//! | Strike | Ages | Spark points |
//! | --- | --- | --- |
//! | Beat Rush | 5, 12 | |
//! | Somersault | 14 | |
//! | Meteodrive | 34 | `0x17` |
//! | Dolphin Blow | 10, 16 | `0x17` |
//! | Meteor Strike | 28, 58 | `0x17`, `0x10` |
//! | Final Heaven | 11, 69, 82..=87 | |
//!
//! # Differences shared by every strike
//!
//! - The draw-order selectors of the hit sprites and of METEO_1's alternate
//!   frames have no equivalent; ordinary depth sorting applies.

mod final_heaven;
mod grapple;
mod streak;
mod strike;
mod trail;
mod water;

use crate::native::world_vec;
use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::color;
use lifestream_fixed::Angle;

use lifestream_battle::authoring::{
    asset::{AnnulusSource, EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ActorSlot, ActorVisual, CameraLift, CameraRecipe, EffectAnchor, EffectOperation,
        MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample, ParticleDistribution,
        ParticleRecipe, PointSelection, SoundRecipe, SpriteAssetId, SpriteChoice, SpriteRecipe,
        SpriteScale, StageSelection, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_render::model::ModelDepth;

use anyhow::Result;
use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};

/// Declares the strike assets and the strike entries.
pub(crate) static TIFA: EffectScript = EffectScript {
    name: "tifa",
    assets: &ASSETS,
    entries: &[
        EffectScriptEntry {
            name: "start",
            behavior: &Start,
        },
        EffectScriptEntry {
            name: "beat_rush",
            behavior: &strike::BeatRush,
        },
        EffectScriptEntry {
            name: "somersault",
            behavior: &strike::Somersault,
        },
        EffectScriptEntry {
            name: "waterkick",
            behavior: &strike::Waterkick,
        },
        EffectScriptEntry {
            name: "meteodrive",
            behavior: &grapple::Meteodrive,
        },
        EffectScriptEntry {
            name: "dolphin_blow",
            behavior: &grapple::DolphinBlow,
        },
        EffectScriptEntry {
            name: "meteor_strike",
            behavior: &grapple::METEOR_STRIKE,
        },
        EffectScriptEntry {
            name: "final_heaven",
            behavior: &final_heaven::FINAL_HEAVEN,
        },
    ],
};

/// Draws nothing and returns on its first tick; the strike streams start their modes through opcode `9d`.
#[derive(Clone, Copy)]
struct Start;

impl EffectBehavior for Start {
    fn tick(&mut self, _context: &mut EffectContext) -> Result<Flow> {
        Ok(Flow::Return)
    }
}

/// Declares the hit banks, the descriptor meshes, the generated rings and the embedded water.
///
/// Mesh multipliers are the descriptor geometry scales: 25 for the water
/// meshes, 50 for EXP_3 and ROCK_1 and ROCK_3, 25 for ROCK_2 and 100 for the others.
static ASSETS: [EffectAsset; 20] = [
    EffectAsset::Sprite(SpriteSource::new(
        HIT_1,
        "ff7/data/battle/limit2/tifa1/hit_1.s",
        SpriteTextures::Single("ff7/data/battle/limit2/tifa1/hit_1.tex"),
        SpriteFrames::Range { start: 0, end: 8 },
        EffectBlend::Additive,
    )),
    EffectAsset::Sprite(SpriteSource::new(
        HIT_2,
        "ff7/data/battle/hit_2.s",
        SpriteTextures::Single("ff7/data/battle/hit_2.tex"),
        SpriteFrames::Range { start: 0, end: 8 },
        EffectBlend::Additive,
    )),
    mesh(HIT_3, "ff7/data/battle/hit_3.rsd", 100.0),
    mesh(RING_2, "ff7/data/battle/limit2/tifa1/ring_2.rsd", 100.0),
    mesh(WATER_1, "ff7/data/battle/limit2/tifa1/water_1.rsd", 25.0),
    // WATER_2 names WATER_1.TIM, which only the strike directory holds.
    EffectAsset::Mesh(MeshSource {
        texture_directory: Some("ff7/data/battle/limit2/tifa1"),
        scale: 25.0,
        ..MeshSource::new(
            WATER_2,
            "ff7/data/battle/water_2.rsd",
            MeshBlend::Fixed(EffectBlend::Additive),
        )
    }),
    // The meteor texture sits in the battle root, not beside its descriptor.
    EffectAsset::Mesh(MeshSource {
        scale: 100.0,
        texture_directory: Some("ff7/data/battle"),
        ..MeshSource::new(
            METEO_1,
            "ff7/data/battle/limit2/tifa1/meteo_1.rsd",
            MeshBlend::Fixed(EffectBlend::Additive),
        )
    }),
    mesh(EXP_1, "ff7/data/battle/limit2/tifa1/exp_1.rsd", 100.0),
    mesh(SONIC_1, "ff7/data/battle/limit2/tifa1/sonic_1.rsd", 100.0),
    mesh(EXP_2, "ff7/data/battle/limit2/tifa1/exp_2.rsd", 100.0),
    mesh(EXP_3, "ff7/data/battle/limit2/tifa1/exp_3.rsd", 50.0),
    rock(ROCKS[0], "ff7/data/battle/limit2/tifa1/rock_1.rsd", 50.0),
    rock(ROCKS[1], "ff7/data/battle/limit2/tifa1/rock_2.rsd", 25.0),
    rock(ROCKS[2], "ff7/data/battle/limit2/tifa1/rock_3.rsd", 50.0),
    // Burst particles: an eight-triangle fan of native radius 0x100. Packed
    // colors 0x523020 (center) and 0x100402 (edge) store red in the low byte.
    EffectAsset::Annulus(AnnulusSource {
        asset: MeshAssetId(BURST),
        radii: Vec2::new(0.0, 256.0 * BATTLE_SCALE),
        segments: 8,
        inner: Vec4::new(color::flat(32), color::flat(48), color::flat(82), 1.0),
        outer: Vec4::new(color::flat(2), color::flat(4), color::flat(16), 1.0),
        blend: EffectBlend::Additive,
        depth: ModelDepth::Automatic,
    }),
    // The burst's per-particle center red `0..=47`: the same fan with red 47 at
    // the center and black at the edge, drawn additively and darkened per particle.
    EffectAsset::Annulus(AnnulusSource {
        asset: MeshAssetId(BURST_RED),
        radii: Vec2::new(0.0, 256.0 * BATTLE_SCALE),
        segments: 8,
        inner: Vec4::new(color::flat(47), 0.0, 0.0, 1.0),
        outer: Vec4::new(0.0, 0.0, 0.0, 1.0),
        blend: EffectBlend::Additive,
        depth: ModelDepth::Automatic,
    }),
    // Waterkick rings: 32 segments between native radii 0x180 (0x280202) and 0x200 (0x785858).
    EffectAsset::Annulus(AnnulusSource {
        asset: MeshAssetId(RING),
        radii: Vec2::new(384.0 * BATTLE_SCALE, 512.0 * BATTLE_SCALE),
        segments: 32,
        inner: Vec4::new(color::flat(2), color::flat(2), color::flat(40), 1.0),
        outer: Vec4::new(color::flat(88), color::flat(88), color::flat(120), 1.0),
        blend: EffectBlend::Additive,
        depth: ModelDepth::Automatic,
    }),
    // Final Heaven glow: a 32-triangle fan of native radius 0x400, 0x108888 at the
    // center and 0x000404 at the edge.
    EffectAsset::Annulus(AnnulusSource {
        asset: MeshAssetId(GLOW),
        radii: Vec2::new(0.0, 1024.0 * BATTLE_SCALE),
        segments: 32,
        inner: Vec4::new(color::flat(136), color::flat(136), color::flat(16), 1.0),
        outer: Vec4::new(color::flat(4), color::flat(4), 0.0, 1.0),
        blend: EffectBlend::Additive,
        depth: ModelDepth::Automatic,
    }),
    water::asset(WATER, EffectBlend::Opaque),
    water::asset(WATER_GLOW, EffectBlend::Additive),
];

/// Declares an additive descriptor mesh with a native geometry multiplier.
const fn mesh(asset: usize, descriptor: &'static str, scale: f32) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale,
        ..MeshSource::new(asset, descriptor, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Declares an opaque rock mesh with a native geometry multiplier.
const fn rock(asset: usize, descriptor: &'static str, scale: f32) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale,
        ..MeshSource::new(asset, descriptor, MeshBlend::Fixed(EffectBlend::Opaque))
    })
}

/// Identifies the HIT_1 sprite bank.
const HIT_1: usize = 0;

/// Identifies the HIT_2 sprite bank.
const HIT_2: usize = 1;

/// Identifies the HIT_3 flash mesh.
const HIT_3: usize = 0;

/// Identifies the RING_2 shock ring mesh.
const RING_2: usize = 1;

/// Identifies the WATER_1 water column mesh.
const WATER_1: usize = 2;

/// Identifies the WATER_2 water splash mesh.
const WATER_2: usize = 3;

/// Identifies the METEO_1 meteor trail mesh.
const METEO_1: usize = 4;

/// Identifies the EXP_1 explosion mesh.
const EXP_1: usize = 5;

/// Identifies the SONIC_1 shock wave mesh.
const SONIC_1: usize = 6;

/// Identifies the EXP_2 ground explosion mesh.
const EXP_2: usize = 7;

/// Identifies the EXP_3 explosion column mesh.
const EXP_3: usize = 8;

/// Identifies the ROCK_1 through ROCK_3 meshes.
const ROCKS: [usize; 3] = [9, 10, 11];

/// Identifies the burst particle fan.
const BURST: usize = 12;

/// Identifies the Waterkick ring.
const RING: usize = 13;

/// Identifies the Final Heaven glow fan.
const GLOW: usize = 14;

/// Identifies the burst fan that adds the per-particle center red.
const BURST_RED: usize = 15;

/// Identifies the opaque embedded water geometry.
const WATER: usize = 16;

/// Identifies the additive embedded water geometry.
const WATER_GLOW: usize = 17;

/// Selects Tifa's fist, model point `0x20` of the acting actor.
const FIST: EffectAnchor = EffectAnchor::actor(0, PointSelection::Index(0x20));

/// Selects the first attachment point of the target.
const TARGET: EffectAnchor = EffectAnchor::actor(1, PointSelection::Attachment(0));

/// Builds a sound cue at `anchor`.
const fn sound(sound: u16, anchor: EffectAnchor) -> EffectOperation {
    EffectOperation::sound(SoundRecipe::at(sound, anchor))
}

/// Builds a hit sprite from `bank` at `anchor` with a uniform scale range.
///
/// `jitter` is the native half-width of the random offset on each world axis;
/// it converts to world units at [`BATTLE_SCALE`].
fn hit(bank: usize, anchor: EffectAnchor, scale: (f32, f32), jitter: f32) -> EffectOperation {
    let reach = Vec3::splat(jitter * BATTLE_SCALE);
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            assets: SpriteChoice::Fixed(SpriteAssetId(bank)),
            anchor,
            scale: SpriteScale::UniformRange {
                min: scale.0,
                max: scale.1,
            },
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::BoxRange {
                min: -reach,
                max: reach,
            },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    })
}

/// Builds a camera-facing HIT_3 flash at `anchor` with Q12 `scale` and per-age Q12 `factors`.
///
/// Each age draws `scale * factor >> 12` with the source colors. The view
/// offset `-(scale * factor >> 16)` moves the flash toward the camera.
fn flash(anchor: EffectAnchor, scale: f32, factors: &[f32]) -> MeshRecipe {
    let samples: Vec<MeshSample> = factors
        .iter()
        .map(|factor| {
            let size = scale * factor / 4096.0;
            MeshSample {
                radial: -size / 16.0 * BATTLE_SCALE,
                ..MeshSample::scaled(size / 4096.0)
            }
        })
        .collect();
    MeshRecipe {
        mesh: MeshAssetId(HIT_3),
        anchor,
        motion: Some(MeshMotion::Camera),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Defines the burst particle births of one emitter update.
///
/// Each particle starts at `anchor`, flies along a random direction at
/// `speed + random % (speed / 2)` native units per frame and draws ages
/// `0..=lifetime`. Its Q12 scale is `(size << 12 >> 8) * (0xa00..0x11ff) >> 12`
/// and loses twice its age each frame. Directions are sampled in camera axes,
/// which keeps their distribution uniform. The center color adds a random
/// `0..=47` to its red byte: a second fan adds that red, falling to zero at
/// the edge, as the original's Gouraud interpolation does.
fn burst(
    random: &mut SmallRng,
    anchor: &EffectAnchor,
    count: u32,
    speed: f32,
    lifetime: u32,
    size: f32,
) -> Vec<MeshRecipe> {
    (0..count)
        .flat_map(|_| {
            let direction = Vec3::new(
                random.random_range(-1.0..1.0),
                random.random_range(-1.0..1.0),
                random.random_range(-1.0..1.0),
            )
            .try_normalize()
            .unwrap_or(Vec3::Y);
            let velocity = direction * random.random_range(speed..speed * 1.5) * BATTLE_SCALE;
            let mut scale = size * 16.0 * random.random_range(2560.0..4608.0) / 4096.0;
            let samples: Vec<MeshSample> = (0..=lifetime)
                .map(|age| {
                    let sample = MeshSample {
                        transform: Transform::from_translation(velocity * age as f32)
                            .with_scale(Vec3::splat(scale.max(0.0) / 4096.0)),
                        ..MeshSample::IDENTITY
                    };
                    scale -= 2.0 * age as f32;
                    sample
                })
                .collect();
            let red = random.random_range(0..48) as f32 / 47.0;
            let variation: Vec<MeshSample> = samples
                .iter()
                .map(|sample| MeshSample {
                    display_mix: Vec4::new(0.0, 0.0, 0.0, 1.0 - red),
                    ..sample.clone()
                })
                .collect();
            [(BURST, samples), (BURST_RED, variation)].map(|(mesh, samples)| MeshRecipe {
                mesh: MeshAssetId(mesh),
                anchor: anchor.clone(),
                motion: Some(MeshMotion::Camera),
                animation: MeshAnimation::Samples(samples.into()),
                ..MeshRecipe::DEFAULT
            })
        })
        .collect()
}

/// Builds a camera offset track from native view-Y perturbations, one per battle frame.
///
/// Native view Y points down, so a positive value lowers the eye and focus by
/// `value * 0.01` world units.
fn shake(values: &[f32]) -> EffectOperation {
    EffectOperation::Camera(CameraRecipe::lift(
        values.iter().map(|value| -value * BATTLE_SCALE),
        CameraLift::View,
    ))
}

/// Converts a native angle in 4096 units per turn to radians.
fn angle(native: f32) -> f32 {
    native * Angle::RADIANS_PER_UNIT
}

/// Selects Tifa, bound to actor slot 0 of every strike invocation.
const ACTING: [ActorSlot; 1] = [ActorSlot(0)];

/// Lists a strike's ground flash ages and the model points that receive sparks on those ages.
struct ActorFlashes {
    /// Owner ages in battle frames that start Tifa's ground flashes.
    ages: &'static [u32],
    /// Tifa's model point indices that each draw two flash sparks on those ages, in start order.
    sparks: &'static [usize],
}

impl ActorFlashes {
    /// Returns the ground flash and spark operations that start at owner age `age`.
    ///
    /// Each model point draws a spark on the point and a second one at a random
    /// native offset `(-50..=49, 0..=29, -50..=49)`, which converts to Bevy
    /// `(x, -y, -z) * 0.01`. Both sparks use Q12 scale `0x1000`.
    fn operations(&self, age: u32, random: &mut SmallRng) -> Vec<EffectOperation> {
        if !self.ages.contains(&age) {
            return Vec::new();
        }
        let mut operations = vec![EffectOperation::ActorVisual(ActorVisual::GroundFlash(
            StageSelection::Actors(&ACTING),
        ))];
        for point in self.sparks {
            let anchor = EffectAnchor::actor(0, PointSelection::Index(*point));
            let native = Vec3::new(
                random.random_range(-50..50) as f32,
                random.random_range(0..30) as f32,
                random.random_range(-50..50) as f32,
            );
            let jitter = world_vec(native);
            for offset in [Vec3::ZERO, jitter] {
                operations.push(EffectOperation::ActorVisual(ActorVisual::Spark {
                    anchor: anchor.clone(),
                    offset,
                    scale: Vec2::ONE,
                }));
            }
        }
        operations
    }
}
