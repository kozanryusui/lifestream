//! Runs inspection behaviors with fixed cues and an optional repeated body.
//!
//! Inspection previews assemble operations from command-line inputs or static
//! scripts. Cues start at fixed invocation ages; the body starts at each emitter
//! birth with its body index. Production binding, randomness and presentation
//! own the results.

use crate::effect::{
    behavior::{births, EffectBehavior, EffectContext, Flow},
    recipe::EffectOperation,
};

use anyhow::Result;

/// Starts preview cues and repeated body births, then returns after the last start.
///
/// At an age shared by both, `before` cues start ahead of the body births and
/// `after` cues follow them.
#[derive(Clone)]
pub(super) struct PreviewTimeline {
    /// Operations and their invocation ages, started before same-age births.
    pub before: Vec<(u32, EffectOperation)>,
    /// Operation started at each birth; absence starts no bodies.
    pub body: Option<EffectOperation>,
    /// Invocation age of the first birth in 30 Hz ticks.
    pub start: u32,
    /// Number of body births.
    pub count: u32,
    /// Ticks between body births; zero starts every body at `start`.
    pub interval: u32,
    /// Operations and their invocation ages, started after same-age births.
    pub after: Vec<(u32, EffectOperation)>,
}

impl EffectBehavior for PreviewTimeline {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut effect = context.branch(None, 0);
        for (_, operation) in self.before.iter().filter(|(cue, _)| *cue == age) {
            effect.start(operation.clone())?;
        }
        if let Some(body) = &self.body {
            for birth in births(age, self.start, self.count, self.interval) {
                effect.birth(birth).start(body.clone())?;
            }
        }
        for (_, operation) in self.after.iter().filter(|(cue, _)| *cue == age) {
            effect.start(operation.clone())?;
        }
        let emission = match &self.body {
            Some(_) => self
                .start
                .saturating_add(self.count.saturating_sub(1).saturating_mul(self.interval)),
            None => 0,
        };
        let last = self
            .before
            .iter()
            .chain(&self.after)
            .map(|(cue, _)| *cue)
            .fold(emission, u32::max);
        Ok(if age >= last {
            Flow::Return
        } else {
            Flow::Running
        })
    }
}
