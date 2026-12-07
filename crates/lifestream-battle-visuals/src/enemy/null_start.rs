//! Defines enemy effect `0x9d`, whose dispatch entry has no start routine.
//!
//! No scene attack selects `0x9d`. The original's enemy effect table holds a null start for it, and
//! the dispatcher skips null starts: the effect loads no resources, draws nothing, plays no sound
//! and queues no result display. [`NULL_START`](crate::enemy::null_start::NULL_START) releases
//! every recipient on age 0 and returns: the results apply without a number, reaction or
//! disappearance.

use lifestream_battle::authoring::{
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::EffectOperation,
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::Result;

/// Declares the empty dispatch entry of enemy effect `0x9d`.
pub(crate) static NULL_START: EffectScript = EffectScript {
    name: "null_start",
    assets: &[],
    entries: &EffectScriptEntry::start(&NullStart),
};

/// Releases every recipient without presentation and returns at once.
#[derive(Clone, Copy)]
struct NullStart;

impl EffectBehavior for NullStart {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        for index in 0..context.recipients {
            context
                .branch(Some(index), 0)
                .start(EffectOperation::ReleaseRecipient)?;
        }
        Ok(Flow::Return)
    }
}
