//! Plays Super Nova's closing `NOVA` sprites and mesh, sounds and stage fade from main counter 1648.
//!
//! | Element | Resource | Camera-local point | Turn per draw | Q12 scale | Color |
//! | --- | --- | --- | --- | --- | --- |
//! | `NOVA_1` group 0 | `0x22` | `(0, 0, 6000)` | none | `0x1000` | gray of the fade |
//! | `NOVA_2` group 0, first copy | `0x23` | `(0, 0, 6000)` | Z `+8` | `0x1800` | gray of the previous draw's fade |
//! | `NOVA_2` group 0, second copy | `0x23` | `(0, 0, 6000)` | Z `-8` | `0x1800` | gray of the fade |
//! | `NOVA_3` mesh | `0x24` | `(0, 0, 4000)` | Z `+4` | `(0x3000, 0x3000, 0x7f00)` | RGB control of the fade, black tint |
//!
//! Each worker has 70 callback ages, 0..=69. The main counter's cleanup on
//! 1717 releases the effect resources before the age-69 callbacks run, so the
//! sprites and the mesh draw on ages 0..=68 (69 draws). The fade is `128` for
//! ages below 60, then `(cos((age - 60) * 102) * 128) >> 12`. A sprite's
//! raw gray `g` displays as `min(2 * g, 255) / 255`; the mesh expands the
//! same raw value to RGB control `k` and keeps `k / 255` of its source color,
//! mixing the rest toward the packed tint, which is black.
//!
//! The paired `NOVA_2` request keeps its color between draws: the second copy
//! writes the current fade, so the first copy shows the fade of the previous
//! draw and `128` on age 0.
//!
//! Main counter 1648 also plays sound `0` (stop) and `0x2b0` on channel 2 and
//! `0x2e6` as the default effect sound, sets the stage color to black and
//! requests stage fade `0x1000` over one frame. Main counter 1717 requests
//! stage fade `0` over 30 frames and ends the stage hiding, so the arena returns
//! from black on frames 1718..=1747.
//!
//! # Coordinate space
//!
//! The transforms are camera-local and do not compose the battle view: native
//! camera-local `(x, y, z)` (X right, Y down, Z forward) converts to Bevy
//! camera-local `(x, -y, -z) * BATTLE_SCALE`. A native Z turn `a` converts to
//! the sprite roll `-a` (Bevy roll turns counterclockwise on the screen).
//!
//! # Allowed differences
//!
//! - The first `NOVA_2` copy's age-0 color is the previous cast's last fade in
//!   the original; each Lifestream cast starts from the compiled `128`
//!   (category a: shared-buffer state between casts).
//! - The workers set the native projection center `(160, 90)` around their
//!   requests; the deferred sprite and mesh draws do not read it, so the
//!   camera projection places them.

use super::{camera, captions::gray};
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::color;

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    recipe::{
        AnchorSource, ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, MeshAnimation,
        MeshAssetId, MeshMotion, MeshRecipe, MeshSample, RadialSample, SoundRecipe, SoundVoice,
        SpriteAngle, SpriteAssetId, SpriteChoice, SpriteColor, SpritePlayback, SpriteRecipe,
        SpriteSample, SpriteScale, SpriteTrack, TrackPlane,
    },
    BATTLE_SCALE,
};

use bevy::prelude::*;
use lifestream_types::SoundChannel;
use std::{borrow::Cow, sync::Arc};

const CLOSING_SOUND: u16 = 0x2e6;
const CLOSING_SECOND_SOUND: u16 = 0x2b0;

/// Identifies `NOVA_1` by its resource number `0x22`.
const NOVA_1: usize = 0x22;

/// Identifies `NOVA_2` by its resource number `0x23`.
const NOVA_2: usize = 0x23;

/// Identifies `NOVA_3` in the `0x6000` range of this task.
const NOVA_3: usize = 0x6024;

/// Declares `NOVA_1.SPT` (descriptor flags `0x2a39`, additive) with its single group.
pub(super) const NOVA_1_ASSET: EffectAsset = EffectAsset::Sprite(SpriteSource::new(
    NOVA_1,
    "ff7/data/battle/nova_1.s",
    SpriteTextures::Single("ff7/data/battle/nova_1.tex"),
    SpriteFrames::Range { start: 0, end: 1 },
    EffectBlend::Additive,
));

/// Declares `NOVA_2.SPT` (descriptor flags `0x2a39`, additive) with its single group.
pub(super) const NOVA_2_ASSET: EffectAsset = EffectAsset::Sprite(SpriteSource::new(
    NOVA_2,
    "ff7/data/battle/nova_2.s",
    SpriteTextures::Single("ff7/data/battle/nova_2.tex"),
    SpriteFrames::Range { start: 0, end: 1 },
    EffectBlend::Additive,
));

/// Declares `NOVA_3` (descriptor flags `0x00b1`, additive) with descriptor multiplier 25.
pub(super) const NOVA_3_ASSET: EffectAsset = EffectAsset::Mesh(MeshSource {
    scale: 25.0,
    ..MeshSource::new(
        NOVA_3,
        "ff7/data/battle/nova_3.rsd",
        MeshBlend::Fixed(EffectBlend::Additive),
    )
});

/// Defines the main counter that starts the closing workers.
pub(super) const FIRST_COUNTER: u32 = 1648;

/// Defines the main counter of the cleanup, which starts the arena return.
const CLEANUP_COUNTER: u32 = 1717;

/// Defines the sprite and mesh draws: ages 0..=68 of the 70 callback ages.
const DRAWS: i32 = 69;

/// Defines the frames of the arena return fade, stage fade `0` over `0x1e` frames.
pub(super) const RETURN_FRAMES: i32 = 0x1e;

/// Returns the raw fade of a closing worker age, in `0..=128`.
pub(super) fn fade(age: i32) -> i32 {
    if age < 60 {
        0x80
    } else {
        Trig::F32Trunc.cos(Angle((age - 60) * 102)).mul(128)
    }
}

/// Returns the closing operations that start on a main counter.
pub(super) fn operations(counter: u32) -> Vec<EffectOperation> {
    if counter != FIRST_COUNTER {
        return Vec::new();
    }
    // The first NOVA_2 copy shows the color that the second copy wrote on the previous draw.
    let prior = (0..DRAWS)
        .map(|age| if age == 0 { 0x80 } else { fade(age - 1) })
        .collect();
    let current = || (0..DRAWS).map(fade).collect::<Vec<_>>();
    vec![
        // Sound zero stops channel 2 before 0x2b0 starts on it.
        EffectOperation::StopSound(SoundChannel::Channel2),
        EffectOperation::sound(SoundRecipe::center(CLOSING_SOUND)),
        EffectOperation::Sound {
            voice: SoundVoice::Channel(SoundChannel::Channel2),
            recipe: SoundRecipe::center(CLOSING_SECOND_SOUND),
        },
        arena_fade(),
        EffectOperation::Sprite(sprite(NOVA_1, 0x1000, 0, current())),
        EffectOperation::Sprite(sprite(NOVA_2, 0x1800, 8, prior)),
        EffectOperation::Sprite(sprite(NOVA_2, 0x1800, -8, current())),
        EffectOperation::Mesh(mesh()),
    ]
}

/// Returns the black stage fade from main counter 1648 through the arena return.
///
/// The arena draws before the effect callbacks, so each frame shows the fade
/// of the previous frame's tick. The fade task reaches `0x1000` on its first
/// tick (counter 1648). From counter 1717 it steps the Q16 accumulator by
/// `trunc(-(0x1000 << 16) / 30)`; frame `1717 + j` shows tick `j`, and frame
/// 1747 shows fade 0. Weight is `min(f >> 4, 255) / 255`.
fn arena_fade() -> EffectOperation {
    let step = -(0x1000i32 << 16) / RETURN_FRAMES;
    let last = CLEANUP_COUNTER as i32 + RETURN_FRAMES - 1;
    let samples = (FIRST_COUNTER as i32..=last)
        .map(|counter| {
            let fade = match counter {
                c if c == FIRST_COUNTER as i32 => 0,
                c if c <= CLEANUP_COUNTER as i32 => 0x1000,
                c => ((0x1000 << 16) + (c - CLEANUP_COUNTER as i32) * step) >> 16,
            };
            color::stage_weight(fade)
        })
        .collect();
    EffectOperation::ArenaFade {
        recipe: ArenaFadeRecipe {
            samples: Cow::Owned(samples),
            color: Vec3::ZERO,
        },
        target: ArenaTarget::Mix,
    }
}

/// Builds a closing sprite of `bank` group 0 at camera-local native `(0, 0, 6000)`.
///
/// `scale` is the Q12 scale, `turn` the native Z turn per draw in `0x1000`
/// units per turn and `raw` the raw gray of each draw.
fn sprite(bank: usize, scale: i32, turn: i32, raw: Vec<i32>) -> SpriteRecipe {
    let samples: Vec<SpriteSample> = (0..DRAWS)
        .map(|age| SpriteSample {
            offset: Vec2::ZERO,
            scale: Vec2::ONE,
            // A native Z turn (Y down) converts to the opposite Bevy roll (Y up).
            roll: -Angle(turn * age).radians(),
            radial: RadialSample::Offset { distance: 0.0 },
        })
        .collect();
    SpriteRecipe {
        assets: SpriteChoice::Fixed(SpriteAssetId(bank)),
        playback: SpritePlayback::Hold {
            frame: SpriteChoice::Fixed(0),
            ticks: DRAWS as u16,
        },
        color: SpriteColor::Track(raw.into_iter().map(gray).collect::<Vec<_>>().into()),
        anchor: EffectAnchor {
            source: AnchorSource::View {
                // Native camera-local (0, 0, 6000) converts to Bevy (0, 0, -60).
                point: Vec3::new(0.0, 0.0, -6000.0 * BATTLE_SCALE),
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

/// Builds the `NOVA_3` mesh at camera-local native `(0, 0, 4000)`, turning by native Z `4 * age`.
fn mesh() -> MeshRecipe {
    let samples: Vec<MeshSample> = (0..DRAWS)
        .map(|age| {
            MeshSample {
                transform: Transform {
                    // Native camera-local (0, 0, 4000) converts to Bevy (0, 0, -40).
                    translation: Vec3::new(0.0, 0.0, -4000.0 * BATTLE_SCALE),
                    rotation: euler_yxz(IVec3::new(0, 0, 4 * age)),
                    // Q12 (0x3000, 0x3000, 0x7f00) is (3, 3, 7.9375); equal X and Y scales commute with the Z turn.
                    scale: Vec3::new(3.0, 3.0, Q12(32512).to_f32()),
                },
                display_mix: color::keep(color::modulation(fade(age))),
                ..MeshSample::IDENTITY
            }
        })
        .collect();
    MeshRecipe {
        mesh: MeshAssetId(NOVA_3),
        anchor: camera::world(),
        motion: Some(MeshMotion::Eye),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}
