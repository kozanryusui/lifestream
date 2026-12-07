//! Defines Clear Tranquil's water domes, converging light lines and spray.
//!
//! [`ClearTranquil`] runs a timeline for the whole invocation. At age 60 every
//! result recipient gets a branch that grows the water meshes, births the light
//! lines and later sprays water drops. The results of all recipients appear
//! together at age 100. The actor stream owns Yuffie's motion.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 60 | Captures each recipient's attachment point, starts its `SUIKYU` and `JIMEN` meshes and plays sound `0x130` at the stereo center. |
//! | 61..=80 | Births `trunc((20 - n) / 4) + 1` light lines at each recipient on frame `n` of the branch, 65 in total. |
//! | 96 | Births 32 `SHISUI` drops at each recipient. |
//! | 100 | Reveals every result and plays sound `0x6c` at the stereo center. |
//! | 110 | Ends the effect. |
//!
//! # Water meshes
//!
//! `SUIKYU.RSD` and `JIMEN.RSD` at descriptor multiplier `25` draw for 40 frames
//! at the recipient's X/Z and native height `-3`, in world axes without
//! rotation. Their Q12 scale is `e * age`, where `e = min(extent / 2, 800)` and
//! `extent` is the recipient's native extent. A black tint sets the control byte
//! to `255 - floor(100 * age / 16)`, so the source color fades from full at age
//! 0 to `12 / 255` at age 39.
//!
//! # Light lines
//!
//! Each line has a random native pitch and yaw. On its frame `a` it draws an
//! additive one-pixel line along its local Z axis from native distance
//! `(10 - a) * 600`, colored black, to `(10 - a) * 200`, colored raw
//! `(0, 128, 128)`. It lives for ten frames.
//!
//! # Drops
//!
//! The drops leave the captured point in sixteen directions of a horizontal
//! circle, with native speed `200` per frame. Each half of the drops turns its
//! circle by native roll `-0x200` or `+0x200` of `0x1000` per turn. A drop draws
//! the one-group `SHISUI` bank at Q12 scale `0x800` with raw grey
//! `128 - 8 * age` for 14 frames; the sprite path doubles grey values below
//! `128` and draws `128` as full white. The original nominal lifetime is 16
//! frames, but the drops disappear when the effect ends at age 110.
//!
//! Native `(x, y, z)` converts to Bevy `(x, -y, -z) * 0.01`; native speed per
//! frame converts to Bevy units per second by `* 0.01 * 15`.
//!

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::color;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorSlot, EffectAnchor, EffectOperation, LinePath, LineRecipe, LineSegment, LineVertex,
        MeshAnimation, MeshAssetId, MeshRecipe, MeshSample, ParticleDistribution, ParticleRecipe,
        PointSelection, SoundRecipe, SpriteAssetId, SpriteChoice, SpriteColor, SpritePlayback,
        SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::sync::Arc;

const WATER_SOUND: u16 = 0x130;
const REVEAL_SOUND: u16 = 0x6c;

/// Declares the water meshes, the drop bank and the dispatch entry.
pub(crate) static CLEAR_TRANQUIL: EffectScript = EffectScript {
    name: "clear-tranquil",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            texture_directory: Some("ff7/data/battle/limit2/meikyo"),
            // Native descriptor multiplier 0x0019 precedes world-unit conversion.
            scale: 25.0,
            ..MeshSource::new(
                SUIKYU,
                "ff7/data/battle/suikyu.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            texture_directory: Some("ff7/data/battle/limit2/meikyo"),
            scale: 25.0,
            ..MeshSource::new(
                JIMEN,
                "ff7/data/battle/jimen.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Sprite(SpriteSource::new(
            SHISUI,
            "ff7/data/battle/shisui.s",
            SpriteTextures::Single("ff7/data/battle/shisui.tex"),
            SpriteFrames::Range { start: 0, end: 1 },
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&ClearTranquil),
};

/// Grows the water meshes, births lines and drops at each recipient and reveals every result.
#[derive(Clone, Copy)]
struct ClearTranquil;

/// Identifies the `SUIKYU` water dome mesh.
const SUIKYU: usize = 0;

/// Identifies the `JIMEN` ground mesh.
const JIMEN: usize = 1;

/// Identifies the `SHISUI` drop bank.
const SHISUI: usize = 2;

/// Defines the age that starts the recipient branches.
const BRANCH_AGE: u32 = 60;

/// Defines the number of branch frames that birth light lines.
const LINE_FRAMES: u32 = 20;

/// Defines the light line lifetime in battle frames.
const LINE_TICKS: u16 = 10;

/// Defines the age of the first drop frame: the drops are born at age 95 and first drawn on the next frame.
const DROP_AGE: u32 = 96;

/// Defines the number of drop frames that the effect draws before it ends.
const DROP_TICKS: usize = 14;

/// Defines the age that reveals every result.
const RESULT_AGE: u32 = 100;

/// Defines the age that ends the effect.
const RETURN_AGE: u32 = 110;

/// Defines the water mesh lifetime in battle frames.
const MESH_TICKS: u16 = 40;

/// Lists the drop colors: raw grey `128 - 8 * age`.
const DROP_COLORS: [Vec4; DROP_TICKS] = drop_colors();

/// Builds the drop color list.
const fn drop_colors() -> [Vec4; DROP_TICKS] {
    let mut colors = [Vec4::ONE; DROP_TICKS];
    let mut age = 1;
    while age < DROP_TICKS {
        let level = color::modulation((128 - 8 * age) as i32);
        colors[age] = Vec4::new(level, level, level, 1.0);
        age += 1;
    }
    colors
}

/// Returns the water mesh sample for an age: Q12 scale `e * age` and control `255 - floor(100 * age / 16)`.
///
/// `e = min(extent / 2, 800)` for the recipient's native extent.
fn water(e: i32, age: u16) -> MeshSample {
    MeshSample {
        // Native height -3 converts to Bevy +0.03.
        transform: Transform::from_translation(Vec3::new(0.0, 0.03, 0.0))
            .with_scale(Vec3::splat(Q12(e * i32::from(age)).to_f32())),
        display_mix: color::keep(color::inverse_level(i32::from(age) * 100)),
        ..MeshSample::IDENTITY
    }
}

impl ClearTranquil {
    /// Starts both water meshes for a recipient branch.
    fn water(context: &mut EffectContext, recipient: usize) -> Result<()> {
        // Native sizes are world extents times 100; the halved size caps at 800.
        let extent = context
            .recipient_points
            .get(recipient)
            .cloned()
            .flatten()
            .map_or(0, |point| (point.extent / BATTLE_SCALE).round() as i32);
        let e = (extent / 2).min(800);
        let samples: Vec<_> = (0..MESH_TICKS).map(|age| water(e, age)).collect();
        let mut branch = context.branch(Some(recipient), 0);
        for mesh in [SUIKYU, JIMEN] {
            branch.start(EffectOperation::Mesh(MeshRecipe {
                mesh: MeshAssetId(mesh),
                anchor: EffectAnchor::saved(0).ground(),
                animation: MeshAnimation::Samples(samples.clone().into()),
                ..MeshRecipe::DEFAULT
            }))?;
        }
        Ok(())
    }

    /// Returns a cyan light line with a random native pitch and yaw.
    fn line(context: &mut EffectContext) -> LineSegment {
        let pitch = context.random.random_range(0..0x1000_u16) as f32 * Angle::RADIANS_PER_UNIT;
        let yaw = context.random.random_range(0..0x1000_u16) as f32 * Angle::RADIANS_PER_UNIT;
        // The native local Z axis turned by pitch and yaw; Bevy negates Y and Z.
        let direction = Vec3::new(
            yaw.sin() * pitch.cos(),
            pitch.sin(),
            -yaw.cos() * pitch.cos(),
        );
        // Lines draw raw RGB (0, 128, 128) without doubling.
        converging_line(direction, 600.0, color::flat_rgb(IVec3::new(0, 128, 128)))
    }

    /// Starts the 32 drops of a recipient branch.
    fn drops(context: &mut EffectContext, recipient: usize) -> Result<()> {
        let mut branch = context.branch(Some(recipient), 0);
        for (half, roll) in [-0x200, 0x200].into_iter().enumerate() {
            let roll = Angle(roll).radians();
            for step in 0..16_u32 {
                let angle = (step * 0x100) as f32 * Angle::RADIANS_PER_UNIT;
                // Native velocity (200 sin, 0, 200 cos) turns by the roll around native Z.
                let native = Vec3::new(
                    200.0 * angle.sin() * roll.cos(),
                    200.0 * angle.sin() * roll.sin(),
                    200.0 * angle.cos(),
                );
                // Bevy negates Y and Z; native units per frame convert by 0.01 * 15 per second.
                let velocity = Vec3::new(native.x, -native.y, -native.z) * 0.15;
                branch
                    .birth(half as u32 * 16 + step)
                    .start(EffectOperation::ParticleBurst(ParticleRecipe {
                        sprite: SpriteRecipe {
                            assets: SpriteChoice::Fixed(SpriteAssetId(SHISUI)),
                            playback: SpritePlayback::Hold {
                                frame: SpriteChoice::Fixed(0),
                                ticks: DROP_TICKS as u16,
                            },
                            color: SpriteColor::Steps(&DROP_COLORS),
                            anchor: EffectAnchor::saved(0).unshifted(),
                            // Native Q12 scale 0x800 is 0.5.
                            scale: SpriteScale::uniform(0.5),
                            ..SpriteRecipe::DEFAULT
                        },
                        distribution: ParticleDistribution::Independent {
                            position: VectorSpread::Fixed { value: Vec3::ZERO },
                            velocity: VectorSpread::Fixed { value: velocity },
                        },
                        ..ParticleRecipe::DEFAULT
                    }))?;
            }
        }
        Ok(())
    }
}

/// Returns a ten-frame line along a Bevy unit `direction` that converges on its origin.
///
/// On frame `a` the line runs from native distance `(10 - a) * outer`, colored
/// black, to `(10 - a) * 200`, colored `color`.
pub(super) fn converging_line(direction: Vec3, outer: f32, color: Vec3) -> LineSegment {
    let frames: Arc<[[LineVertex; 2]]> = (0..LINE_TICKS)
        .map(|age| {
            // Native distances convert by 0.01 to world units.
            let scale = f32::from(10 - age) * BATTLE_SCALE;
            [
                LineVertex {
                    position: direction * outer * scale,
                    color: Vec3::ZERO,
                },
                LineVertex {
                    position: direction * 200.0 * scale,
                    color,
                },
            ]
        })
        .collect();
    LineSegment {
        delay: 0,
        path: LinePath::Samples(frames),
    }
}

impl EffectBehavior for ClearTranquil {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == BRANCH_AGE {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe::center(WATER_SOUND)))?;
            for recipient in 0..context.recipients {
                context
                    .branch(Some(recipient), 0)
                    .start(EffectOperation::CaptureAnchor {
                        slot: AnchorSlot(0),
                        anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                    })?;
                Self::water(context, recipient)?;
            }
        }
        // Lines born on branch frame n first draw on the next frame.
        if let Some(frame) = age
            .checked_sub(BRANCH_AGE + 1)
            .filter(|frame| *frame < LINE_FRAMES)
        {
            // Earlier frames birth trunc((20 - m) / 4) + 1 lines each.
            let first: u32 = (0..frame).map(|m| (LINE_FRAMES - m) / 4 + 1).sum();
            let count = (LINE_FRAMES - frame) / 4 + 1;
            for recipient in 0..context.recipients {
                let lines: Vec<_> = (0..count).map(|_| Self::line(context)).collect();
                context
                    .branch(Some(recipient), first)
                    .start(EffectOperation::Lines(LineRecipe::new(
                        EffectAnchor::saved(0),
                        lines.into(),
                    )))?;
            }
        }
        if age == DROP_AGE {
            for recipient in 0..context.recipients {
                Self::drops(context, recipient)?;
            }
        }
        if age == RESULT_AGE {
            context.reveal_recipients()?;
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe::center(REVEAL_SOUND)))?;
        }
        Ok(Flow::until(age >= RETURN_AGE))
    }
}
