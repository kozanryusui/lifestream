//! Plays Super Nova's `LENS_1` line on main counters 961..990.
//!
//! Main counter 961 starts a worker that draws six `LENS_1` sprites on each
//! of 30 battle frames. Copy `k` in `1..=6` sits at the camera-space position
//! of the world origin plus `trunc(D * k / 6)`, where `D` is the worker's
//! camera-local displacement. The copies use the fixed groups
//! `[3, 1, 2, 3, 1, 0]` at Q12 scale `12288`.
//!
//! # Motion
//!
//! `D` starts at zero with velocity `(300, -300, -300)`. After each draw the
//! velocity loses `trunc(v / 6)` per axis, then `D` adds it, so the first
//! steps are 250 and 209 per axis.
//!
//! # Color
//!
//! Every copy has raw gray `(cos(age * 34) * 128) >> 12`, which the
//! sprite renderer doubles below 128.
//!
//! # Coordinate space
//!
//! Camera-local native `(x, y, z)` (X right, Y down, Z forward) converts to a
//! Bevy camera-plane offset `(x, -y) * BATTLE_SCALE` and a forward depth
//! `z * BATTLE_SCALE`.
//!
//! # Allowed differences
//!
//! - The original overrides each copy's sprite depth with its group number.
//!   The sprites blend additively, so the order has no visible effect, and
//!   Lifestream keeps the ordinary sprite depth.

use super::{captions::gray, stage};
use lifestream_fixed::{Angle, Trig};

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    recipe::{
        EffectAnchor, EffectOperation, RadialSample, SpriteAngle, SpriteAssetId, SpriteChoice,
        SpriteColor, SpritePlayback, SpriteRecipe, SpriteSample, SpriteScale, SpriteTrack,
        TrackPlane,
    },
    BATTLE_SCALE,
};

use bevy::prelude::*;
use std::sync::Arc;

/// Identifies `LENS_1` (resource `0x11`) in the `0x5000` range of this task.
const LENS: usize = 0x5011;

/// Declares `LENS_1.SPT` (descriptor flags `0x2a39`, additive) with its four groups.
pub(super) const LENS_ASSET: EffectAsset = EffectAsset::Sprite(SpriteSource::new(
    LENS,
    "ff7/data/battle/weapon/s_nova/lens_1.s",
    SpriteTextures::Single("ff7/data/battle/lens_1.tex"),
    SpriteFrames::Range { start: 0, end: 4 },
    EffectBlend::Additive,
));

/// Defines the main counter of the first draw.
const FIRST_COUNTER: u32 = 961;

/// Defines the draw count.
const DRAWS: i32 = 30;

/// Lists the group of each copy `k = 1..=6`.
const GROUPS: [usize; 6] = [3, 1, 2, 3, 1, 0];

/// Returns the lens operations that start on a main counter.
pub(super) fn operations(counter: u32) -> Vec<EffectOperation> {
    if counter != FIRST_COUNTER {
        return Vec::new();
    }
    let mut displacements = Vec::with_capacity(DRAWS as usize);
    let (mut displacement, mut velocity) = (IVec3::ZERO, IVec3::new(300, -300, -300));
    for _ in 0..DRAWS {
        displacements.push(displacement);
        velocity -= velocity / 6;
        displacement += velocity;
    }
    let colors: Arc<[Vec4]> = (0..DRAWS)
        .map(|age| gray(i32::from(Trig::F32Trunc.cos(Angle(age * 34)).mul(128) as u8)))
        .collect();
    GROUPS
        .iter()
        .zip(1..)
        .map(|(group, copy)| {
            let samples: Arc<[SpriteSample]> = displacements
                .iter()
                .map(|displacement| {
                    // Multiplication precedes the truncating division.
                    let offset = *displacement * copy / 6;
                    SpriteSample {
                        // Native camera Y points down; the Bevy camera plane's Y points up.
                        offset: Vec2::new(offset.x as f32, -offset.y as f32) * BATTLE_SCALE,
                        scale: Vec2::ONE,
                        roll: 0.0,
                        radial: RadialSample::Depth {
                            distance: offset.z as f32 * BATTLE_SCALE,
                        },
                    }
                })
                .collect();
            EffectOperation::Sprite(SpriteRecipe {
                assets: SpriteChoice::Fixed(SpriteAssetId(LENS)),
                playback: SpritePlayback::Hold {
                    frame: SpriteChoice::Fixed(*group),
                    ticks: DRAWS as u16,
                },
                color: SpriteColor::Track(colors.clone()),
                anchor: EffectAnchor::frame(stage::FRAME, Vec3::ZERO),
                // Q12 scale 12288 is 3.
                scale: SpriteScale::uniform(3.0),
                track: Some(Arc::new(SpriteTrack {
                    samples,
                    orientation: SpriteAngle::Fixed { angle: 0.0 },
                    plane: TrackPlane::Camera,
                })),
                ..SpriteRecipe::DEFAULT
            })
        })
        .collect()
}
