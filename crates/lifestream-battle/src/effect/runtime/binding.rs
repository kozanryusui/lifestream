//! Binds effect placement and resolved action occurrences before execution.
//!
//! Callers select visual inputs or attach an action's immutable result identities.
//! Action bindings live on the invocation owner through root return and drainage.
//! Result operations transfer accepted reveals to action-owned delivery queues.

use super::invocation::EffectPlacement;
use crate::{
    action::result::{ActionResult, HitOutcome, ResultId},
    actor::program::ProgramId,
    effect::behavior::EffectOutcome,
};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::StatusEffect;

/// Binds result slots to the source invocation and its resolved occurrences.
pub(crate) struct ResultBindings {
    /// Action-owned source identity authorizing pending presentation cues.
    pub source: ProgramId,
    /// Scene actor whose model points source anchors sample; a reflected group uses its reflector.
    pub origin: Entity,
    /// Caller-selected occurrence identities indexed by definition-local result slot.
    pub results: Vec<ResultId>,
    /// Caller-bound actor entities aligned with occurrence identities in resolution order.
    pub recipients: Vec<Entity>,
    /// Combat actors that are living targets when the effect starts, in ascending identity order.
    ///
    /// The list does not change while the effect runs.
    pub living: Vec<Entity>,
}

impl ResultBindings {
    /// Describes each bound occurrence's outcome in recipient order.
    ///
    /// [`EffectOutcome::removed`] stays false; the invocation fills it from the
    /// recipients' target relations.
    ///
    /// `result` must be the action result that owns the bound occurrences; an
    /// absent occurrence or a mismatched identity returns an error.
    pub fn outcomes(&self, result: &ActionResult) -> Result<Vec<EffectOutcome>> {
        ensure!(
            self.results.len() == self.recipients.len(),
            "effect result bindings and recipients differ in length"
        );
        self.results
            .iter()
            .zip(&self.recipients)
            .enumerate()
            .map(|(index, (id, recipient))| {
                let hit = result
                    .groups
                    .get(id.group)
                    .and_then(|group| group.hits.get(id.hit))
                    .context("effect result occurrence is absent")?;
                ensure!(
                    hit.id == *id,
                    "effect result occurrence identity differs from its binding"
                );
                Ok(EffectOutcome {
                    amount: match &hit.outcome {
                        HitOutcome::Amount { points, .. } => Some(*points),
                        _ => None,
                    },
                    hit: !matches!(hit.outcome, HitOutcome::Miss),
                    killed: !hit.before.statuses.contains(&StatusEffect::Death)
                        && hit.after.statuses.contains(&StatusEffect::Death),
                    removed: result.removed.contains(&hit.target),
                    first: !self
                        .recipients
                        .iter()
                        .take(index)
                        .any(|earlier| earlier == recipient),
                })
            })
            .collect()
    }
}

/// Selects the presentation authority supplied when an effect starts.
pub(crate) enum EffectInputs {
    /// Supplies placement and actor bindings for cosmetic execution.
    Visual {
        /// Caller-captured world placement, actor slots and visual seed.
        placement: EffectPlacement,
    },
    /// Binds resolved action occurrences for required presentation execution.
    Action {
        /// Caller-captured world placement, actor slots and visual seed.
        placement: EffectPlacement,
        /// Action-owned source identity and immutable occurrence bindings.
        results: ResultBindings,
    },
}

/// Retains action result authority throughout an effect owner's lifetime.
///
/// Invocation startup inserts this component. Execution checks the source and
/// scope before advancing. Action completion waits for its running root; fault
/// forwarding and retirement consume the binding after execution.
#[derive(Component)]
pub(crate) struct EffectResults {
    /// Caller-selected action scope owning accepted reveal requests.
    pub scope: Entity,
    /// Action-owned source identity and definition-local occurrence bindings.
    pub bindings: ResultBindings,
}
