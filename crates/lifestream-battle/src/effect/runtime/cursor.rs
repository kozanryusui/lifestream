//! Owns the fixed clock and behavior state of an effect invocation.
//!
//! The cursor calls its behavior once per eligible tick and collects the
//! started operations in call order. Visual adapters discard failed batches and
//! retain faults; scope removal cancels the cursor.

use crate::effect::{
    behavior::{BehaviorTemplate, EffectBehavior, EffectContext, Flow, TickInputs},
    recipe::EffectOperation,
};

use anyhow::{ensure, Result};
use bevy::prelude::*;
use rand::rngs::SmallRng;
use std::panic::Location;

/// Maximum expanded operations an invocation starts during a fixed tick.
const TICK_BUDGET: usize = 16384;

/// Carries the branch context of a started operation to an execution adapter.
pub(crate) struct EffectEmission {
    /// Enclosing emitter's zero-based body index; zero outside emissions.
    pub birth_index: u16,
    /// Invocation-owned occurrence index; absent outside recipient branches.
    pub recipient: Option<usize>,
}

/// Carries a started operation with its source line and branch context.
pub(crate) struct EffectStep {
    /// Behavior-constructed operands, checked when started.
    pub operation: EffectOperation,
    /// Behavior source line that started the operation, reported by diagnostics.
    pub site: &'static Location<'static>,
    /// Recipient and emitter body context used to bind the operation.
    pub emission: EffectEmission,
    /// Reports whether the operation's parts skip the action continuation hold.
    pub detached: bool,
}

/// Owns the behavior state and the clock of an effect invocation.
///
/// Invocation adapters advance this cursor once per unpaused fixed tick, starting
/// at age zero. Root return emits no further work; visual tails remain owned by
/// the invocation's parent scope.
#[derive(Component)]
pub(crate) struct EffectCursor {
    /// Invocation-owned state created when the entry starts.
    behavior: Box<dyn EffectBehavior>,
    /// Latched after the behavior reports [`Flow::Return`].
    returned: bool,
    /// Latched after the behavior reports [`Flow::Release`] or [`Flow::Return`].
    released: bool,
    /// Invocation-owned age of the next eligible update, in battle frames.
    pub(crate) age: u32,
    /// Names of the condition waits that the last tick ended by timeout, for the caller's warning.
    pub(crate) expired_waits: Vec<&'static str>,
}

impl EffectCursor {
    /// Starts an entry's behavior at invocation age zero.
    pub fn new(entry: &dyn BehaviorTemplate) -> Self {
        Self {
            behavior: entry.start(),
            returned: false,
            released: false,
            age: 0,
            expired_waits: Vec::new(),
        }
    }

    /// Reports whether the behavior has returned.
    pub fn finished(&self) -> bool {
        self.returned
    }

    /// Reports whether the behavior has released the action's continuation hold.
    pub fn released(&self) -> bool {
        self.released
    }

    /// Advances a fixed tick and returns its operation batch in start order.
    ///
    /// Callers supply the tick's resolved [`TickInputs`] and the invocation's
    /// visual random stream, and discard failed batches before visual mutation.
    /// The behavior's draws advance `random` before the batch binds. Execution
    /// faults after 8192 ticks or when a tick exceeds its work budget.
    pub fn advance(
        &mut self,
        inputs: TickInputs<'_>,
        random: &mut SmallRng,
    ) -> Result<Vec<EffectStep>> {
        if self.returned {
            return Ok(Vec::new());
        }
        ensure!(self.age <= 8192, "effect invocation exceeds 8192 ticks");
        let mut context = EffectContext::new(self.age, inputs, random.clone(), TICK_BUDGET);
        let flow = self.behavior.tick(&mut context)?;
        *random = context.random;
        self.expired_waits = context.expired_waits;
        match flow {
            Flow::Running => self.age += 1,
            Flow::Release => {
                self.released = true;
                self.age += 1;
            }
            Flow::Return => {
                self.released = true;
                self.returned = true;
            }
        }
        Ok(context.tick.steps)
    }
}
