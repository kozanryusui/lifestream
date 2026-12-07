//! Holds operations that a behavior starts at later ages.
//!
//! Behaviors that plan work ahead, such as a hit that lands frames after its
//! projectile starts, add each operation with its start age and recipient.
//! [`Timeline::start_due`] then starts every entry whose age has come, in the
//! order the behavior added them.

use super::behavior::EffectContext;
use super::recipe::EffectOperation;

use anyhow::Result;

/// Holds operations with their start ages and recipient branches.
///
/// The behavior owns the timeline and calls [`Timeline::start_due`] once per
/// tick. Entries whose age is at or below the current age start, so an entry
/// added for a past age starts on the next call.
#[derive(Clone, Debug, Default)]
pub struct Timeline {
    /// Entries in the order the behavior added them: start age in battle
    /// frames, recipient branch and operation.
    entries: Vec<(u32, Option<usize>, EffectOperation)>,
}

impl Timeline {
    /// Creates an empty timeline.
    pub const fn new() -> Timeline {
        Timeline {
            entries: Vec::new(),
        }
    }

    /// Adds an operation that starts at `age` on the branch of `recipient`.
    pub fn at(&mut self, age: u32, recipient: Option<usize>, operation: EffectOperation) {
        self.entries.push((age, recipient, operation));
    }

    /// Returns whether no operation waits.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Starts the operations due at `age` or earlier and drops them.
    ///
    /// Operations start in the order the behavior added them, on branch birth
    /// zero of their recipient.
    pub fn start_due(&mut self, context: &mut EffectContext, age: u32) -> Result<()> {
        let (due, later): (Vec<_>, Vec<_>) = self
            .entries
            .drain(..)
            .partition(|(start, _, _)| *start <= age);
        self.entries = later;
        for (_, recipient, operation) in due {
            context.branch(recipient, 0).start(operation)?;
        }
        Ok(())
    }
}
