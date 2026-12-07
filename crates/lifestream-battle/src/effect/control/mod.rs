//! Receives actor effect requests and owns their action continuation gate.
//!
//! Action selection establishes a dispatch binding. Actor execution queues indexed
//! loading and startup while fixed consumers resolve scene assets and result
//! occurrences. Pending requests, running roots and the holding parts of
//! their effects hold continuation. Delayed starts retain their actor
//! invocation; scope teardown cancels pending work.

pub(crate) mod delayed;

use crate::{
    effect::dispatch::EffectKey,
    presentation::selection::{EffectFamily, PlaybackPlan},
};

use anyhow::{bail, ensure, Result};
use bevy::prelude::*;
use lifestream_formats::battle::ActorControl;

/// Selects the producer of action visual work.
#[derive(Debug)]
pub(crate) enum EffectBinding {
    /// Gives result cues and continuation to actor choreography when the definition has no effect.
    ActorOwned,
    /// Selects a definition by command family and local identity.
    Indexed {
        /// Action-selected family retained until replacement.
        family: EffectFamily,
        /// Family-local selector supplied by the action definition.
        selector: u8,
        /// Latches when startup has loaded the assets of this binding;
        /// replacement starts a new binding without it.
        loaded: bool,
    },
}

/// Selects the fixed operation required by an accepted indexed request.
#[derive(Debug)]
pub(crate) enum IndexedRequestKind {
    /// Loads the selected definition's assets and latches readiness.
    Load,
    /// Starts the selected definition's ordinary entry.
    Start,
    /// Starts the selected definition's alternate entry.
    StartAlternate,
}

/// Retains an accepted dispatch request until fixed startup consumes it.
#[derive(Debug)]
pub(crate) struct IndexedRequest {
    /// Actor-selected dispatch key captured when the request is accepted.
    pub key: EffectKey,
    /// Actor-selected loading or startup operation retained until consumption.
    pub kind: IndexedRequestKind,
    /// Result group bound at startup; zero binds every primary group.
    pub group: usize,
}

/// Owns an action's dispatch requests and continuation holds.
///
/// Action selection inserts this on the scope. Actor execution appends requests;
/// fixed startup consumes them after model-point publication. Successful asset
/// loading latches [`EffectBinding::Indexed::loaded`] for the current binding. Running roots publish
/// their hold before completion; actors consume that latch on the following tick.
#[derive(Component, Debug)]
pub(crate) struct EffectControl {
    /// Action-selected producer, authoritative until an actor replacement request.
    pub binding: EffectBinding,
    /// Actor-produced requests in acceptance order, retained until fixed consumption.
    pub requests: Vec<IndexedRequest>,
    /// Scope-owned count of delayed starts; scheduling acquires a hold before deferred creation.
    pub pending_delays: u32,
    /// Fixed-sampled count of the scope's effect owners with a running root or
    /// a holding part, authoritative until the next effect pass.
    pub pending_effects: usize,
    /// Latches once the actor requests loading or startup of the indexed effect.
    ///
    /// An effect that no actor stream requests holds no continuation; the
    /// transformation Limits play their streams without one.
    pub requested: bool,
}

impl EffectControl {
    /// Selects actor-owned choreography for absent effects or an indexed dispatch binding.
    pub fn new(plan: &PlaybackPlan) -> Self {
        let binding = match (&plan.family, plan.effect) {
            (_, None) => EffectBinding::ActorOwned,
            (family, Some(selector)) => EffectBinding::Indexed {
                family: *family,
                selector,
                loaded: false,
            },
        };
        Self {
            binding,
            requests: Vec::new(),
            pending_delays: 0,
            pending_effects: 0,
            requested: false,
        }
    }

    /// Reports whether the ready or unrequested producer permits action continuation.
    pub fn permits_continuation(&self) -> bool {
        let ready = match &self.binding {
            EffectBinding::ActorOwned => true,
            EffectBinding::Indexed { loaded, .. } => *loaded,
        };
        (ready || !self.requested)
            && self.requests.is_empty()
            && self.pending_delays == 0
            && self.pending_effects == 0
    }

    /// Queues loading and startup or reports the current continuation gate.
    ///
    /// Accepted indexed requests acquire a hold before actor fetching resumes.
    /// A wait with no loading, queued request or delayed start leaves the effect
    /// unstarted and passes, so an unstarted effect cannot retain the actor.
    pub fn apply(&mut self, operation: &ActorControl) -> Result<bool> {
        let kind = match operation {
            ActorControl::ReplaceEffect { effect } => {
                self.binding = EffectBinding::Indexed {
                    family: EffectFamily::Magic,
                    selector: *effect,
                    loaded: false,
                };
                return Ok(true);
            }
            ActorControl::RetryPreparation => {
                return Ok(!self
                    .requests
                    .iter()
                    .any(|request| matches!(request.kind, IndexedRequestKind::Load)))
            }
            ActorControl::WaitEffects => {
                // A stream that waits before it prepares its effect continues without it
                // (Tifa's second and later Limit strikes play no indexed effect).
                let unloaded = matches!(self.binding, EffectBinding::Indexed { loaded: false, .. });
                if unloaded && self.requests.is_empty() && self.pending_delays == 0 {
                    self.binding = EffectBinding::ActorOwned;
                }
                return Ok(self.permits_continuation());
            }
            ActorControl::PrepareEffect => IndexedRequestKind::Load,
            ActorControl::StartEffect => IndexedRequestKind::Start,
            ActorControl::StartAlternateEffect => IndexedRequestKind::StartAlternate,
            _ => bail!("effect adapter received unsupported control {operation:?}"),
        };
        match &self.binding {
            EffectBinding::ActorOwned => Ok(true),
            EffectBinding::Indexed {
                family, selector, ..
            } => {
                ensure!(
                    self.requests.len() < 256,
                    "effect request queue exceeds its fixed budget"
                );
                self.requested = true;
                self.requests.push(IndexedRequest {
                    key: EffectKey {
                        family: *family,
                        selector: *selector,
                    },
                    kind,
                    group: 0,
                });
                Ok(true)
            }
        }
    }
}
