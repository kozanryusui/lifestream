//! Queues result groups that follow the primary action's animation.
//!
//! Resolution supplies drain, completion and reflected groups. This fixed system
//! waits for the preceding group's delivery and required workers before queuing
//! the next group. Reflected groups replay an indexed effect from the reflecting
//! actor, whose reveals deliver the group; actor-owned actions deliver them
//! directly. Existing reveal workers own actor reactions, numbers and displayed resources.

use super::{
    action::{ActionPlayback, PlaybackFault},
    completion::{SourceReaction, SourceReleased},
    cue::{CueSchedule, PendingReveal, ResultDelivery, RevealMode},
    resources::ResourceCommit,
    reveal::ReactionLease,
};
use crate::{
    action::result::VisualGroupKind,
    actor::{
        program::{ActorProgram, ProgramState, ReleaseLevel},
        tracks::PlacementTrack,
    },
    effect::{
        control::{EffectBinding, EffectControl, IndexedRequest, IndexedRequestKind},
        dispatch::EffectKey,
    },
    turn::clock::TimerHolds,
};

use bevy::prelude::*;

/// Queues after-action and reflected groups before fixed reveal delivery once primary workers release.
///
/// Paused scopes retain their queue. Each group uses the current source
/// invocation identity; replacement by its reaction therefore preserves the next
/// group's eligibility. Missing or failed source invocations cancel playback.
pub(crate) fn advance(
    mut commands: Commands,
    mut scopes: Query<
        (
            Entity,
            &ActionPlayback,
            &mut ResultDelivery,
            &mut EffectControl,
            Option<&SourceReaction>,
            &ChildOf,
        ),
        With<SourceReleased>,
    >,
    roots: Query<(&TimerHolds, Has<PlaybackFault>)>,
    programs: Query<(&ActorProgram, &ProgramState)>,
    required: Query<&ChildOf, Or<(With<CueSchedule>, With<ResourceCommit>, With<ReactionLease>)>>,
    tracks: Query<&PlacementTrack>,
) {
    for (scope, playback, mut delivery, mut effects, reaction, parent) in &mut scopes {
        let Ok((holds, fault)) = roots.get(parent.parent()) else {
            continue;
        };
        if holds.paused
            || fault
            || !delivery.pending.is_empty()
            || !effects.permits_continuation()
            || required.iter().any(|owner| owner.parent() == scope)
            || tracks.iter().any(|track| track.owner == playback.source)
        {
            continue;
        }
        let Ok(result) = &playback.resolved.outcome else {
            continue;
        };
        let Some((index, group)) = result.groups.iter().enumerate().find(|(_, group)| {
            group
                .hits
                .iter()
                .any(|hit| !delivery.delivered.contains(&hit.id))
        }) else {
            continue;
        };
        if matches!(group.kind, VisualGroupKind::Primary) {
            continue;
        }
        let owner = reaction.map_or(&playback.source, |reaction| &reaction.program);
        let Ok((program, state)) = programs.get(owner.actor) else {
            commands.entity(parent.parent()).insert(PlaybackFault {
                action: playback.resolved.id,
                description: "result-group source invocation is absent".to_owned(),
            });
            continue;
        };
        if program.id != *owner || matches!(state, ProgramState::Fault { .. }) {
            commands.entity(parent.parent()).insert(PlaybackFault {
                action: playback.resolved.id,
                description: "result-group source invocation was replaced or failed".to_owned(),
            });
            continue;
        }
        // A reaction group waits for the reacting stream. Other groups follow the
        // released opening stream at once, while closing streams such as the
        // step back home still play.
        if reaction.is_some() && program.release == ReleaseLevel::Bound {
            continue;
        }
        if let (
            VisualGroupKind::Reflected { .. },
            EffectBinding::Indexed {
                family, selector, ..
            },
        ) = (&group.kind, &effects.binding)
        {
            let key = EffectKey {
                family: *family,
                selector: *selector,
            };
            effects.requests.push(IndexedRequest {
                key,
                kind: IndexedRequestKind::Start,
                group: index,
            });
            continue;
        }
        for hit in &group.hits {
            if !delivery.delivered.contains(&hit.id) {
                delivery.pending.push_back(PendingReveal {
                    owner: *owner,
                    result: hit.id.clone(),
                    mode: RevealMode::Result,
                });
            }
        }
    }
}
