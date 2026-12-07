//! Plays Super Nova's `FORMULA` sprite waves and cards.
//!
//! Every sprite holds a fixed group of its table at a camera-local native
//! point with Q12 scale `0x1000`; the group does not advance with age.
//!
//! | Main counter | Element |
//! | --- | --- |
//! | 161 | Plays sound `0x2a8` on channel 1. |
//! | 161, 171, 181, 191 | First wave: `FORMULA1` group `j` at `(-3000, -800 + 100 * j, 4000)`, initial age `10 * j`, through counter 210. |
//! | 211, 216, 221, 226 | Second wave: `FORMULA3` group `j` at `(200, Y[j], 4000)` with `Y = [-300, -160, -20, 260]`, 30 draws. |
//! | 236 | `FORMULA2` at `(-700, -400, 4000)`, 30 draws; plays sound `0x132` on channel 2. |
//! | 266 | `FORMULA4` at `(0, 100, 4000)`, 30 draws. |
//!
//! # First wave
//!
//! Child `j` starts at age `10 * j` and draws through age 49, so it draws
//! `50 - 10 * j` times. Its raw gray is `min(128, (cos(age * 20) * 256) >> 12)`
//! of that age. After each of its first eight draws X adds the velocity and
//! the velocity loses `trunc(velocity / 8)`, starting at 350: the steps are
//! 350, 307, 269, 236, 207, 182, 160 and 140, which end at X `-1149`.
//!
//! # Other colors
//!
//! The second wave and the cards use raw gray `min(128, (sin(age * 68) * 128) >> 12)`.
//! For the cards, 68 is `trunc(2048 / duration)` with duration 30. Raw gray
//! displays as described in [`super::captions`].
//!
//! # Coordinate space
//!
//! Points are camera-local native units (X right, Y down, Z forward) and
//! convert to Bevy camera-local `(x, -y, -z) * BATTLE_SCALE`.
//!
//! # Allowed differences
//!
//! - The original draws a wave child on its emitter's update only when the
//!   pool places the child after the emitter; Lifestream always draws it on
//!   that update (category c: slot order).

use super::captions::{camera_sprite, gray};
use lifestream_fixed::{Angle, Trig};

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    recipe::{EffectOperation, SoundRecipe, SoundVoice, SpriteRecipe},
};

use bevy::prelude::*;
use lifestream_types::SoundChannel;

const FIRST_WAVE_SOUND: u16 = 0x2a8;
const CARD_SOUND: u16 = 0x132;

/// Identifies the `FORMULA1` bank by its resource number `0x32`.
const FORMULA1: usize = 0x32;

/// Identifies the `FORMULA2` bank by its resource number `0x33`.
const FORMULA2: usize = 0x33;

/// Identifies the `FORMULA3` bank by its resource number `0x34`.
const FORMULA3: usize = 0x34;

/// Identifies the `FORMULA4` bank by its resource number `0x35`.
const FORMULA4: usize = 0x35;

/// Names the texture of every `FORMULA` table.
const TEXTURE: SpriteTextures = SpriteTextures::Single("ff7/data/battle/formula1.tex");

/// Declares `FORMULA1.SPT` (descriptor flags `0x6a39`, additive); the first wave uses groups 0..=3 of its five.
pub(super) const FORMULA1_ASSET: EffectAsset = EffectAsset::Sprite(SpriteSource::new(
    FORMULA1,
    "ff7/data/battle/formula1.s",
    TEXTURE,
    SpriteFrames::Range { start: 0, end: 4 },
    EffectBlend::Additive,
));

/// Declares `FORMULA2.SPT` (descriptor flags `0x6a39`, additive) with its single group.
pub(super) const FORMULA2_ASSET: EffectAsset = EffectAsset::Sprite(SpriteSource::new(
    FORMULA2,
    "ff7/data/battle/formula2.s",
    TEXTURE,
    SpriteFrames::Range { start: 0, end: 1 },
    EffectBlend::Additive,
));

/// Declares `FORMULA3.SPT` (descriptor flags `0x6a39`, additive) with its four groups.
pub(super) const FORMULA3_ASSET: EffectAsset = EffectAsset::Sprite(SpriteSource::new(
    FORMULA3,
    "ff7/data/battle/formula3.s",
    TEXTURE,
    SpriteFrames::Range { start: 0, end: 4 },
    EffectBlend::Additive,
));

/// Declares `FORMULA4.SPT` (descriptor flags `0x6a39`, additive) with its single group.
pub(super) const FORMULA4_ASSET: EffectAsset = EffectAsset::Sprite(SpriteSource::new(
    FORMULA4,
    "ff7/data/battle/formula4.s",
    TEXTURE,
    SpriteFrames::Range { start: 0, end: 1 },
    EffectBlend::Additive,
));

/// Defines the main counter of the first wave.
const FIRST_WAVE: u32 = 161;

/// Defines the main counter of the second wave.
const SECOND_WAVE: u32 = 211;

/// Defines the age after the last first-wave draw.
const FIRST_WAVE_END: i32 = 50;

/// Defines the draws of a second-wave child and of a card.
const DRAWS: i32 = 30;

/// Lists the second wave's camera-local native Y rows.
const SECOND_WAVE_ROWS: [i32; 4] = [-300, -160, -20, 260];

/// Returns the formula operations that start on a main counter.
pub(super) fn operations(counter: u32) -> Vec<EffectOperation> {
    let mut operations = Vec::new();
    if counter == FIRST_WAVE {
        operations.push(EffectOperation::Sound {
            voice: SoundVoice::Channel(SoundChannel::Channel1),
            recipe: SoundRecipe::center(FIRST_WAVE_SOUND),
        });
    }
    if let Some(child) = counter
        .checked_sub(FIRST_WAVE)
        .filter(|offset| offset % 10 == 0 && *offset < 40)
    {
        operations.push(EffectOperation::Sprite(first_wave(child as i32 / 10)));
    }
    if let Some(child) = counter
        .checked_sub(SECOND_WAVE)
        .filter(|offset| offset % 5 == 0 && *offset < 20)
    {
        operations.push(EffectOperation::Sprite(second_wave(child as usize / 5)));
    }
    match counter {
        236 => {
            operations.push(EffectOperation::Sound {
                voice: SoundVoice::Channel(SoundChannel::Channel2),
                recipe: SoundRecipe::center(CARD_SOUND),
            });
            operations.push(EffectOperation::Sprite(card(
                FORMULA2,
                IVec3::new(-700, -400, 4000),
            )));
        }
        266 => operations.push(EffectOperation::Sprite(card(
            FORMULA4,
            IVec3::new(0, 100, 4000),
        ))),
        _ => {}
    }
    operations
}

/// Builds first-wave child `child` in `0..4`, which slows to a stop along X.
fn first_wave(child: i32) -> SpriteRecipe {
    let (mut x, mut velocity) = (0, 350);
    let mut offsets = Vec::new();
    for step in 0..FIRST_WAVE_END - 10 * child {
        offsets.push(IVec2::new(x, 0));
        if step < 8 {
            x += velocity;
            velocity -= velocity / 8;
        }
    }
    camera_sprite(
        FORMULA1,
        child as usize,
        IVec3::new(-3000, -800 + 100 * child, 4000),
        0x1000,
        offsets,
        (10 * child..FIRST_WAVE_END)
            .map(|age| gray(Trig::F32Trunc.cos(Angle(age * 20)).mul(256)))
            .collect(),
    )
}

/// Builds second-wave child `child` in `0..4`.
fn second_wave(child: usize) -> SpriteRecipe {
    camera_sprite(
        FORMULA3,
        child,
        IVec3::new(
            200,
            SECOND_WAVE_ROWS.get(child).copied().unwrap_or_default(),
            4000,
        ),
        0x1000,
        vec![IVec2::ZERO; DRAWS as usize],
        rise_and_fall(),
    )
}

/// Builds a card of bank `bank` at a camera-local native point.
fn card(bank: usize, point: IVec3) -> SpriteRecipe {
    camera_sprite(
        bank,
        0,
        point,
        0x1000,
        vec![IVec2::ZERO; DRAWS as usize],
        rise_and_fall(),
    )
}

/// Returns the 30 display colors of raw gray `min(128, (sin(age * 68) * 128) >> 12)`.
fn rise_and_fall() -> Vec<Vec4> {
    (0..DRAWS)
        .map(|age| gray(Trig::F32Trunc.sin(Angle(age * 68)).mul(128)))
        .collect()
}
