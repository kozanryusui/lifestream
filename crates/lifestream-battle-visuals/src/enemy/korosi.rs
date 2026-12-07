//! Defines KOROSI, hit flashes and a death mark on a single recipient.
//!
//! Everyone's Grudge and Suffocation Song play [`KOROSI`](crate::enemy::korosi::KOROSI) (enemy
//! effect `0x78`). [`Korosi`] plays on the recipient with the lowest actor identity. The radius `R
//! = min(extent + 224, 1266)` native units of that recipient sets the hit offsets and both sprite
//! scales.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Saves the recipient's first attachment and `R`. |
//! | 2 | Saves the camera direction; plays sound `0x1a5` at the saved point. |
//! | 2, 6, 9 | Starts a `HIT` flash. |
//! | 12 | Starts the `JODETH1` mark; plays sound `0x1a4` at the saved point. |
//! | 35 | Reveals the recipient's result and plays sound `0x1a8` at the saved point; commits the other recipients without presentation. |
//! | 40 | Returns; the mark ends on age 37. |
//!
//! # Hit flashes
//!
//! The flashes use the directions `(128, -3078)`, `(-2048, 2048)` and
//! `(1800, 512)` in turn, each normalized to Q12. A flash sits at the saved
//! point plus `(d.x * r >> 12, d.y * r >> 12, 0)` with
//! `r = random % (R >> 1) + (R >> 1)`, turned about the vertical axis so that
//! local `-Z` points toward the camera's X/Z position saved on age 2. Its Q12
//! scale is `i16((trunc(R * 0x1000 / 350) * (0xa00 + random % 0x800)) >> 12)`.
//! It plays the 12 `HIT` groups once at gray 128.
//!
//! # Death mark
//!
//! The mark sits at the saved point with the Q12 scale
//! `i16(trunc(R * 0x1000 / 800))` and draws `JODETH1` group 0 for 26 ticks.
//! Its gray is `16 * age` on ages 0..=5, 96 on ages 6..=16 and
//! `96 - 12 * (age - 17)` on ages 17..=25.
//!
//! Both sprites sit `scale >> 2` native units toward the camera.
//!
//! # Differences
//!
//! - The original never presents the other recipients' results. Lifestream
//!   commits them without presentation on age 35, so the action can finish.
//!   Category: the notes and the code do not determine what the original
//!   shows for them.

use crate::native::{native, word, world};
use lifestream_battle::authoring::color;
use lifestream_fixed::Q12;

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorRadial, AnchorSlot, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe,
        FrameSlot, ParticleDistribution, ParticleRecipe, PointSelection, SoundRecipe,
        SpriteAssetId, SpriteChoice, SpriteColor, SpritePlayback, SpriteRecipe, SpriteScale,
        VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;

const HIT_FLASH_SOUND: u16 = 0x1a5;
const MARK_SOUND: u16 = 0x1a4;
const REVEAL_SOUND: u16 = 0x1a8;

/// Declares KOROSI's sprite banks and its dispatch entry.
///
/// `HIT` uses packed palette `0x7808`, row 480 minus the palette origin 480.
/// `JODETH1` uses packed palette `0x3ff0`, row 255, which its texture does
/// not hold, so it draws row 0.
pub(crate) static KOROSI: EffectScript = EffectScript {
    name: "korosi",
    assets: &[
        EffectAsset::Sprite(SpriteSource::new(
            HIT.0,
            "ff7/data/battle/hit.s",
            SpriteTextures::Single("ff7/data/battle/special/korosi/hit_1.tex"),
            SpriteFrames::Range { start: 0, end: 12 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            MARK.0,
            "ff7/data/battle/jodeth1.s",
            SpriteTextures::Single("ff7/data/battle/jodeth1.tex"),
            SpriteFrames::Range { start: 0, end: 1 },
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Selects the `HIT` flash bank.
const HIT: SpriteAssetId = SpriteAssetId(0);
/// Selects the `JODETH1` mark bank.
const MARK: SpriteAssetId = SpriteAssetId(1);
/// Identifies the world-axis frame captured on age 0.
const WORLD: usize = 0;
/// Identifies the branch slot that saves the recipient point on age 0.
const TARGET: usize = 0;
/// Lists the flash directions in native X/Y.
const DIRECTIONS: [IVec2; 3] = [
    IVec2::new(128, -3078),
    IVec2::new(-2048, 2048),
    IVec2::new(1800, 512),
];
/// Defines the age of the mark birth.
const MARK_AGE: u32 = 12;
/// Defines the number of mark draws.
const MARK_TICKS: u32 = 26;
/// Defines the age at which the effect returns.
const END_TICKS: u32 = 40;

/// Plays the flashes, the mark and the result reveals on the selected recipient.
#[derive(Clone)]
struct Korosi {
    /// Selected recipient index and its native saved point.
    target: Option<(usize, IVec3)>,
    /// Native radius `R`.
    radius: i32,
    /// Native horizontal unit direction from the saved point to the camera.
    facing: Vec3,
    /// Number of flashes started.
    flashes: usize,
}

/// Supplies the empty state cloned at each start.
static TEMPLATE: Korosi = Korosi {
    target: None,
    radius: 0,
    facing: Vec3::NEG_Z,
    flashes: 0,
};

/// Builds a sprite of `bank` at a native world position, `scale >> 2` native units toward the camera.
///
/// `scale` is the Q12 scale over `0x1000`; `playback` selects the groups.
fn sprite(
    bank: SpriteAssetId,
    position: IVec3,
    scale: i32,
    value: i32,
    playback: SpritePlayback,
) -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor {
                radial: AnchorRadial::Fixed {
                    distance: -((scale >> 2) as f32) * BATTLE_SCALE,
                },
                ..EffectAnchor::frame(WORLD, world(position))
            },
            assets: SpriteChoice::Fixed(bank),
            playback,
            scale: SpriteScale::uniform(Q12(scale).to_f32()),
            color: SpriteColor::gray(color::modulation(value)),
            ..SpriteRecipe::DEFAULT
        },
        count: 1,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: Vec3::ZERO },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    })
}

/// Returns the gray of the mark on its age.
fn mark_gray(age: i32) -> i32 {
    match age {
        0..=5 => 16 * age,
        6..=16 => 96,
        _ => 96 - 12 * (age - 17),
    }
}

impl EffectBehavior for Korosi {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut operations: Vec<(Option<usize>, EffectOperation)> = Vec::new();
        if age == 0 {
            operations.push((
                None,
                EffectOperation::CaptureFrame(FrameRecipe {
                    slot: FrameSlot(WORLD),
                    origin: EffectAnchor::INVOCATION,
                    // A zero axis mask places the frame at the world origin; heading +Z keeps world axes.
                    axes: Vec3::ZERO,
                    heading: FrameHeading::Direction(Vec3::Z),
                    offset: Vec3::ZERO,
                    reach: None,
                    floor: false,
                }),
            ));
            let selected = context
                .recipient_points
                .iter()
                .enumerate()
                .filter_map(|(index, point)| point.as_ref().map(|point| (index, point)))
                .min_by_key(|(_, point)| point.identity);
            if let Some((index, point)) = selected {
                self.target = Some((index, native(point.position)));
                self.radius = ((point.extent / BATTLE_SCALE) as i32 + 224).min(1266);
                operations.push((
                    Some(index),
                    EffectOperation::CaptureAnchor {
                        slot: AnchorSlot(TARGET),
                        anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                    },
                ));
            }
        }
        let Some((recipient, target)) = self.target else {
            // Without a recipient point nothing draws; the results commit without presentation.
            for index in 0..context.recipients {
                context
                    .branch(Some(index), 0)
                    .start(EffectOperation::ReleaseRecipient)?;
            }
            return Ok(Flow::Return);
        };
        let saved = || EffectAnchor::saved(TARGET);
        if age == 2 {
            let eye = context
                .camera
                .as_ref()
                .map(|camera| native(camera.eye))
                .context("KOROSI requires the battle camera")?;
            self.facing = Vec3::new((eye.x - target.x) as f32, 0.0, (eye.z - target.z) as f32)
                .try_normalize()
                .unwrap_or(Vec3::NEG_Z);
            operations.push((
                Some(recipient),
                EffectOperation::sound(SoundRecipe::at(HIT_FLASH_SOUND, saved())),
            ));
        }
        let flash = DIRECTIONS
            .get(self.flashes)
            .filter(|_| matches!(age, 2 | 6 | 9));
        if let Some(direction) = flash {
            self.flashes += 1;
            let half = (self.radius >> 1).max(1);
            let reach = context.random.random_range(0..half) + half;
            // Q12 normalization of the compiled direction, truncated.
            let length = direction.as_vec2().length();
            let unit = (direction.as_vec2() * 4096.0 / length).as_ivec2();
            let local = IVec2::new(Q12(unit.x).mul(reach), Q12(unit.y).mul(reach));
            // The yaw that turns local -Z to the camera direction turns local X to (-h.z, 0, h.x).
            let offset = IVec3::new(
                (-self.facing.z * local.x as f32) as i32,
                local.y,
                (self.facing.x * local.x as f32) as i32,
            );
            let factor = 0xa00 + context.random.random_range(0..0x800);
            let scale = word(Q12::ratio(self.radius, 350).mul(factor));
            operations.push((
                None,
                sprite(HIT, target + offset, scale, 128, SpritePlayback::Bank),
            ));
        }
        if age == MARK_AGE {
            operations.push((
                Some(recipient),
                EffectOperation::sound(SoundRecipe::at(MARK_SOUND, saved())),
            ));
        }
        if let Some(mark) = age.checked_sub(MARK_AGE).filter(|mark| *mark < MARK_TICKS) {
            let scale = word(Q12::ratio(self.radius, 800).0);
            operations.push((
                None,
                sprite(
                    MARK,
                    target,
                    scale,
                    mark_gray(mark as i32),
                    SpritePlayback::Hold {
                        frame: SpriteChoice::Fixed(0),
                        ticks: 1,
                    },
                ),
            ));
        }
        if age == 35 {
            operations.push((Some(recipient), EffectOperation::RevealRecipient));
            operations.push((
                Some(recipient),
                EffectOperation::sound(SoundRecipe::at(REVEAL_SOUND, saved())),
            ));
            for index in (0..context.recipients).filter(|index| *index != recipient) {
                operations.push((Some(index), EffectOperation::ReleaseRecipient));
            }
        }
        for (branch, operation) in operations {
            context.branch(branch, 0).start(operation)?;
        }
        Ok(Flow::until(age >= END_TICKS))
    }
}
