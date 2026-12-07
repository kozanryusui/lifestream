//! Advances effect entries and emits operations for presentation execution.
//!
//! Invocation owners keep a cursor alongside their bound anchors. Each fixed
//! tick calls the entry's behavior and binds the operations it starts.
//! Sprites and sounds retain independent child lifetimes; accepted result cues
//! transfer to action-owned presentation delivery.

pub(crate) mod binding;
pub(crate) mod result;

pub(crate) mod completion;
mod cursor;
pub(crate) mod deadline;
pub(crate) mod invocation;

/// Publishes cursor progress and ordered operation batches to invocation adapters.
pub(crate) use cursor::{EffectCursor, EffectEmission, EffectStep};
