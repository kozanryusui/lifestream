//! Defines the Grenade explosion at the target.
//!
//! The acting actor's stream throws the grenade; this effect plays the
//! explosion and the result reactions. It loads no private assets.
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x14` at the acting actor and the common impact row `0x2c` at multiplier `0x1000` at the first recipient. |
//! | 1 + n | Reveals the result of the `n`-th recipient in ascending actor index order. |
//!
//! The original places the impact at the action's current result actor,
//! which is the first recipient for this single-target item.

use lifestream_battle::authoring::{
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{ActorVisual, EffectAnchor, EffectOperation, PointSelection, SoundRecipe},
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::Result;

/// Declares the Grenade script and its start entry.
pub(crate) static GRENADE: EffectScript = EffectScript {
    name: "grenade",
    assets: &[],
    entries: &EffectScriptEntry::start(&Grenade),
};

/// Plays the explosion and reveals the recipients one per battle frame.
#[derive(Clone, Copy)]
struct Grenade;

/// Defines the age of the first reveal: the target events start after a delay of one frame.
const FIRST_REVEAL: u32 = 1;

impl EffectBehavior for Grenade {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe::at(
                    0x14,
                    EffectAnchor::source(PointSelection::Attachment(0)),
                )))?;
            if context.recipients > 0 {
                context
                    .branch(Some(0), 0)
                    .start(EffectOperation::ActorVisual(ActorVisual::recipient_impact(
                        0x2c, 0x1000,
                    )))?;
            }
        }
        // The target events scan the target mask from the lowest actor index, one actor per frame.
        let mut order: Vec<(u16, usize)> = context
            .recipient_points
            .iter()
            .enumerate()
            .map(|(recipient, point)| {
                (
                    point.as_ref().map_or(u16::MAX, |point| point.identity),
                    recipient,
                )
            })
            .collect();
        order.sort();
        let Some(index) = context.age.checked_sub(FIRST_REVEAL) else {
            return Ok(Flow::Running);
        };
        if let Some((_, recipient)) = order.get(index as usize) {
            context
                .branch(Some(*recipient), 0)
                .start(EffectOperation::RevealRecipient)?;
        }
        Ok(Flow::until(index as usize + 1 >= order.len()))
    }
}
