//! Defines TAN, a volley of spit balls from the acting enemy that hits each recipient.
//!
//! Refuse plays [`TAN`](crate::enemy::tan::TAN) (enemy effect `0x03`). [`Tan`] runs a branch for
//! each result recipient, starting four ticks apart, and simulates every child of the cast.
//! Children draw one-tick clips in world axes.
//!
//! # Timeline
//!
//! Ages are branch ages unless stated otherwise.
//!
//! | Age | Operations |
//! | --- | --- |
//! | Invocation 0 | Plays sound `0x66` at the acting enemy. |
//! | 0 | Saves the acting enemy's attachment selector 8 point as the source and the step `v = trunc((target - source) / 12)` per axis toward the recipient's attachment selector 0 point. |
//! | 0..=2 | Starts two balls: ball `j` of age `k` starts at the source minus `j * trunc(v / 2)` and has scale entry `2 * k + j`. |
//! | 11..=19 | Starts a `HIT1` spark at the recipient's attachment selector 0 point plus independent native offsets in `[-400, 399]`. |
//! | 12 | Reveals the recipient's result. |
//! | 40 | Ends the branch. |
//!
//! # Children
//!
//! Children draw first and then move. Sprite grays follow [`gray`].
//!
//! | Child | Ages | Drawing |
//! | --- | --- | --- |
//! | Ball | 0..=11 | `TAN2` group 0, gray 48, Q12 scale from `[0x1000, 0x1800, 0x1400, 0x1100, 0x980, 0x600]`. Then moves by `v`. |
//! | `HIT1` spark | 0..=7 | Group `a`, gray 64, Q12 scale `0x1c00`. |
//!
//! # Differences
//!
//! - The original reads the spark point's selector byte from the actor whose
//!   callback runs at that moment instead of the saved recipient, so
//!   overlapping branches can pick another recipient's selector. Each branch
//!   reads its own recipient's selector (shared state between recipient
//!   branches).
//! - The children update in creation order. The original updates them in
//!   callback slot order, which can differ when a slot is reused (slot order).

use super::frames::continued;
use super::re_do::{capture_world, gray, sprite};
use crate::native::native;

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{EffectAnchor, EffectOperation, PointSelection, SoundRecipe, SpriteAssetId},
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;

/// Declares TAN's sprite banks and its dispatch entry.
///
/// Sprite descriptors have flags `0x2a39` (additive); palette rows are the
/// packed palette `>> 6` minus the texture's palette origin 480.
pub(crate) static TAN: EffectScript = EffectScript {
    name: "tan",
    assets: &[
        // Packed palette 0x7888 >> 6 = 482 gives row 2.
        EffectAsset::Sprite(SpriteSource {
            palette: BALL_PALETTE,
            ..SpriteSource::new(
                BALL.0,
                "ff7/data/battle/tan2.s",
                SpriteTextures::Single("ff7/data/battle/tan00.tex"),
                SpriteFrames::Range { start: 0, end: 1 },
                EffectBlend::Additive,
            )
        }),
        // Packed palette 0x7848 >> 6 = 481 gives row 1.
        EffectAsset::Sprite(SpriteSource {
            palette: HIT_PALETTE,
            ..SpriteSource::new(
                HIT.0,
                "ff7/data/battle/special/tan/hit1.s",
                SpriteTextures::Single("ff7/data/battle/tan00.tex"),
                SpriteFrames::Range { start: 0, end: 8 },
                EffectBlend::Additive,
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Identifies the `TAN2` ball bank.
const BALL: SpriteAssetId = SpriteAssetId(0);
/// Defines the `TAN2` palette row.
const BALL_PALETTE: u8 = 2;
/// Identifies the `HIT1` spark bank.
const HIT: SpriteAssetId = SpriteAssetId(1);
/// Defines the `HIT1` palette row.
const HIT_PALETTE: u8 = 1;
/// Lists the ball Q12 scales by scale entry.
const BALL_SCALES: [i32; 6] = [0x1000, 0x1800, 0x1400, 0x1100, 0x980, 0x600];

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);
/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 40;
/// Defines the branch age that reveals the recipient's result.
const REVEAL_AGE: u32 = 12;
/// Defines the ball lifetime.
const BALL_TICKS: i32 = 12;
/// Defines the spark lifetime, one tick per `HIT1` group.
const HIT_TICKS: i32 = 8;

/// Plays every recipient branch and every child of the cast.
///
/// Action bindings must supply the acting actor's attachment selector 8 and
/// each recipient's attachment selector 0.
#[derive(Clone)]
struct Tan {
    /// Native source point and step of each started recipient branch.
    lines: Vec<Option<(IVec3, IVec3)>>,
    /// Live balls: native point, step, Q12 scale, age and continuity key.
    balls: Vec<(IVec3, IVec3, i32, i32, u16)>,
    /// Live sparks: native point and age.
    sparks: Vec<(IVec3, i32)>,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Tan = Tan {
    lines: Vec::new(),
    balls: Vec::new(),
    sparks: Vec::new(),
};

/// Returns the native attachment selector 0 point of `recipient`, if bound.
fn recipient_point(context: &EffectContext, recipient: usize) -> Option<IVec3> {
    context
        .recipient_points
        .get(recipient)
        .cloned()
        .flatten()
        .and_then(|point| point.attachments.first().cloned().flatten())
        .map(native)
}

impl Tan {
    /// Runs the timeline of the recipient branch `recipient` at branch age `age`.
    fn branch(&mut self, context: &mut EffectContext, recipient: usize, age: u32) -> Result<()> {
        if age == 0 {
            let source = context
                .source
                .as_ref()
                .and_then(|source| source.attachments.get(8).cloned().flatten())
                .map(native)
                .context("tan requires the acting actor's attachment selector 8")?;
            let target = recipient_point(context, recipient)
                .context("tan requires the recipient's attachment selector 0")?;
            if self.lines.len() <= recipient {
                self.lines.resize(recipient + 1, None);
            }
            if let Some(line) = self.lines.get_mut(recipient) {
                // Integer division truncates toward zero on each axis.
                *line = Some((source, (target - source) / 12));
            }
        }
        let Some((source, step)) = self.lines.get(recipient).cloned().flatten() else {
            return Ok(());
        };
        if age < 3 {
            for pair in 0..2 {
                let entry = (2 * age + pair) as usize;
                let Some(scale) = BALL_SCALES.get(entry).cloned() else {
                    continue;
                };
                // Each recipient starts six balls, so eight keys per recipient keep them apart.
                let key = (8 * recipient + entry) as u16;
                self.balls
                    .push((source - step / 2 * pair as i32, step, scale, 0, key));
            }
        }
        if (11..20).contains(&age) {
            if let Some(point) = recipient_point(context, recipient) {
                let jitter = IVec3::new(
                    context.random.random_range(0..800) - 400,
                    context.random.random_range(0..800) - 400,
                    context.random.random_range(0..800) - 400,
                );
                self.sparks.push((point + jitter, 0));
            }
        }
        if age == REVEAL_AGE {
            context
                .branch(Some(recipient), 0)
                .start(EffectOperation::RevealRecipient)?;
        }
        Ok(())
    }
}

impl EffectBehavior for Tan {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let mut operations = Vec::new();
        if context.age == 0 {
            operations.push(capture_world());
            operations.push(EffectOperation::sound(SoundRecipe::at(
                0x66,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )));
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if age < BRANCH_TICKS {
                self.branch(context, recipient, age)?;
            }
        }
        for (point, step, scale, age, key) in &mut self.balls {
            operations.push(continued(
                sprite(BALL, BALL_PALETTE, 0, *point, 0.0, *scale, 0, gray(48)),
                *key,
            ));
            *point += *step;
            *age += 1;
        }
        self.balls.retain(|(_, _, _, age, _)| *age < BALL_TICKS);
        for (point, age) in &mut self.sparks {
            operations.push(sprite(
                HIT,
                HIT_PALETTE,
                *age as usize,
                *point,
                0.0,
                0x1c00,
                0,
                gray(64),
            ));
            *age += 1;
        }
        self.sparks.retain(|(_, age)| *age < HIT_TICKS);
        let mut root = context.branch(None, 0);
        root.start_all(operations)?;
        let done = context.recipients_done(&SPACING, BRANCH_TICKS)?
            && self.balls.is_empty()
            && self.sparks.is_empty();
        Ok(Flow::until(done))
    }
}
