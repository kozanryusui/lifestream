//! Defines L5 Death's skull sprite and camera-facing light at each recipient.
//!
//! [`LevelFiveDeath`] starts a branch per recipient, two frames apart. Each
//! branch saves the recipient's first attachment point and plays the
//! `LV5DETH` sprite and the `LIGHT_1` mesh there for 46 frames. The arena
//! darkens toward black while any branch runs. The Death Joker Slots result
//! plays the same definition.
//!
//! # Branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Saves the recipient point; plays sound `0xaa` there; starts the sprite and the light. |
//! | 35 | Reveals the recipient's result. |
//! | 45 | The sprite and the light draw their last frame. |
//!
//! # Arena fade
//!
//! The Q12 fade is `age * 320` before age 8 and `0xa00` while a branch runs.
//! From the age after the last branch ends it falls by 320 per frame. It
//! clears after age 53 even when branches still run, which happens with six
//! or more recipients.

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::recipe::StageRamp;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorRadial, AnchorSlot, ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation,
        MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample, PointSelection,
        SoundRecipe, SpriteColor, SpritePlayback, SpriteRecipe, SpriteScale,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_fixed::Q12;

use anyhow::Result;
use bevy::prelude::*;
use std::borrow::Cow;

/// Declares the skull sprite bank, the light mesh and the dispatch entry.
pub(crate) static LEVEL_FIVE_DEATH: EffectScript = EffectScript {
    name: "level-five-death",
    assets: &[
        EffectAsset::Sprite(SpriteSource::new(
            0,
            "ff7/data/battle/lv5deth.s",
            SpriteTextures::Single("ff7/data/battle/lv5deth.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )),
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 25 precedes world-unit conversion.
            scale: 25.0,
            ..MeshSource::new(
                0,
                "ff7/data/battle/blue/lv5deth/light_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&LevelFiveDeath),
};

/// Plays the sprite and the light at each recipient and reveals its result.
#[derive(Clone, Copy)]
struct LevelFiveDeath;

/// Starts successive recipient branches two frames apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(2);

/// Defines the slot of the recipient's first attachment point.
const CENTER: usize = 0;

/// Defines the branch duration in battle frames: the sprite and the light draw ages 0..=45.
const BRANCH_TICKS: u32 = 46;

/// Defines the branch age that reveals the recipient's result.
const REVEAL_AGE: u32 = 35;

/// Defines the sprite Q12 scale `0x1ccc`.
const SPRITE_SCALE: i32 = 0x1ccc;

/// Defines the light Q12 scale `0x13dc`.
const LIGHT_SCALE: i32 = 0x13dc;

/// Defines the last age on which the arena fade draws.
const FADE_END: u32 = 53;

/// Returns the sprite colors: raw gray `age * 16` on ages 0..=7, 128 through
/// age 36, then `128 - (age - 37) * 16`.
///
/// Sprite rendering doubles raw channels below 128.
const fn sprite_colors() -> [Vec4; BRANCH_TICKS as usize] {
    let mut colors = [Vec4::ONE; BRANCH_TICKS as usize];
    let mut age = 0;
    while age < BRANCH_TICKS as usize {
        let raw = if age < 8 {
            age as i32 * 16
        } else if age < 37 {
            128
        } else {
            128 - (age as i32 - 37) * 16
        };
        let gray = color::modulation(raw);
        colors[age] = Vec4::new(gray, gray, gray, 1.0);
        age += 1;
    }
    colors
}

/// Lists the sprite colors in sprite age order.
static SPRITE_COLORS: [Vec4; BRANCH_TICKS as usize] = sprite_colors();

/// Builds the camera-facing light.
///
/// The Q12 black mix is `0x1000 - age * 256` on ages 0..=7, `0x800` through
/// age 36, then `0x800 + (age - 37) * 256`. The light sits `scale >> 3`
/// native units toward the camera.
fn light() -> EffectOperation {
    let samples = (0..BRANCH_TICKS as i32)
        .map(|age| {
            let mix = match age {
                0..8 => 0x1000 - age * 256,
                8..37 => 0x800,
                _ => 0x800 + (age - 37) * 256,
            };
            MeshSample {
                transform: Transform::from_scale(Vec3::splat(Q12(LIGHT_SCALE).to_f32())),
                display_mix: Vec4::new(0.0, 0.0, 0.0, Q12(mix).to_f32()),
                radial: -((LIGHT_SCALE >> 3) as f32) * BATTLE_SCALE,
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(0),
        anchor: EffectAnchor::saved(CENTER),
        motion: Some(MeshMotion::Camera),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

impl EffectBehavior for LevelFiveDeath {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            // The recipient count is bounded by the binding limit, so it fits in u32.
            let last = (context.recipients as u32).saturating_sub(1) * 2 + BRANCH_TICKS - 1;
            context.branch(None, 0).start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(
                        StageRamp {
                            delay: 0,
                            rise_step: 320 << 16,
                            rise_frames: 8,
                            hold: 0xa00,
                            fall_age: last + 1,
                            fall_from: 0xa00 << 16,
                            fall_step: 320 << 16,
                        }
                        .weights(FADE_END + 1),
                    ),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Mix,
            })?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let mut branch = context.branch(Some(recipient), 0);
            if age == 0 {
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(CENTER),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                })?;
                branch.start(EffectOperation::sound(SoundRecipe::at(
                    0xaa,
                    EffectAnchor::saved(CENTER),
                )))?;
                branch.start(EffectOperation::Sprite(SpriteRecipe {
                    playback: SpritePlayback::Cycle {
                        ticks: BRANCH_TICKS as u16,
                    },
                    color: SpriteColor::Steps(&SPRITE_COLORS),
                    // The sprite sits scale >> 2 native units toward the camera.
                    anchor: EffectAnchor {
                        radial: AnchorRadial::Fixed {
                            distance: -((SPRITE_SCALE >> 2) as f32) * BATTLE_SCALE,
                        },
                        ..EffectAnchor::saved(CENTER)
                    },
                    scale: SpriteScale::uniform(Q12(SPRITE_SCALE).to_f32()),
                    ..SpriteRecipe::DEFAULT
                }))?;
                branch.start(light())?;
            }
            if age == REVEAL_AGE {
                branch.start(EffectOperation::RevealRecipient)?;
            }
        }
        Ok(Flow::until(
            context.age > FADE_END && context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}
