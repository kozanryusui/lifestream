//! Defines Shiva's model, snow field, ice projectiles and fracture timeline.
//!
//! [`Shiva`] starts its operations from fixed invocation ages. Runtime
//! controllers own model publication, particle forces, mesh clips and their
//! finite tails.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Captures frame 0 from the origin and heading anchors; picks a camera variant; darkens the arena to half black over five ticks. |
//! | 4 | Starts the 251-tick camera program of the variant. |
//! | 5 | Starts sounds, the snow field and the ground glow; snow falls each tick through 169. |
//! | 34 | Starts Shiva's descent. |
//! | 109 | Moves the snow field source to model point 48. |
//! | 110..=169 | Births five two-pixel screen points per tick in the snow field. |
//! | 120 | Starts the camera-facing flash; randomly turned smoke meshes follow every 4 ticks through 156. |
//! | 170..=199 | Launches four ice shards with ribbon trails per tick. |
//! | 198 | Removes Shiva's model. |
//! | 200..=214 | Grows four ice assemblies with upright smoke that turns about the vertical toward the camera. |
//! | 225 | Breaks the ice assemblies into additive triangles that move along their face normals. |
//! | 235 | Reveals result recipients. |
//! | 255 | Returns the arena to its colors over four ticks; returns; snow and fragment tails finish by 270. |
//!
//! The sound group at age 170 lists sound 618 (`0x26a`), whose sound atlas
//! slot is empty. The original sample player skips sounds with zero data
//! length, so the timeline does not request it.
//!
//! The breakup takes each triangle's motion and color from the compiled
//! breakup meshes in [`data`]. The color comes from record bytes that also hold
//! texture coordinates, so the triangles take colors that depend on their texel
//! positions.

mod data;

use super::bahamut::ease;
use crate::native::{world, world_float};
use lifestream_battle::authoring::{color, BATTLE_RATE, BATTLE_SCALE};
use lifestream_fixed::Q12;

use super::Summon;

use lifestream_battle::authoring::asset::{palette_row, EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, ModelSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{births, Branch, EffectBehavior, EffectContext, Flow},
    recipe::{
        ArenaFadeRecipe, ArenaTarget, BasisFrame, CameraCommand, CameraMotion, CameraProgramSource,
        EffectAnchor, EffectOperation, FieldForce, FieldPhase, FieldRecipe, FieldSlot, FieldVector,
        FragmentFace, FragmentFade, FragmentPath, FragmentPose, FragmentRecipe, FragmentSnapshot,
        FrameRecipe, MeshAnimation, MeshAssetId, MeshKeyframe, MeshMotion, MeshRecipe, MeshSample,
        MeshScatter, ModelAssetId, ModelRecipe, ModelSlot, MotionFacing, MotionPath, MotionPhase,
        ParticleDistribution, ParticleIntegrator, ParticleRecipe, ParticleResponse, PointBounds,
        PointMotion, PointParticle, PointRecipe, PointSelection, PolygonBlend, SoundRecipe,
        SoundVoice, SpriteAssetId, SpriteBasis, SpriteChoice, SpriteOrientation, SpritePlayback,
        SpriteRecipe, SpriteScale, TrailProfile, TrailRecipe, TrailSource, VectorSpread,
        VisualSlot,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};
use std::{
    borrow::Cow,
    f32::consts::{PI, TAU},
    sync::Arc,
};

/// Returns the arena darkening weight at an effect age.
///
/// The stage color is black. The stage fade task moves from zero to Q12
/// `0x800` in five equal steps from age 0, holds, and returns to zero in four
/// equal steps from age 255.
fn darkness(age: u32) -> f32 {
    if age < 255 {
        color::stage_weight(0x800) * (age + 1).min(5) as f32 / 5.0
    } else {
        color::stage_weight(0x800) * (1.0 - (age - 254) as f32 / 4.0).max(0.0)
    }
}

/// Declares Shiva's action entry, framed between the invocation and the source actor.
pub(crate) static SHIVA: EffectScript = EffectScript {
    name: "shiva",
    assets: Shiva::ASSETS,
    entries: &EffectScriptEntry::start(&Summon::new(Shiva { alternate: false })),
};

/// Plays Shiva's snow phases, model motion, ice burst and breakup.
///
/// Frame 0 projects the invocation onto the world Z axis and faces along the signed
/// world Z direction toward source actor 0. Every placement uses that frame.
#[derive(Clone, Copy)]
pub(crate) struct Shiva {
    /// Invocation-owned camera variant drawn at age 0; set selects [`ALTERNATE_CAMERA`].
    pub alternate: bool,
}

impl Shiva {
    /// Declares the summon model, ice meshes, snow and smoke banks.
    pub(crate) const ASSETS: &'static [EffectAsset] = &[
        EffectAsset::Model(ModelSource {
            asset: ModelAssetId(0),
            prefix: "ff7/data/battle/cyvadat",
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 50.0,
            texture_directory: Some("ff7/data/battle"),
            ..MeshSource::new(
                0,
                "ff7/data/battle/summon/siva/ice_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 50.0,
            texture_directory: Some("ff7/data/battle"),
            ..MeshSource::new(
                1,
                "ff7/data/battle/summon/siva/ice_2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 50.0,
            texture_directory: Some("ff7/data/battle"),
            ..MeshSource::new(
                2,
                "ff7/data/battle/summon/siva/ice_3.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 50.0,
            ..MeshSource::new(
                3,
                "ff7/data/battle/ise_4.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            ..MeshSource::new(
                4,
                "ff7/data/battle/partic_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            ..MeshSource::new(
                5,
                "ff7/data/battle/spot_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            cull: false,
            ..MeshSource::new(
                6,
                "ff7/data/battle/stome_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            cull: false,
            ..MeshSource::new(
                7,
                "ff7/data/battle/stome_2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Sprite(SpriteSource {
            palette: palette_row(0x7888),
            ..SpriteSource::new(
                0,
                "ff7/data/battle/summon/siva/snow_1.s",
                SpriteTextures::Single("ff7/data/battle/siva02.tex"),
                SpriteFrames::Range { start: 0, end: 1 },
                EffectBlend::Additive,
            )
        }),
        EffectAsset::Sprite(SpriteSource {
            palette: palette_row(0x78c8),
            ..SpriteSource::new(
                1,
                "ff7/data/battle/summon/siva/smoke_1.s",
                SpriteTextures::Single("ff7/data/battle/siva03.tex"),
                SpriteFrames::Range { start: 0, end: 16 },
                EffectBlend::Additive,
            )
        }),
    ];
}

/// Defines the summon camera that random bit `0x100` selects, in frame-local Bevy axes.
///
/// Native (x, y, z) becomes Bevy (x, -y, -z), scaled by 0.01. It closes with
/// the eye rising behind and above the ice.
const CAMERA: CameraProgramSource = CameraProgramSource {
    anchor: EffectAnchor::frame(0, Vec3::ZERO),
    follow: false,
    ticks: 251,
    commands: &[
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 15.0, -100.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 20.0, -20.0))),
        CameraCommand::eye(CameraMotion::Hold(30)),
        CameraCommand::focus(CameraMotion::Hold(30)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 30.0, -80.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 40.0, 0.0))),
        CameraCommand::eye(CameraMotion::Distance {
            ticks: 45,
            target: Vec3::new(-10.0, 41.5, -6.0),
        }),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 45,
            target: Vec3::new(0.0, 38.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Hold(5)),
        CameraCommand::focus(CameraMotion::Hold(5)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 60.0, -20.0))),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 25,
            target: Vec3::new(10.0, 40.0, -20.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 30.0, 0.0))),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 25,
            target: Vec3::new(0.0, 30.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(10.0, 40.0, -20.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 30.0, 0.0))),
        CameraCommand::eye(CameraMotion::Distance {
            ticks: 60,
            target: Vec3::new(-80.0, 20.0, -50.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(60)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 40.0, -50.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 18.0, 0.0))),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 30,
            target: Vec3::new(0.0, 20.0, -200.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(30)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-30.0, 50.0, 50.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 0.0, -50.0))),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 35,
            target: Vec3::new(-30.0, 120.0, 120.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(35)),
        CameraCommand::eye(CameraMotion::Hold(20)),
        CameraCommand::focus(CameraMotion::Hold(20)),
        CameraCommand::End,
    ],
};

/// Defines the summon camera used when random bit `0x100` is clear, in frame-local Bevy axes.
///
/// Native (x, y, z) becomes Bevy (x, -y, -z), scaled by 0.01. It opens from
/// Shiva's side and closes on a fixed side view of the ice.
const ALTERNATE_CAMERA: CameraProgramSource = CameraProgramSource {
    anchor: EffectAnchor::frame(0, Vec3::ZERO),
    follow: false,
    ticks: 251,
    commands: &[
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-120.0, 10.0, 0.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 20.0, -10.0))),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 30,
            target: Vec3::new(-80.0, 10.0, 10.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(30)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-80.0, 10.0, 10.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 20.0, -10.0))),
        CameraCommand::eye(CameraMotion::Distance {
            ticks: 50,
            target: Vec3::new(-20.0, 30.0, 25.0),
        }),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 50,
            target: Vec3::new(0.0, 38.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-20.0, 30.0, 25.0))),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 25,
            target: Vec3::new(0.0, 40.0, -20.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 38.0, 0.0))),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 25,
            target: Vec3::new(0.0, 30.0, 0.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 30.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 40.0, -20.0))),
        CameraCommand::focus(CameraMotion::Hold(60)),
        CameraCommand::eye(CameraMotion::Distance {
            ticks: 60,
            target: Vec3::new(60.0, 20.0, -80.0),
        }),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 20.0, -40.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 18.0, 0.0))),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 30,
            target: Vec3::new(0.0, 5.0, -200.0),
        }),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 30,
            target: Vec3::new(0.0, 8.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-100.0, 50.0, 30.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 5.0, -50.0))),
        CameraCommand::eye(CameraMotion::Hold(35)),
        CameraCommand::focus(CameraMotion::Hold(35)),
        CameraCommand::eye(CameraMotion::Hold(20)),
        CameraCommand::focus(CameraMotion::Hold(20)),
        CameraCommand::End,
    ],
};

/// Defines the snow force field over 265 ticks.
///
/// Native acceleration converts by `0.01 * 30²`, with Y and Z signs reversed.
const SNOW_FIELD: FieldRecipe = FieldRecipe {
    slot: FieldSlot(0),
    ticks: 265,
    anchor: EffectAnchor::frame(0, Vec3::ZERO),
    phases: Cow::Borrowed(&[
        FieldPhase {
            tick: 0,
            forces: Cow::Borrowed(&[FieldForce::Uniform(FieldVector::Frame(Vec3::new(
                0.0, -270.0, 0.0,
            )))]),
        },
        FieldPhase {
            tick: 105,
            forces: Cow::Borrowed(&[
                FieldForce::Attraction {
                    strength: Vec3::splat(900.0),
                },
                FieldForce::Swirl(FieldVector::Anchor(Vec3::new(0.0, 0.0, 576.0))),
            ]),
        },
        FieldPhase {
            tick: 165,
            forces: Cow::Borrowed(&[FieldForce::Uniform(FieldVector::Frame(Vec3::new(
                0.0, -900.0, -7200.0,
            )))]),
        },
    ]),
};

/// Builds the camera-facing ground glow that fades in and out over 100 ticks.
///
/// Native Q12 scale `0x3000` converts to 3. The glow mixes toward black by the
/// native fade `0x1000 - age * 0x1000 / 30` over ages 0..=29, shows fully over
/// 30..=79 and mixes back by `(age - 80) * 0x1000 / 20` over 80..=99.
fn glow() -> MeshRecipe {
    let samples = (0..100)
        .map(|age: i32| {
            let fade = match age {
                0..30 => 0x1000 - Q12::ratio(age, 30).0,
                30..80 => 0,
                _ => Q12::ratio(age - 80, 20).0,
            };
            MeshSample {
                display_mix: Vec4::new(0.0, 0.0, 0.0, Q12(fade).to_f32()),
                radial: 5.0,
                ..MeshSample::scaled(3.0)
            }
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        anchor: EffectAnchor::frame(0, Vec3::ZERO),
        motion: Some(MeshMotion::Camera),
        mesh: MeshAssetId(5),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Defines Shiva's model, descending from 30 units above the frame origin.
const MODEL: ModelRecipe = ModelRecipe {
    asset: ModelAssetId(0),
    slot: ModelSlot(0),
    ticks: 164,
    anchor: EffectAnchor::frame(0, Vec3::ZERO),
    transform: Transform {
        rotation: Quat::from_xyzw(0.0, 1.0, 0.0, 0.0),
        scale: Vec3::splat(1.5),
        ..Transform::IDENTITY
    },
    motion: Some(MotionPath {
        target: EffectAnchor::frame(0, Vec3::ZERO),
        offset: Vec3::new(0.0, 30.0, 0.0),
        facing: MotionFacing::Fixed,
        phases: Cow::Borrowed(&[MotionPhase {
            ticks: 75,
            travel: 0.0,
            // Native 2000 / 75 units per tick move the model down.
            velocity: Vec3::new(0.0, -2000.0 / 75.0 * BATTLE_SCALE * BATTLE_RATE, 0.0),
            acceleration: Vec3::ZERO,
        }]),
    }),
    ..ModelRecipe::DEFAULT
};

/// Selects the hand flash point: native `(0, 0, -500)` in model point 47's frame.
///
/// Joint frames use Bevy axes, so the native offset converts to `(0, 0, 5)` at 0.01.
const HAND: EffectAnchor =
    EffectAnchor::model_local(0, PointSelection::Index(47), Vec3::new(0.0, 0.0, 5.0));

/// Builds the camera-facing flash that grows at Shiva's hand flash point [`HAND`] over 65 ticks.
///
/// Native Q12 scale is `0x80 + ((age * 0x1000 / 50) * 0xb80 >> 12)` over ages
/// 0..=49. Over 50..=64 the fraction `f = (age - 50) * 0x1000 / 15` gives scale
/// `0xc00 + (ease(f, 0x3c0) * 0x3400 >> 12)`, and the flash mixes toward black by `f`.
fn flash() -> MeshRecipe {
    let samples = (0..65)
        .map(|age: i32| {
            let (scale, fade) = if age < 50 {
                (Q12::ratio(age, 50).mul(0xb80) + 0x80, 0)
            } else {
                let fraction = Q12::ratio(age - 50, 15).0;
                let eased = Q12::from_f32_trunc(ease(Q12(fraction).to_f32(), 0x3c0)).0;
                (Q12(eased).mul(0x3400) + 0xc00, fraction)
            };
            MeshSample {
                display_mix: Vec4::new(0.0, 0.0, 0.0, Q12(fade).to_f32()),
                radial: -5.0,
                ..MeshSample::scaled(Q12(scale).to_f32())
            }
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        anchor: HAND,
        motion: Some(MeshMotion::Camera),
        mesh: MeshAssetId(6),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds a randomly turned smoke puff at Shiva's hand flash point [`HAND`] that shrinks over ten ticks.
///
/// The puff keeps its random rotation in the frame's axes. Native Q12 scale is
/// `0x3000 - ((age * 0x1000 / 10) * 0x3000 >> 12)`. The puff mixes toward black
/// by the native fade `0x1000 - age * 0x1000 / 8` over ages 0..=7 and shows
/// fully on ages 8 and 9.
fn flash_smoke() -> MeshRecipe {
    let samples = (0..10)
        .map(|age: i32| {
            let scale = 0x3000 - Q12::ratio(age, 10).mul(0x3000);
            let fade = if age < 8 {
                0x1000 - Q12::ratio(age, 8).0
            } else {
                0
            };
            MeshSample {
                display_mix: Vec4::new(0.0, 0.0, 0.0, Q12(fade).to_f32()),
                ..MeshSample::scaled(Q12(scale).to_f32())
            }
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        anchor: HAND,
        scatter: Some(MeshScatter {
            rotation: VectorSpread::BoxRange {
                min: Vec3::ZERO,
                max: Vec3::splat(TAU),
            },
            ..MeshScatter::DEFAULT
        }),
        mesh: MeshAssetId(7),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Defines a snowflake falling through the snow field.
const SNOW: ParticleRecipe = ParticleRecipe {
    sprite: SpriteRecipe {
        anchor: EffectAnchor::frame(0, Vec3::ZERO),
        palettes: SpriteChoice::Fixed(2),
        playback: SpritePlayback::Hold {
            frame: SpriteChoice::Fixed(0),
            ticks: 100,
        },
        assets: SpriteChoice::Fixed(SpriteAssetId(0)),
        ..SpriteRecipe::DEFAULT
    },
    distribution: ParticleDistribution::Independent {
        position: VectorSpread::BoxRange {
            min: Vec3::new(-30.0, 50.0, -29.99),
            max: Vec3::new(29.99, 50.0, 30.0),
        },
        velocity: VectorSpread::Fixed { value: Vec3::ZERO },
    },
    field: Some(FieldSlot(0)),
    integrator: ParticleIntegrator::ForceFirst,
    velocity_scale: Vec3::splat(0.75),
    ..ParticleRecipe::DEFAULT
};

/// Defines a flying ice shard that publishes its pose to visual slot 0.
const ICE_SHARD: MeshRecipe = MeshRecipe {
    anchor: EffectAnchor::frame(0, Vec3::new(0.0, 30.0, -10.0)),
    visual: Some(VisualSlot(0)),
    scatter: Some(MeshScatter {
        scale: Vec2::new(Q12(64).to_f32(), Q12(255).to_f32()),
        ..MeshScatter::DEFAULT
    }),
    motion: Some(MeshMotion::Ballistic {
        facing: MotionFacing::Tangent,
        // Native speed 1500..1999 per tick converts by 0.01 * 30.
        velocity: VectorSpread::TiltedAxis {
            axis: Dir3::NEG_Z,
            magnitude: Vec2::new(
                1500.0 * BATTLE_SCALE * BATTLE_RATE,
                1999.0 * BATTLE_SCALE * BATTLE_RATE,
            ),
            spread: Vec3::new(PI, 0.0, PI / 4.0),
        },
        acceleration: Vec3::ZERO,
        response: ParticleResponse::Free,
    }),
    mesh: MeshAssetId(4),
    animation: MeshAnimation::hold(15),
    ..MeshRecipe::DEFAULT
};

/// Defines the blue-tailed ribbon trail that follows the latest ice shard in visual slot 0.
const ICE_TRAIL: TrailRecipe = TrailRecipe {
    subdivision: 4,
    profile: TrailProfile {
        width: Vec2::new(0.0, 1.0),
        tail: Vec4::new(0.1, 0.4, 1.0, 0.0),
        head: Vec4::ONE,
    },
    ..TrailRecipe::new(
        14,
        8,
        TrailSource::Center {
            anchor: EffectAnchor::visual(0, Vec3::ZERO),
            width: 0.2,
        },
    )
};

/// Defines an ice assembly's growth from zero to its full scale over five ticks.
///
/// Native scale reaches `0x1200 / 0x1000` after five updates.
const ICE_GROWTH: MeshAnimation = MeshAnimation::Keyframes {
    ticks: 25,
    frames: Cow::Borrowed(&[
        MeshKeyframe {
            tick: 0,
            sample: MeshSample::scaled(0.0),
        },
        MeshKeyframe {
            tick: 5,
            sample: MeshSample::scaled(1.125),
        },
        MeshKeyframe {
            tick: 24,
            sample: MeshSample::scaled(1.125),
        },
    ]),
};

/// Lists the mesh, visual slot and frame-local X/Z position of each ice assembly.
const ICE_ASSEMBLIES: [(usize, usize, f32, f32); 4] = [
    (0, 4, 0.0, -30.0),
    (1, 5, 25.0, -25.0),
    (2, 6, -30.0, -20.0),
    (3, 7, 48.0, -12.0),
];

/// Lists the screen point colors: gray `(20 - remaining) * 8 + 20` over the 20-frame lifetime.
static SPARK_COLORS: [Vec3; 20] = {
    let mut colors = [Vec3::ZERO; 20];
    let mut frame = 0;
    while frame < 20 {
        let gray = color::flat((frame * 8 + 20) as i32);
        colors[frame] = Vec3::new(gray, gray, gray);
        frame += 1;
    }
    colors
};

/// Samples the five screen points born on a tick in the snow field.
///
/// Native frame-local X/Z come from `-5000..=4999` and Y from `-7000..=2999`;
/// native `(x, y, z)` converts to Bevy `(x, -y, -z) * 0.01`. The points start
/// at rest, follow the snow field with the snow's damping (the original
/// subtracts `displacement >> 2`) and retire after 20 frames or when they
/// leave native X/Z `-20000..=20000` or fall below the frame's ground.
fn sparks(random: &mut SmallRng) -> PointRecipe {
    let colors: Arc<[Vec3]> = SPARK_COLORS.into();
    let points = (0..5)
        .map(|_| PointParticle {
            position: world_float(IVec3::new(
                random.random_range(-5000..5000),
                random.random_range(-7000..3000),
                random.random_range(-5000..5000),
            )),
            velocity: Vec3::ZERO,
            colors: colors.clone(),
        })
        .collect::<Vec<_>>();
    PointRecipe {
        blend: PolygonBlend::Additive,
        motion: PointMotion {
            integrator: ParticleIntegrator::ForceFirst,
            velocity_scale: Vec3::splat(0.75),
            field: Some(FieldSlot(0)),
            ..PointMotion::DEFAULT
        },
        bounds: Some(PointBounds {
            min: Vec3::new(-200.0, 0.0, -200.0),
            max: Vec3::new(200.0, f32::MAX, 200.0),
        }),
        ..PointRecipe::new(EffectAnchor::frame(0, Vec3::ZERO), points.into())
    }
}

impl EffectBehavior for Shiva {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            // Random bit 0x100 selects the program; a coin flip draws it with the same odds.
            self.alternate = context.random.random_bool(0.5);
        }
        let sparks = (110..170)
            .contains(&age)
            .then(|| sparks(&mut context.random));
        let mut effect = context.branch(None, 0);
        if let Some(sparks) = sparks {
            // The screen points draw as 2 by 2 window pixels: one logical pixel.
            effect.start(EffectOperation::Points(sparks))?;
        }
        if age == 0 {
            // Native center offset 5000 converts to 50 world units along the captured heading.
            effect.start(EffectOperation::CaptureFrame(FrameRecipe::along_z(
                0,
                EffectAnchor::INVOCATION,
                EffectAnchor::source(PointSelection::Index(0)),
                50.0,
            )))?;
            effect.start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned((0..259).map(darkness).collect()),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Mix,
            })?;
        }
        match age {
            4 => {
                let camera = if self.alternate {
                    ALTERNATE_CAMERA
                } else {
                    CAMERA
                };
                effect.start(EffectOperation::WordCamera(camera.load()?))?;
            }
            5 => {
                for sound in [612, 613, 614] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
                effect.start(EffectOperation::Field(SNOW_FIELD))?;
                effect.start(EffectOperation::Mesh(glow()))?;
            }
            34 => {
                effect.start(EffectOperation::Model(MODEL))?;
            }
            85 => {
                for sound in [615, 616] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
            }
            109 => effect.start(EffectOperation::FieldSource {
                slot: FieldSlot(0),
                anchor: EffectAnchor::model(0, PointSelection::Index(48)),
            })?,
            120 => effect.start(EffectOperation::Mesh(flash()))?,
            170 => {
                // The original group also holds sound 618 (0x26a). Its atlas
                // slot has no data, so the original player skips it silently.
                for sound in [617, 619] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
            }
            198 => effect.start(EffectOperation::RemoveModel(ModelSlot(0)))?,
            200 => {
                for sound in [620, 621, 622] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
            }
            _ => {}
        }
        if (5..170).contains(&age) {
            effect
                .birth(age - 5)
                .start(EffectOperation::ParticleBurst(SNOW))?;
        }
        for birth in births(age, 120, 10, 4) {
            effect
                .birth(birth)
                .start(EffectOperation::Mesh(flash_smoke()))?;
        }
        if (170..200).contains(&age) {
            // Each trail follows the preceding shard through visual slot 0.
            for shard in 0..4 {
                let mut body = effect.birth((age - 170) * 4 + shard);
                body.start(EffectOperation::Mesh(ICE_SHARD))?;
                body.start(EffectOperation::Trail(ICE_TRAIL))?;
            }
        }
        for (mesh, slot, x, z) in ICE_ASSEMBLIES {
            ice_assembly(&mut effect, age, mesh, slot, Vec3::new(x, 0.0, z))?;
        }
        if age == 235 {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= 255))
    }
}

/// Grows an ice assembly with smoke at a frame-local position, then breaks it apart.
///
/// `position` uses frame-local world units. The assembly publishes its pose to
/// `slot` so the breakup inherits its final placement.
fn ice_assembly(
    effect: &mut Branch<'_>,
    age: u32,
    mesh: usize,
    slot: usize,
    position: Vec3,
) -> Result<()> {
    let anchor = EffectAnchor::frame(0, position);
    if age == 200 {
        effect.start(EffectOperation::Mesh(MeshRecipe {
            anchor: anchor.clone(),
            visual: Some(VisualSlot(slot)),
            mesh: MeshAssetId(mesh),
            animation: ICE_GROWTH,
            ..MeshRecipe::DEFAULT
        }))?;
    }
    if (200..215).contains(&age) {
        effect
            .birth(age - 200)
            .start(EffectOperation::ParticleBurst(ParticleRecipe {
                sprite: SpriteRecipe {
                    anchor,
                    palettes: SpriteChoice::Fixed(3),
                    scale: SpriteScale::UniformRange {
                        min: 4.0,
                        max: Q12(24575).to_f32(),
                    },
                    assets: SpriteChoice::Fixed(SpriteAssetId(1)),
                    // The smoke keeps the upright frame's vertical axis and turns about it
                    // toward the camera, so camera pitch foreshortens it.
                    orientation: SpriteOrientation::Euler {
                        basis: SpriteBasis::Axis(BasisFrame::Anchor),
                        angles: VectorSpread::Fixed { value: Vec3::ZERO },
                        rates: VectorSpread::Fixed { value: Vec3::ZERO },
                    },
                    ..SpriteRecipe::DEFAULT
                },
                distribution: ParticleDistribution::Independent {
                    position: VectorSpread::BoxRange {
                        min: Vec3::new(-8.0, 0.0, -8.0),
                        max: Vec3::new(7.99, 0.0, 7.99),
                    },
                    velocity: VectorSpread::Fixed { value: Vec3::ZERO },
                },
                ..ParticleRecipe::DEFAULT
            }))?;
    }
    if age == 225 {
        let mut fragments = FragmentRecipe::new(mesh, 30);
        fragments.snapshot = FragmentSnapshot::Visual {
            slot: VisualSlot(slot),
        };
        fragments.motion.path = Some(
            ICE_BREAKUPS
                .get(mesh)
                .context("Shiva breakup mesh is undefined")?,
        );
        fragments.release.fade = 30;
        fragments.release.mode = FragmentFade::Additive(&BREAKUP_INTENSITY);
        effect.start(EffectOperation::Fragments(fragments))?;
    }
    Ok(())
}

/// Lists the breakup's additive intensity on each battle frame: `1 - phase / 30`.
///
/// The triangles draw semi-transparent with the additive blend and mix toward
/// black by the native fade `phase * 0x1000 / 30`.
static BREAKUP_INTENSITY: [f32; 30] = {
    let mut intensities = [0.0; 30];
    let mut phase = 0;
    while phase < 30 {
        intensities[phase] = 1.0 - Q12::ratio(phase as i32, 30).to_f32();
        phase += 1;
    }
    intensities
};

/// Moves an ice assembly's triangles along their scaled face normals and turns them with the assembly's spin.
///
/// Each face takes the compiled triangle of [`data`] whose centroid lies
/// nearest to its own. The triangle's native velocity per update is
/// `(n * -0x60) >> 12`, narrowed to 16 bits, where `n` is the integer cross
/// product `(v1 - v0) × (v2 - v1)` of its native corners. Each update first
/// adds the velocity to the centroid and then damps it by `0xe00 >> 12`, so
/// the first pose already moved. Every triangle of the assembly turns about
/// its own centroid by the assembly's angles, which start at zero and grow by
/// a random step of `-128..=127` Q12 turns per axis and update. The face
/// color comes from the record bytes `+0x10..=+0x12`, which also hold the
/// second texel pair and the third U.
#[derive(Debug)]
struct IceBreakup {
    /// Native corner positions of the compiled mesh.
    vertices: &'static [[i16; 3]],
    /// Compiled triangle records: corner byte offsets, page word, color words and texel words.
    triangles: &'static [[i16; 10]],
}

/// Lists the breakups of the four ice assemblies, indexed like their meshes.
static ICE_BREAKUPS: [IceBreakup; 4] = [
    IceBreakup {
        vertices: &data::ICE_1_VERTICES,
        triangles: &data::ICE_1_TRIANGLES,
    },
    IceBreakup {
        vertices: &data::ICE_2_VERTICES,
        triangles: &data::ICE_2_TRIANGLES,
    },
    IceBreakup {
        vertices: &data::ICE_3_VERTICES,
        triangles: &data::ICE_3_TRIANGLES,
    },
    IceBreakup {
        vertices: &data::ICE_4_VERTICES,
        triangles: &data::ICE_4_TRIANGLES,
    },
];

impl IceBreakup {
    /// Returns the native corners and record of the compiled triangle nearest to `face`.
    fn triangle(&self, face: &FragmentFace) -> Result<([IVec3; 3], &'static [i16; 10])> {
        // Bevy mesh-local positions are native (x, -y, -z) * 0.01.
        let centroid = Vec3::new(face.centroid.x, -face.centroid.y, -face.centroid.z) * 100.0;
        let mut nearest: Option<(f32, [IVec3; 3], &'static [i16; 10])> = None;
        for record in self.triangles {
            let mut corners = [IVec3::ZERO; 3];
            for (corner, offset) in corners.iter_mut().zip(&record[..3]) {
                // Corner offsets count bytes of the eight-byte vertex records.
                let vertex = self
                    .vertices
                    .get(usize::from(*offset as u16 / 8))
                    .context("Shiva breakup corner is outside its mesh")?;
                *corner = IVec3::from_array(vertex.map(i32::from));
            }
            // The original centroid divides the integer corner sum by three.
            let center = ((corners[0] + corners[1] + corners[2]) / 3).as_vec3();
            let distance = center.distance_squared(centroid);
            if nearest.as_ref().is_none_or(|(best, _, _)| distance < *best) {
                nearest = Some((distance, corners, record));
            }
        }
        let (_, corners, record) = nearest.context("Shiva breakup mesh has no triangles")?;
        Ok((corners, record))
    }
}

impl FragmentPath for IceBreakup {
    fn poses(
        &self,
        faces: &[FragmentFace],
        random: &mut SmallRng,
    ) -> Result<Vec<Vec<FragmentPose>>> {
        let step = IVec3::new(
            random.random_range(-128..128),
            random.random_range(-128..128),
            random.random_range(-128..128),
        );
        faces
            .iter()
            .map(|face| {
                let ([v0, v1, v2], _) = self.triangle(face)?;
                let mut velocity = (v1 - v0)
                    .cross(v2 - v1)
                    .to_array()
                    .map(|component| Q12(-0x60).mul_wrapping(component) as i16);
                let mut displacement = IVec3::ZERO;
                Ok((0..30)
                    .map(|phase: i32| {
                        displacement += IVec3::from_array(velocity.map(i32::from));
                        velocity =
                            velocity.map(|component| Q12(i32::from(component)).mul(0xe00) as i16);
                        FragmentPose {
                            translation: world(displacement),
                            rotation: euler_yxz(step * phase),
                            scale: Vec3::ONE,
                            darkness: 0.0,
                            texture_offset: Vec2::ZERO,
                        }
                    })
                    .collect())
            })
            .collect()
    }

    fn colors(&self, faces: &[FragmentFace]) -> Result<Option<Vec<Vec3>>> {
        faces
            .iter()
            .map(|face| {
                let (_, record) = self.triangle(face)?;
                // Words 8 and 9 hold record bytes +0x10..=+0x13; the first three are R, G and B.
                let [red, green] = (record[8] as u16).to_le_bytes();
                let [blue, _] = (record[9] as u16).to_le_bytes();
                // Display bytes modulate the texture by byte / 255, as vertex colors do.
                Ok(Vec3::new(f32::from(red), f32::from(green), f32::from(blue)) / 255.0)
            })
            .collect::<Result<Vec<_>>>()
            .map(Some)
    }
}
