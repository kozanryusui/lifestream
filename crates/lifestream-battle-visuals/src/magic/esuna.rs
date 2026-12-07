//! Defines Esuna and Resist.
//!
//! [`Cleanse`] runs a branch per result recipient. Up to three branches start
//! together; four or more start ten ticks apart. A branch starts camera-facing
//! quads on the ground below the recipient's first attachment. Each quad
//! leaves along a random yaw, slows down and curves upward.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0..=9 | Starts six quads for a single recipient, three otherwise, at evenly spaced yaws. Each quad draws 17 ages and fades over its last four. |
//! | 10 | Reveals the recipient's result. |
//! | 26 | Ends the branch after the last quad ends. |
//!
//! | Effect | Texture | Quad extent | Q12 scale | Sound |
//! | --- | --- | --- | --- | --- |
//! | Esuna | `ESNA` | 760 native units | `0x800..=0xfff` | `0x8b` |
//! | Resist | `RESIST` | 2040 native units | `0x100..=0x3ff` | `0x80` |
//!
//! Up to three recipients hear the sound once at their center on the first
//! tick. With four or more, each branch plays it at its recipient.
//!
//! # Motion
//!
//! The game stores speed in sixteenths of native units. After each draw it
//! rotates `(speed, 0, 0)` by native Euler `(pitch, yaw, roll)`, narrows each
//! component to a signed 16-bit value and adds it arithmetically shifted right
//! by 4 to the integer native position. The speed then eases toward zero, the
//! roll eases toward `-0x400` and the pitch adds its step. A roll of `-0x400`
//! points the velocity straight up.

use crate::native::{word, world_float};
use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{AtlasSource, AtlasVariant, EffectAsset},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorSlot, EffectAnchor, EffectOperation, ParticleIntegrator, ParticleRecipe,
        PointSelection, SoundPlacement, SoundRecipe, SpriteAssetId, SpriteChoice, SpriteColor,
        SpritePlayback, SpriteRecipe, SpriteScale,
    },
    schema::{EffectScript, EffectScriptEntry},
};
use lifestream_fixed::Q12;
use lifestream_render::model::ModelDepth;

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::ops::Range;

/// Declares Esuna's quad texture.
///
/// The native corner `(-48, -48)` and extent 95 multiply by `8 * 0.01`.
pub(crate) static ESUNA: EffectScript = EffectScript {
    name: "esna",
    assets: &[quad("ff7/data/battle/esna.tex", 3.84, 94.0)],
    entries: &EffectScriptEntry::start(&Cleanse::Esuna),
};

/// Declares Resist's quad texture.
///
/// The native corner `(-128, -128)` and extent 255 multiply by `8 * 0.01`.
pub(crate) static RESIST: EffectScript = EffectScript {
    name: "rezist",
    assets: &[quad("ff7/data/battle/resist.tex", 10.24, 254.0)],
    entries: &EffectScriptEntry::start(&Cleanse::Resist),
};

/// Declares a square quad with its top-left corner at `(-half, half)` and a UV span in texels.
///
/// The quad width is `2 * half - 0.08` world units, one native step of 8 short of the span.
const fn quad(texture: &'static str, half: f32, uv: f32) -> EffectAsset {
    EffectAsset::Atlas(AtlasSource {
        texture,
        blend: EffectBlend::Additive,
        depth: ModelDepth::Automatic,
        origin: Vec2::new(-half, half),
        size: Vec2::splat(2.0 * half - 0.08),
        uv_size: Vec2::splat(uv),
        variants: &[AtlasVariant {
            asset: SpriteAssetId(0),
            frames: &[[0, 0]],
        }],
        palettes: &[0],
    })
}

/// Selects the Esuna or Resist texture, scale and easing.
///
/// Action bindings must supply at least one result recipient with an attachment.
#[derive(Clone, Copy)]
enum Cleanse {
    /// Uses `ESNA`, large scales and an eighth of the remaining speed and roll per age.
    Esuna,
    /// Uses `RESIST`, small scales and three sixteenths of the remaining speed and roll per age.
    Resist,
}

/// Starts up to three branches together and staggers larger groups by ten ticks.
const SPACING: RecipientSpacing = RecipientSpacing::Above {
    count: 3,
    ticks: 10,
};

/// Identifies the saved recipient point.
const POINT: usize = 0;

/// Defines the quad display duration in battle frames.
const TICKS: usize = 17;

/// Defines the branch age that reveals the recipient's result and ends emission.
const REVEAL: u32 = 10;

/// Lists the quad colors: raw RGB 128 on ages 0..=12, then 128, 96, 64 and 32.
///
/// Rendering doubles raw channels and saturates them at 255.
static COLORS: [Vec4; TICKS] = {
    let mut colors = [Vec4::ONE; TICKS];
    // Ages 13..=16 hold raw RGB 128, 96, 64 and 32.
    let mut age = 14;
    while age < TICKS {
        let gray = color::modulation(128 - 32 * (age as i32 - 13));
        colors[age] = Vec4::new(gray, gray, gray, 1.0);
        age += 1;
    }
    colors
};

impl Cleanse {
    /// Returns the sound and the Q12 scale range.
    fn profile(&self) -> (u16, Range<i32>) {
        match self {
            Self::Esuna => (0x8b, 0x800..0x1000),
            Self::Resist => (0x80, 0x100..0x400),
        }
    }

    /// Returns the next speed and roll after an age.
    ///
    /// Esuna removes `speed >> 3` and moves the roll by `(-0x400 - roll) >> 2`;
    /// Resist removes `(speed * 768) >> 12` and moves the roll by `((-0x400 - roll) * 768) >> 12`.
    fn ease(&self, speed: i32, roll: i32) -> (i32, i32) {
        match self {
            Self::Esuna => (speed - (speed >> 3), roll + ((-0x400 - roll) >> 2)),
            Self::Resist => (
                speed - Q12(speed).mul(768),
                roll + Q12(-0x400 - roll).mul(768),
            ),
        }
    }

    /// Builds a quad that leaves the ground point along native yaw `yaw`.
    ///
    /// The stored speed is `16 * (100..=499)`, the pitch step is `-50..=49`
    /// per age. The integer native position converts to Bevy `(x, -y, -z)` at
    /// the battle scale.
    fn particle(&self, context: &mut EffectContext, yaw: i32) -> EffectOperation {
        let (_, scales) = self.profile();
        let random = &mut context.random;
        let mut speed = 16 * random.random_range(100..500);
        let step = random.random_range(-50..50);
        let scale = random.random_range(scales);
        let mut pitch = 0;
        let mut roll = 0;
        let mut position = IVec3::ZERO;
        let mut path = Vec::with_capacity(TICKS);
        for _ in 0..TICKS {
            path.push(world_float(position));
            // The Bevy rotation turns (speed, 0, 0) like the native one; native Y and Z flip back.
            let turned =
                euler_yxz(IVec3::new(pitch, yaw, roll)) * Vec3::new(speed as f32, 0.0, 0.0);
            // The Q12 product shifts right by 12, so each component floors.
            let velocity = Vec3::new(turned.x, -turned.y, -turned.z).floor().as_ivec3();
            position += IVec3::new(
                word(velocity.x) >> 4,
                word(velocity.y) >> 4,
                word(velocity.z) >> 4,
            );
            (speed, roll) = self.ease(speed, roll);
            pitch += step;
        }
        EffectOperation::ParticleBurst(ParticleRecipe {
            sprite: SpriteRecipe {
                assets: SpriteChoice::Fixed(SpriteAssetId(0)),
                playback: SpritePlayback::Hold {
                    frame: SpriteChoice::Fixed(0),
                    ticks: TICKS as u16,
                },
                color: SpriteColor::Steps(&COLORS),
                anchor: EffectAnchor::saved(POINT).ground().unshifted(),
                scale: SpriteScale::uniform(Q12(scale).to_f32()),
                ..SpriteRecipe::DEFAULT
            },
            integrator: ParticleIntegrator::Path(path.into()),
            ..ParticleRecipe::DEFAULT
        })
    }
}

impl EffectBehavior for Cleanse {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let (sound, _) = self.profile();
        let staggered = context.recipients > 3;
        if context.age == 0 && !staggered {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe {
                    sound,
                    placement: SoundPlacement::Recipients,
                }))?;
        }
        let count = if context.recipients == 1 { 6 } else { 3 };
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let mut quads = Vec::new();
            if age < REVEAL {
                let yaw = context.random.random_range(0..0x1000);
                for index in 0..count {
                    quads.push(self.particle(context, yaw + index * (0x1000 / count)));
                }
            }
            let mut branch = context.branch(Some(recipient), 0);
            if age == 0 {
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(POINT),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                })?;
                if staggered {
                    branch.start(EffectOperation::sound(SoundRecipe::at(
                        sound,
                        EffectAnchor::saved(POINT),
                    )))?;
                }
            }
            branch.birth(age).start_all(quads)?;
            if age == REVEAL {
                branch.start(EffectOperation::RevealRecipient)?;
            }
        }
        // The last quads start at age 9 and draw 17 ages.
        Ok(Flow::until(
            context.recipients_done(&SPACING, 9 + TICKS as u32)?,
        ))
    }
}
