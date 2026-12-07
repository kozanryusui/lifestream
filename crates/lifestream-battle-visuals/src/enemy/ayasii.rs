//! Defines AYASII, the enemy cloud of Shady Breath and Funny Breath.
//!
//! Effect `0x4d` plays the Bad Breath cloud ([`BadBreath`]) with the
//! `AYASII` sprite table and texture: sound `0xa2` at the recipients'
//! center, four sprites on each of ages 2..=32 at random fixed points in a
//! box `0x8c0` native units wide on each side of the center and 2016 high,
//! the result reveal on age 40 and the return on age 48. Each sprite plays
//! the 12 `AYASII` groups once at a random Q12 scale
//! `0x27d2 * ((random & 0xfff) + 0x800) >> 12`, raw gray `0x20` and
//! `scale >> 2` native units toward the camera.

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    schema::{EffectScript, EffectScriptEntry},
};

use crate::enemy_skill::BadBreath;

/// Declares the `AYASII` sprite bank and the cloud entry.
///
/// The packed palette `0x7808` selects row 0 of the single texture palette.
pub(crate) static AYASII: EffectScript = EffectScript {
    name: "ayasii",
    assets: &[EffectAsset::Sprite(SpriteSource::new(
        0,
        "ff7/data/battle/ayasii.s",
        SpriteTextures::Single("ff7/data/battle/ayasii_1.tex"),
        SpriteFrames::Range { start: 0, end: 12 },
        EffectBlend::Additive,
    ))],
    entries: &EffectScriptEntry::start(&BadBreath),
};
