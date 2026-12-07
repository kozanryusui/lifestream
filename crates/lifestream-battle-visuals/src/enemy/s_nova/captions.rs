//! Plays Super Nova's `TENDOU` and `NAME_1` captions and the growing `GALAXY_1` mesh.
//!
//! | Main counter | Element |
//! | --- | --- |
//! | 111..=170 | `TENDOU_1` group 0 at camera-local `(0, 400 - 20 * age, 4000)`; plays sound `0x2d4` on channel 1 at 111. |
//! | 326..=460 | `GALAXY_1` at native `(0, 0, -20000)`, turning and growing; plays sound `0x28c` on channel 3 at 326 and `0x132` on channel 1 at 341. |
//! | 501, 566, 716, 1078, 1168 (+0..=29) | `NAME_1` group 0, 1, 2, 3 or 4 at camera-local `(500, 200, 4000)`, Q12 scale `0x800`. |
//!
//! # Coordinate space
//!
//! Caption points are camera-local native units: X right, Y down and Z
//! forward. They convert to Bevy camera-local `(x, -y, -z) * BATTLE_SCALE`,
//! so the captions keep their screen position while the camera moves. The
//! galaxy point is a native world point that converts to Bevy
//! `(x, -y, -z) * BATTLE_SCALE` in the world-origin frame.
//!
//! # Colors
//!
//! A caption's raw gray `g` displays as `min(2 * g, 255) / 255`:
//!
//! - `TENDOU_1`: `g = min(128, (sin(age * 34) * 128) >> 12)`.
//! - `NAME_1`: `g = min(128, (sin(age * 68) * 512) >> 12)`.
//!
//! `GALAXY_1` keeps its source vertex colors (RGB control 255).
//!
//! # Galaxy rotation
//!
//! The galaxy turns by global Euler `A = (0x100 - 3 * age, 0, 2 * age)` times
//! its own Euler `B = (0, -8 * age, 0x800)`, then scales uniformly by Q12
//! `trunc(min(age, 90) * 0x6000 / 90)`.
//!
//! # Allowed differences
//!
//! - Before each `NAME_1` draw the original sets a pending screen primitive
//!   mode that the caption draw does not read; the persistent atlas field of
//!   the cosmos replaces it before any other consumer (category a:
//!   shared-buffer state). Lifestream has no such pending mode.

use super::stage;
use crate::native::world;
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    recipe::{
        AnchorSource, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId, MeshRecipe,
        MeshSample, RadialSample, SoundRecipe, SoundVoice, SpriteAngle, SpriteAssetId,
        SpriteChoice, SpriteColor, SpritePlayback, SpriteRecipe, SpriteSample, SpriteScale,
        SpriteTrack, TrackPlane,
    },
    BATTLE_SCALE,
};

use bevy::prelude::*;
use lifestream_types::SoundChannel;
use std::sync::Arc;

const TENDOU_SOUND: u16 = 0x2d4;
const GALAXY_SOUND: u16 = 0x28c;
const GALAXY_SECOND_SOUND: u16 = 0x132;

/// Identifies the `NAME_1` bank by its resource number `0x2e`.
const NAME: usize = 0x2e;

/// Identifies the `GALAXY_1` mesh by its resource number `0x2f`.
const GALAXY: usize = 0x2f;

/// Identifies the `TENDOU_1` bank by its resource number `0x31`.
const TENDOU: usize = 0x31;

/// Declares `TENDOU_1.SPT` (descriptor flags `0x6a39`, additive) with its single group.
pub(super) const TENDOU_ASSET: EffectAsset = EffectAsset::Sprite(SpriteSource::new(
    TENDOU,
    "ff7/data/battle/tendou_1.s",
    SpriteTextures::Single("ff7/data/battle/tendou_1.tex"),
    SpriteFrames::Range { start: 0, end: 1 },
    EffectBlend::Additive,
));

/// Declares `NAME_1.SPT` (descriptor flags `0x2a39`, additive) with its five groups.
pub(super) const NAME_ASSET: EffectAsset = EffectAsset::Sprite(SpriteSource::new(
    NAME,
    "ff7/data/battle/name_1.s",
    SpriteTextures::Single("ff7/data/battle/name_1.tex"),
    SpriteFrames::Range { start: 0, end: 5 },
    EffectBlend::Additive,
));

/// Declares `GALAXY_1` (descriptor flags `0x00b1`, additive) with descriptor multiplier 50.
pub(super) const GALAXY_ASSET: EffectAsset = EffectAsset::Mesh(MeshSource {
    scale: 50.0,
    ..MeshSource::new(
        GALAXY,
        "ff7/data/battle/galaxy_1.rsd",
        MeshBlend::Fixed(EffectBlend::Additive),
    )
});

/// Defines the `TENDOU_1` draws.
const TENDOU_DRAWS: i32 = 60;

/// Defines the `NAME_1` draws.
const NAME_DRAWS: i32 = 30;

/// Defines the `GALAXY_1` draws.
const GALAXY_DRAWS: i32 = 135;

/// Lists the main counters of the `NAME_1` captions; the index selects the group.
const NAME_COUNTERS: [u32; 5] = [501, 566, 716, 1078, 1168];

/// Returns the caption and galaxy operations that start on a main counter.
pub(super) fn operations(counter: u32) -> Vec<EffectOperation> {
    match counter {
        111 => vec![
            EffectOperation::Sound {
                voice: SoundVoice::Channel(SoundChannel::Channel1),
                recipe: SoundRecipe::center(TENDOU_SOUND),
            },
            EffectOperation::Sprite(tendou()),
        ],
        326 => vec![
            EffectOperation::Sound {
                voice: SoundVoice::Channel(SoundChannel::Channel3),
                recipe: SoundRecipe::center(GALAXY_SOUND),
            },
            EffectOperation::Mesh(galaxy()),
        ],
        341 => vec![EffectOperation::Sound {
            voice: SoundVoice::Channel(SoundChannel::Channel1),
            recipe: SoundRecipe::center(GALAXY_SECOND_SOUND),
        }],
        _ => NAME_COUNTERS
            .iter()
            .position(|start| *start == counter)
            .map(|group| vec![EffectOperation::Sprite(name(group))])
            .unwrap_or_default(),
    }
}

/// Converts a raw sprite gray to an opaque display color with [`color::modulation`].
pub(super) fn gray(raw: i32) -> Vec4 {
    Vec3::splat(color::modulation(raw)).extend(1.0)
}

/// Builds a sprite that holds group `group` of bank `bank` at a camera-local native point.
///
/// `offsets` lists each draw's native camera-local X/Y displacement from
/// `point`, `colors` each draw's display color and `scale` the Q12 scale.
/// Both lists hold one entry per draw.
pub(super) fn camera_sprite(
    bank: usize,
    group: usize,
    point: IVec3,
    scale: i32,
    offsets: Vec<IVec2>,
    colors: Vec<Vec4>,
) -> SpriteRecipe {
    let samples: Vec<SpriteSample> = offsets
        .iter()
        .map(|offset| SpriteSample {
            // Native camera Y points down; the Bevy camera plane's Y points up.
            offset: Vec2::new(offset.x as f32, -offset.y as f32) * BATTLE_SCALE,
            scale: Vec2::ONE,
            roll: 0.0,
            radial: RadialSample::Offset { distance: 0.0 },
        })
        .collect();
    SpriteRecipe {
        assets: SpriteChoice::Fixed(SpriteAssetId(bank)),
        playback: SpritePlayback::Hold {
            frame: SpriteChoice::Fixed(group),
            ticks: samples.len() as u16,
        },
        color: SpriteColor::Track(colors.into()),
        anchor: EffectAnchor {
            source: AnchorSource::View {
                point: world(point),
            },
            ..EffectAnchor::INVOCATION
        },
        scale: SpriteScale::uniform(Q12(scale).to_f32()),
        track: Some(Arc::new(SpriteTrack {
            samples: samples.into(),
            orientation: SpriteAngle::Fixed { angle: 0.0 },
            plane: TrackPlane::Camera,
        })),
        ..SpriteRecipe::DEFAULT
    }
}

/// Builds the `TENDOU_1` caption, which moves up by native 20 after each draw.
fn tendou() -> SpriteRecipe {
    camera_sprite(
        TENDOU,
        0,
        IVec3::new(0, 400, 4000),
        0x1000,
        (0..TENDOU_DRAWS)
            .map(|age| IVec2::new(0, -20 * age))
            .collect(),
        (0..TENDOU_DRAWS)
            .map(|age| gray(Trig::F32Trunc.sin(Angle(age * 34)).mul(128)))
            .collect(),
    )
}

/// Builds the `NAME_1` caption that holds group `group`.
fn name(group: usize) -> SpriteRecipe {
    camera_sprite(
        NAME,
        group,
        IVec3::new(500, 200, 4000),
        0x800,
        vec![IVec2::ZERO; NAME_DRAWS as usize],
        (0..NAME_DRAWS)
            .map(|age| gray(Trig::F32Trunc.sin(Angle(age * 68)).mul(512)))
            .collect(),
    )
}

/// Builds the turning and growing `GALAXY_1` mesh at native `(0, 0, -20000)`.
fn galaxy() -> MeshRecipe {
    let samples: Vec<MeshSample> = (0..GALAXY_DRAWS)
        .map(|age| {
            let global = euler_yxz(IVec3::new(0x100 - 3 * age, 0, 2 * age));
            let own = euler_yxz(IVec3::new(0, -8 * age, 0x800));
            let scale = age.min(90) * 0x6000 / 90;
            MeshSample {
                transform: Transform {
                    // Native (0, 0, -20000) converts to Bevy (0, 0, 20000) * BATTLE_SCALE.
                    translation: Vec3::new(0.0, 0.0, 20000.0) * BATTLE_SCALE,
                    rotation: global * own,
                    scale: Vec3::splat(Q12(scale).to_f32()),
                },
                ..MeshSample::IDENTITY
            }
        })
        .collect();
    MeshRecipe {
        mesh: MeshAssetId(GALAXY),
        anchor: EffectAnchor::frame(stage::FRAME, Vec3::ZERO),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}
