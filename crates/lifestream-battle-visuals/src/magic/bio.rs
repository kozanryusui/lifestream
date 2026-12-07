//! Defines Bio.
//!
//! [`Bio`] runs a branch per result recipient; every branch starts together.
//! A branch captures the recipient's first attachment and starts rising smoke
//! on the ground below it and bubble bursts around it.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Captures the point. |
//! | 0, 4, 8, 12 | Starts a smoke sprite within native X/Z `[-500, 499]` of the point on the ground. It rises by `60..=149` native units per age, cycles seven groups and fades over its last ten of 20 ages. |
//! | 0, 2, .., 14 | Starts a bubble burst within native XYZ `[-400, 399]` of the point; it plays six groups. |
//! | 15 | Reveals the recipient's result. |
//! | 32 | Ends the branch after the last smoke ends. |
//!
//! Sound `0x3f` plays at the recipients on the first tick.

use crate::native::world;
use lifestream_battle::authoring::color;
use lifestream_fixed::Q12;

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorSlot, EffectAnchor, EffectOperation, ParticleDistribution, ParticleIntegrator,
        ParticleRecipe, PointSelection, SoundPlacement, SoundRecipe, SpriteAssetId, SpriteChoice,
        SpriteColor, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::ops::Range;

/// Declares the smoke and bubble sprite banks.
pub(crate) static BIO: EffectScript = EffectScript {
    name: "bio",
    assets: &[
        EffectAsset::Sprite(SpriteSource::new(
            0,
            "ff7/data/battle/magic/bio/bio_a.s",
            SpriteTextures::Single("ff7/data/battle/bio.tex"),
            SpriteFrames::Indices(&SMOKE_GROUPS),
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            1,
            "ff7/data/battle/bubble_a.s",
            SpriteTextures::Single("ff7/data/battle/bio.tex"),
            SpriteFrames::Range { start: 0, end: 6 },
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&Bio),
};

/// Plays Bio's smoke and bubbles at each recipient and reveals its result at branch age 15.
///
/// Action bindings must supply at least one result recipient with an attachment.
#[derive(Clone, Copy)]
struct Bio;

/// Starts every recipient branch together.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(0);

/// Identifies the saved recipient point.
const POINT: usize = 0;

/// Defines the smoke display duration in battle frames.
pub(super) const SMOKE_TICKS: usize = 20;

/// Defines the branch age that reveals the recipient's result.
const REVEAL: u32 = 15;

/// Lists the smoke sprite groups: the smoke cycles groups 0..=6 over its 20 ages.
pub(super) const SMOKE_GROUPS: [usize; SMOKE_TICKS] =
    [0, 1, 2, 3, 4, 5, 6, 0, 1, 2, 3, 4, 5, 6, 0, 1, 2, 3, 4, 5];

/// Lists the smoke colors: raw RGB 128 on ages 0..=9, then `128 - trunc(128 * (age - 10) / 10)`.
///
/// Rendering doubles raw channels and saturates them at 255, so 128 displays as 255.
static SMOKE_COLORS: [Vec4; SMOKE_TICKS] = smoke_colors();

/// Builds [`SMOKE_COLORS`].
const fn smoke_colors() -> [Vec4; SMOKE_TICKS] {
    let mut colors = [Vec4::ONE; SMOKE_TICKS];
    let mut age = 10;
    while age < SMOKE_TICKS {
        let value = color::modulation((128 - 128 * (age - 10) / 10) as i32);
        colors[age] = Vec4::new(value, value, value, 1.0);
        age += 1;
    }
    colors
}

/// Builds a rising smoke sprite of bank `asset` on the ground near the saved point in slot `point`.
///
/// The sprite starts within native X/Z `[-reach, reach - 1]` of the point and
/// rises by a random native speed from `rise` per age. Its native Q12 scale is
/// drawn from `scale`. Offset and scale multiply by the Q12 size factor
/// `factor`, and the scale caps at `0x7fff`. The sprite has no camera-ray
/// offset, cycles seven groups and fades over its last ten of 20 ages.
pub(super) fn smoke(
    context: &mut EffectContext,
    asset: SpriteAssetId,
    point: usize,
    reach: i32,
    rise: Range<i32>,
    scale: Range<i32>,
    factor: i32,
) -> EffectOperation {
    let random = &mut context.random;
    let start = IVec3::new(
        Q12(random.random_range(-reach..reach)).mul(factor),
        0,
        Q12(random.random_range(-reach..reach)).mul(factor),
    );
    let rise = random.random_range(rise);
    let scale = Q12(factor).mul(random.random_range(scale)).min(0x7fff);
    let path = (0..SMOKE_TICKS as i32)
        .map(|age| world(start - IVec3::new(0, rise * age, 0)))
        .collect::<Vec<_>>();
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            assets: SpriteChoice::Fixed(asset),
            color: SpriteColor::Steps(&SMOKE_COLORS),
            anchor: EffectAnchor::saved(point).ground().unshifted(),
            scale: SpriteScale::uniform(Q12(scale).to_f32()),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed {
                value: world(start),
            },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::Path(path.into()),
        ..ParticleRecipe::DEFAULT
    })
}

/// Builds a bubble burst near the point.
///
/// The native Q12 scale is `0x700..=0xfff`.
fn burst(context: &mut EffectContext) -> EffectOperation {
    let random = &mut context.random;
    let offset = IVec3::new(
        random.random_range(-400..400),
        random.random_range(-400..400),
        random.random_range(-400..400),
    );
    let scale = random.random_range(0x700..0x1000);
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            assets: SpriteChoice::Fixed(SpriteAssetId(1)),
            anchor: EffectAnchor::saved(POINT),
            scale: SpriteScale::uniform(Q12(scale).to_f32()),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed {
                value: world(offset),
            },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    })
}

impl EffectBehavior for Bio {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe {
                    sound: 0x3f,
                    placement: SoundPlacement::Recipients,
                }))?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let mut sprites = Vec::new();
            if age < 15 && age % 4 == 0 {
                sprites.push(smoke(
                    context,
                    SpriteAssetId(0),
                    POINT,
                    500,
                    60..150,
                    0x1000..0x1500,
                    0x1000,
                ));
            }
            if age < 15 && age % 2 == 0 {
                sprites.push(burst(context));
            }
            let mut branch = context.branch(Some(recipient), 0);
            if age == 0 {
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(POINT),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                })?;
            }
            branch.birth(age).start_all(sprites)?;
            if age == REVEAL {
                branch.start(EffectOperation::RevealRecipient)?;
            }
        }
        // The last smoke starts at age 12 and draws 20 ages.
        Ok(Flow::until(
            context.recipients_done(&SPACING, 12 + SMOKE_TICKS as u32)?,
        ))
    }
}
