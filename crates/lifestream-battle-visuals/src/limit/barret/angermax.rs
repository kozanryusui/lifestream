//! Defines Angermax's (Ungarmax) muzzle flashes, impact flashes and sparks.
//!
//! [`Angermax`] fires a shot for each result occurrence, up to 18, at fixed
//! ages. Each shot draws the muzzle flash at the acting actor's weapon for a
//! single frame and starts an impact at a jittered point on the occurrence's
//! actor, then reveals that occurrence.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 8 | Starts the loop of sound `0x111` at the acting actor. |
//! | 8, 10, ..., 18, 22, ..., 32, 35, ..., 45 | Fires shot n: muzzle flash, impact, sound `0xf` and reveal of occurrence n. |
//! | After the last shot | The next shot age, or age 46 after eighteen shots, stops sound `0x111`. |
//! | 46..=49 | Draws the last sparks, then ends the effect. |
//!
//! Each impact draws the `A_MAX` disc for a single frame, plays the eight-frame
//! `A_MAX` sprite and births 15 sparks that fly for five frames.
//!
//! # Differences from the original
//!
//! - The original muzzle meshes mirror native Z. Both meshes are symmetric in
//!   Z, so Lifestream draws them unmirrored.

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, QuadSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorRadial, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe, FrameSlot,
        MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample, PointSelection,
        SoundRecipe, SoundVoice, SpriteAssetId, SpriteChoice, SpriteRecipe, SpriteScale,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_render::model::ModelDepth;

use anyhow::Result;
use bevy::prelude::*;
use lifestream_types::SoundChannel;
use rand::RngExt;
use std::{f32::consts::FRAC_PI_2, sync::Arc};

const FIRING_LOOP_SOUND: u16 = 0x111;
const IMPACT_SOUND: u16 = 0xf;

/// Declares the impact disc, the muzzle meshes, the spark quad, the impact bank and the dispatch entry.
pub(crate) static ANGERMAX: EffectScript = EffectScript {
    name: "angermax",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 200 precedes world-unit conversion.
            scale: 200.0,
            ..MeshSource::new(
                0,
                "ff7/data/battle/a_max.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            ..MeshSource::new(
                1,
                "ff7/data/battle/oita.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                2,
                "ff7/data/battle/limit/a_max/jo_fir.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        // A white unit quad draws the two-pixel sparks.
        EffectAsset::Quad(QuadSource {
            asset: MeshAssetId(3),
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
            "ff7/data/battle/a_max.s",
            SpriteTextures::Single("ff7/data/battle/a_max.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&ANGERMAX_START),
};

/// Supplies the state cloned at each Angermax invocation.
static ANGERMAX_START: Angermax = Angermax { sparks: Vec::new() };

/// Fires the shots and moves their sparks.
#[derive(Clone)]
struct Angermax {
    /// Invocation-owned sparks in birth order, removed after their last draw.
    sparks: Vec<Spark>,
}

/// Retains a spark's motion between its draws.
#[derive(Clone)]
struct Spark {
    /// Occurrence index whose impact frame anchors the spark.
    recipient: usize,
    /// Invocation-owned spark age in battle frames, drawn for ages 0 through 4.
    age: u32,
    /// Displacement from the impact point in Bevy world units.
    offset: Vec3,
    /// Velocity in Bevy world units per battle frame.
    velocity: Vec3,
    /// Normalized display RGB: red 1, green chosen at birth, blue 0.
    color: Vec3,
}

/// Lists the shot ages; shot n reveals occurrence n.
const SHOTS: [u32; 18] = [
    8, 10, 12, 14, 16, 18, 22, 24, 26, 28, 30, 32, 35, 37, 39, 41, 43, 45,
];

/// Defines the first age that can end the effect, after the last shot.
const RETURN_AGE: u32 = 46;

/// Identifies the impact frame slot in each occurrence branch.
const IMPACT_FRAME: usize = 0;

/// Identifies the weapon frame slot.
const WEAPON_FRAME: usize = 1;

/// Defines the spark view depth: native 8 * 512 = 4096 units are 40.96 world units.
const SPARK_DEPTH: f32 = 4096.0 * BATTLE_SCALE;

/// Defines the spark size: two logical pixels of 8 native units at [`SPARK_DEPTH`].
const SPARK_SIZE: f32 = 2.0 * 8.0 * BATTLE_SCALE;

impl EffectBehavior for Angermax {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == SHOTS[0] {
            context.branch(None, 0).start(EffectOperation::Sound {
                voice: SoundVoice::Loop,
                recipe: SoundRecipe::at(
                    FIRING_LOOP_SOUND,
                    EffectAnchor::source(PointSelection::Index(0)),
                ),
            })?;
        }
        // Sparks born on earlier frames move before this frame's draw.
        for spark in &mut self.sparks {
            spark.age += 1;
            spark.offset += spark.velocity;
            // Native damping multiplies velocity by 0xe00 / 0x1000; native gravity +10 per frame points down.
            spark.velocity =
                spark.velocity * Q12(0xe00).to_f32() - Vec3::new(0.0, 10.0 * BATTLE_SCALE, 0.0);
        }
        self.sparks.retain(|spark| spark.age < 5);
        // The list terminator after the last occurrence stops the shot sound; a
        // full list ends on the timing word that follows the eighteenth shot.
        if age == SHOTS.get(context.recipients).copied().unwrap_or(RETURN_AGE) {
            context
                .branch(None, 0)
                .start(EffectOperation::StopSound(SoundChannel::Channel1))?;
        }
        if let Some(shot) = SHOTS.iter().position(|shot| *shot == age) {
            if shot < context.recipients {
                self.shot(context, shot)?;
            }
        }
        for spark in &self.sparks {
            // The spark color mixes toward black by age / 5.
            let color = spark.color * (1.0 - spark.age as f32 / 5.0);
            context
                .branch(Some(spark.recipient), 0)
                .start(EffectOperation::Mesh(MeshRecipe {
                    mesh: MeshAssetId(3),
                    anchor: EffectAnchor::frame(IMPACT_FRAME, spark.offset),
                    animation: MeshAnimation::Samples(Arc::from([MeshSample {
                        transform: Transform::from_scale(Vec3::new(SPARK_SIZE, SPARK_SIZE, 1.0)),
                        display_mix: color.extend(1.0),
                        ..MeshSample::IDENTITY
                    }])),
                    motion: Some(MeshMotion::ViewDepth(SPARK_DEPTH)),
                    ..MeshRecipe::DEFAULT
                }))?;
        }
        // The sparks of the last shot keep drawing after the shots end.
        Ok(Flow::until(age >= RETURN_AGE && self.sparks.is_empty()))
    }
}

impl Angermax {
    /// Draws the muzzle flash, starts the impact on occurrence `shot` and reveals it.
    ///
    /// The impact point jitters by `random % (2 * h) - h` native units on each
    /// axis with `h = size / 2` for the recipient's native size (world extent
    /// times 100), and the disc moves toward the camera by the size.
    fn shot(&mut self, context: &mut EffectContext, shot: usize) -> Result<()> {
        let size = context
            .recipient_points
            .get(shot)
            .and_then(|point| point.as_ref())
            .map_or(0, |point| (point.extent / BATTLE_SCALE).round() as i32);
        let half = size / 2;
        let mut jitter = || {
            if half > 0 {
                context.random.random_range(-half..half) as f32
            } else {
                0.0
            }
        };
        let jitter = Vec3::new(jitter(), jitter(), jitter()) * BATTLE_SCALE;
        let mut branch = context.branch(Some(shot), 0);
        branch.start(EffectOperation::CaptureFrame(FrameRecipe {
            slot: FrameSlot(WEAPON_FRAME),
            origin: EffectAnchor::source(PointSelection::Weapon),
            axes: Vec3::ONE,
            heading: FrameHeading::Point,
            offset: Vec3::ZERO,
            reach: None,
            floor: false,
        }))?;
        // The muzzle's native local frames turn mesh +Y onto weapon -Z, scale by 3 and
        // move 150 units along -Z (`JO_FIR`), or turn around Y by a quarter turn,
        // scale by 0.25 and move 650 units along -Z (`OITA`). Native -Z is Bevy +Z,
        // and a native Y turn is a Bevy Y turn in the opposite direction.
        for (mesh, rotation, scale, distance) in [
            (2, Quat::from_rotation_x(-FRAC_PI_2), 3.0, 150.0),
            (1, Quat::from_rotation_y(-FRAC_PI_2), 0.25, 650.0),
        ] {
            branch.start(EffectOperation::Mesh(MeshRecipe {
                mesh: MeshAssetId(mesh),
                anchor: EffectAnchor::frame(
                    WEAPON_FRAME,
                    Vec3::new(0.0, 0.0, distance * BATTLE_SCALE),
                ),
                animation: MeshAnimation::Samples(Arc::from([MeshSample {
                    transform: Transform {
                        rotation,
                        scale: Vec3::splat(scale),
                        ..Transform::IDENTITY
                    },
                    ..MeshSample::IDENTITY
                }])),
                ..MeshRecipe::DEFAULT
            }))?;
        }
        branch.start(EffectOperation::CaptureFrame(FrameRecipe {
            slot: FrameSlot(IMPACT_FRAME),
            origin: EffectAnchor::recipient(PointSelection::Attachment(0)),
            axes: Vec3::ONE,
            heading: FrameHeading::Axis {
                toward: EffectAnchor::recipient(PointSelection::Attachment(0)),
                axis: Vec3::Z,
            },
            offset: jitter,
            reach: None,
            floor: false,
        }))?;
        // Native Q12 scale 0x800 halves the disc; it draws for a single frame.
        branch.start(EffectOperation::Mesh(MeshRecipe {
            mesh: MeshAssetId(0),
            anchor: EffectAnchor::frame(IMPACT_FRAME, Vec3::ZERO),
            animation: MeshAnimation::Samples(Arc::from([MeshSample {
                transform: Transform::from_scale(Vec3::splat(0.5)),
                radial: -(size as f32) * BATTLE_SCALE,
                ..MeshSample::IDENTITY
            }])),
            motion: Some(MeshMotion::Camera),
            ..MeshRecipe::DEFAULT
        }))?;
        branch.start(EffectOperation::Sprite(SpriteRecipe {
            assets: SpriteChoice::Fixed(SpriteAssetId(0)),
            anchor: EffectAnchor {
                radial: AnchorRadial::Fixed {
                    distance: -(size as f32) * BATTLE_SCALE,
                },
                ..EffectAnchor::frame(IMPACT_FRAME, Vec3::ZERO)
            },
            // Native Q12 scale 0x2000 is 2.0.
            scale: SpriteScale::uniform(2.0),
            ..SpriteRecipe::DEFAULT
        }))?;
        branch.start(EffectOperation::Sound {
            voice: SoundVoice::Channel(SoundChannel::Channel2),
            recipe: SoundRecipe::at(
                IMPACT_SOUND,
                EffectAnchor::recipient(PointSelection::Attachment(0)),
            ),
        })?;
        branch.start(EffectOperation::RevealRecipient)?;
        let facing = context
            .source
            .as_ref()
            .map_or(Quat::IDENTITY, |source| source.rotation);
        for _ in 0..15 {
            let green = context.random.random_range(0..256) as f32 / 255.0;
            let pitch = context.random.random_range(0..0x1000) as f32 * Angle::RADIANS_PER_UNIT;
            let roll = context.random.random_range(0x300..0x400) as f32 * Angle::RADIANS_PER_UNIT;
            let speed = context.random.random_range(300..500) as f32;
            // Native Ry(actor yaw - 0x400) * Rx(pitch) * Rz(roll) applied to (speed, 0, 0)
            // converts to Bevy facing * Ry(quarter turn) * Rx(pitch) * Rz(-roll) applied to
            // (speed, 0, 0); native units per frame convert by 0.01 to world units per frame.
            let velocity = facing
                * Quat::from_rotation_y(FRAC_PI_2)
                * Quat::from_rotation_x(pitch)
                * Quat::from_rotation_z(-roll)
                * Vec3::new(speed * BATTLE_SCALE, 0.0, 0.0);
            self.sparks.push(Spark {
                recipient: shot,
                age: 0,
                offset: Vec3::ZERO,
                velocity,
                color: Vec3::new(1.0, green, 0.0),
            });
        }
        Ok(())
    }
}
