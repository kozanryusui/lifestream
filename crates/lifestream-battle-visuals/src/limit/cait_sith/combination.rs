//! Defines Combination, the Slots outcome that merges the party into a giant source.
//!
//! The action merges the present party members into the source and removes the
//! others from the battle. [`Combination`] presents that state: the source
//! grows to twice its scale, and the other party members fade out. Neither
//! change reverts when the effect ends; the merged battle state keeps them.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x29` at the screen center; starts the growth and the fades. |
//! | 0..=15 | The source's model scale grows by Q12 `0x100` per frame, `0x1000` in total. |
//! | 0..=14 | The other party members fade out over 14 frames and disappear. |
//! | 30 | Releases every recipient without a result display and returns. |
//!
//! The growth adds to the current scale, so it composes with Small.

use lifestream_battle::authoring::{
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ActorGroup, ActorGrowth, ActorVisibility, ActorVisibilityFade, EffectOperation,
        SoundRecipe, StageCoincident, StageSelection,
    },
    schema::{EffectScript, EffectScriptEntry},
};
use lifestream_fixed::Q12;

use anyhow::Result;

const GROWTH_SOUND: u16 = 0x29;

/// Declares the Combination entry; it uses no assets.
pub(crate) static COMBINATION: EffectScript = EffectScript {
    name: "combination",
    assets: &[],
    entries: &EffectScriptEntry::start(&Combination),
};

/// Grows the source, fades out the other party members and releases the recipients.
#[derive(Clone, Copy)]
struct Combination;

/// Defines the growth steps: Q12 `0x100` sixteen times gives `0x1000`.
const GROWTH_STEPS: u16 = 16;

/// Defines the fade duration in battle frames.
const VANISH_TICKS: u8 = 14;

/// Defines the return age: the delay starts at 30 and retires when it enters zero.
const LAST_AGE: u32 = 30;

impl EffectBehavior for Combination {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            let mut effect = context.branch(None, 0);
            effect.start(EffectOperation::sound(SoundRecipe::center(GROWTH_SOUND)))?;
            effect.start(EffectOperation::GrowActors(ActorGrowth {
                selection: StageSelection::Source,
                step: Q12(0x100).to_f32(),
                ticks: GROWTH_STEPS,
            }))?;
            effect.start(EffectOperation::ActorVisibility(ActorVisibility::Vanish {
                fade: ActorVisibilityFade {
                    selection: StageSelection::Others(ActorGroup::Party),
                    coincident: StageCoincident::Exclude,
                    ticks: VANISH_TICKS,
                },
                lease: None,
            }))?;
        }
        if age == LAST_AGE {
            for recipient in 0..context.recipients {
                context
                    .branch(Some(recipient), 0)
                    .start(EffectOperation::ReleaseRecipient)?;
            }
            return Ok(Flow::Return);
        }
        Ok(Flow::Running)
    }
}
