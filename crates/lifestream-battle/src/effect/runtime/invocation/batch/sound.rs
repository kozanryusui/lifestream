//! Prepares sound requests with their voice and stereo position source.
//!
//! Anchored and actor placements capture a world position at birth; fixed
//! placements keep a pan. Submission queues the request under the invocation.

use super::{
    anchors::{AnchorSampler, CapturedAnchors},
    PreparedOperation,
};
use crate::{
    effect::recipe::{ActorSlot, SoundPlacement, SoundRecipe, SoundVoice},
    presentation::sound::{SoundAnchor, SoundRequest, VoiceMode, VoiceSlot},
};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_types::{SoundChannel, SoundPan};
use rand::rngs::SmallRng;

/// Captures a sound's position source and selects its voice.
pub(super) fn prepare(
    voice: &SoundVoice,
    recipe: &SoundRecipe,
    sampler: &AnchorSampler,
    saved: &CapturedAnchors,
    random: &mut SmallRng,
) -> Result<PreparedOperation> {
    let (mode, slot) = match voice {
        // Channel sounds repeat their atlas loop region until a later sound or the
        // effect ends them.
        SoundVoice::Channel(channel) => (VoiceMode::Atlas, VoiceSlot::Channel(*channel)),
        SoundVoice::Group => (VoiceMode::Once, VoiceSlot::Preloaded),
        SoundVoice::Loop => (VoiceMode::Loop, VoiceSlot::Channel(SoundChannel::Channel1)),
    };
    let anchor = match &recipe.placement {
        SoundPlacement::Anchor { anchor } => {
            let (captured, _) = sampler.sample(anchor, saved, random)?;
            SoundAnchor::World {
                position: captured.anchor,
            }
        }
        SoundPlacement::Center => SoundAnchor::Fixed {
            pan: SoundPan::center(),
        },
        SoundPlacement::Fixed { pan } => SoundAnchor::Fixed {
            pan: SoundPan::from_normalized(*pan),
        },
        SoundPlacement::Recipients | SoundPlacement::Actors { .. } => {
            let slots = match &recipe.placement {
                SoundPlacement::Actors { actors } => actors.clone(),
                _ => (0..sampler.placement.actors.len()).map(ActorSlot).collect(),
            };
            let mut position = Vec3::ZERO;
            for slot in &slots {
                let entity = sampler
                    .placement
                    .actors
                    .get(slot.0)
                    .context("effect sound actor slot is absent")?;
                let (points, _, _, _) = sampler
                    .actors
                    .get(*entity)
                    .context("effect sound actor is absent")?;
                let point = points
                    .fixed
                    .as_ref()
                    .and_then(|points| points.first())
                    .context("effect sound actor model point is absent")?;
                position += point.translation();
            }
            ensure!(
                !slots.is_empty(),
                "effect sound has no position contributors"
            );
            position /= slots.len() as f32;
            ensure!(position.is_finite(), "effect sound position is non-finite");
            SoundAnchor::World { position }
        }
    };
    Ok(PreparedOperation::Sound {
        request: SoundRequest {
            sound: recipe.sound,
            anchor,
            mode,
            slot,
        },
    })
}
