//! Prepares result reveal, retirement and release cues.
//!
//! Preparation checks that the bound occurrence belongs to the action that
//! owns the invocation. Submission queues the cue on the action scope.

use super::{anchors::AnchorSampler, PreparedOperation};
use crate::{
    effect::recipe::{EffectOperation, ResultSlot},
    presentation::{
        action::ActionPlayback,
        cue::{PendingReveal, ResultDelivery, RevealMode},
    },
};

use anyhow::{anyhow, ensure, Context as ContextExt, Result};
use bevy::prelude::*;

/// Binds the result occurrence of a reveal operation.
///
/// `operation` is [`EffectOperation::RevealResult`], [`EffectOperation::RevealRecipient`],
/// [`EffectOperation::RetireRecipient`] or [`EffectOperation::ReleaseRecipient`];
/// recipient forms read the sampler's recipient branch.
pub(super) fn prepare(
    operation: &EffectOperation,
    sampler: &AnchorSampler,
    scopes: &Query<(&ActionPlayback, &mut ResultDelivery)>,
) -> Result<PreparedOperation> {
    let mode = match operation {
        EffectOperation::RetireRecipient => RevealMode::Retire,
        EffectOperation::ReleaseRecipient => RevealMode::Release,
        _ => RevealMode::Result,
    };
    let slot = match operation {
        EffectOperation::RevealResult(slot) => *slot,
        _ => ResultSlot(
            sampler
                .recipient
                .context("effect reveal requires a recipient branch")?,
        ),
    };
    let results = sampler
        .results
        .context("effect result bindings are absent")?;
    let result = results
        .bindings
        .results
        .get(slot.0)
        .context("effect result slot is absent")?;
    let (playback, _) = scopes
        .get(results.scope)
        .context("effect result action scope is absent")?;
    ensure!(
        result.action == playback.resolved.id,
        "effect result belongs to another action"
    );
    let outcome = playback
        .resolved
        .outcome
        .as_ref()
        .map_err(|failure| anyhow!("{failure}"))?;
    let hit = outcome
        .groups
        .get(result.group)
        .and_then(|group| group.hits.get(result.hit))
        .context("effect result occurrence is absent")?;
    ensure!(
        hit.id == *result,
        "effect result occurrence identity differs from its binding"
    );
    Ok(PreparedOperation::Reveal {
        scope: results.scope,
        reveal: PendingReveal {
            owner: results.bindings.source,
            result: result.clone(),
            mode,
        },
    })
}
