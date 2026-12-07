//! Bounds the lifetime of effect invocations so that a stalled effect cannot freeze the battle.
//!
//! [`super::invocation::spawn`] attaches an [`EffectDeadline`] to every
//! invocation owner. [`enforce`] ages it on unpaused battle frames and
//! force-completes the owner when one of two limits passes:
//!
//! | Limit | Battle frames | Reason |
//! | --- | --- | --- |
//! | [`LIFETIME`] from birth | 3600 (240 seconds at 15 Hz) | Roots that never return. The longest definition, Super Nova, returns at main counter 1717 after its arena-angle gate. |
//! | [`TAIL`] after the root returns or releases | 300 (20 seconds) | Parts that never end. After return no new holding part starts; the longest observed holding tail is 40 frames (Deadsef's actor hiding lease). |
//!
//! The tail limit applies while the owner still holds its action: it uses
//! the root's own return or release age, so each definition receives a bound
//! derived from its own timeline. Force-completion queues every undelivered
//! result of the owner for presentation, removes all parts, battle locks and
//! leases with the owner's children, latches root return and logs a warning
//! that names the definition and entry. A capture that passes its rendering
//! cap before its owner drains requests the same completion through
//! [`EffectOverdue`]. The action then continues through
//! the normal completion path. The original has no such bound; it can wait
//! forever, for example for a cross-effect signal that never comes.

use super::{
    binding::EffectResults,
    completion::EffectReturned,
    invocation::{EffectFault, EffectInvocation, EffectReleased},
    result::EffectPrimaryDrained,
    EffectCursor,
};
use crate::{
    effect::capture::CaptureBindings,
    presentation::{
        action::{ActionPlayback, PlaybackFault},
        cue::{PendingReveal, ResultDelivery, RevealMode},
    },
    turn::clock::TimerHolds,
};

use bevy::prelude::*;
use log::warn;

/// Defines the maximum invocation lifetime in battle frames: 240 seconds at 15 Hz.
pub(crate) const LIFETIME: u32 = 3600;

/// Defines the battle frames a returned or released owner may keep holding its action: 20 seconds at 15 Hz.
pub(crate) const TAIL: u32 = 300;

/// Requests forced completion of an effect owner on this update.
///
/// Capture sources insert this when their rendering cap passes before the
/// owner drains. [`enforce`] consumes it with the owner's deadline.
#[derive(Component)]
pub(crate) struct EffectOverdue;

/// Bounds the lifetime of an effect invocation owner.
///
/// [`super::invocation::spawn`] inserts this on the owner. [`enforce`] owns the
/// clock and removes the component when it force-completes the owner. It
/// stays until owner removal otherwise.
#[derive(Component)]
pub(crate) struct EffectDeadline {
    /// Scene root supplying pause and playback-fault state.
    pub root: Entity,
    /// Definition and entry name that the warning reports.
    pub label: String,
    /// Elapsed unpaused battle frames since birth.
    pub age: u32,
    /// Age at which the root returned or released; `None` while it holds.
    pub settled: Option<u32>,
}

/// Force-completes effect owners whose deadline passed, after invocation execution in [`FixedUpdate`].
///
/// Runs on due battle frames after [`super::invocation::advance`] and before
/// drainage, so drainage, owner retirement and the continuation hold see the
/// removed parts on the same update. Pause and scene playback faults hold the
/// clock. Faulted owners need no completion; their deadline is removed.
pub(crate) fn enforce(
    mut commands: Commands,
    roots: Query<(Option<&TimerHolds>, Option<&PlaybackFault>)>,
    mut owners: Query<(
        Entity,
        &mut EffectDeadline,
        Option<&EffectResults>,
        Has<EffectInvocation>,
        Has<EffectReleased>,
        Has<EffectPrimaryDrained>,
        Has<EffectFault>,
        Has<EffectOverdue>,
    )>,
    mut scopes: Query<(&ActionPlayback, &mut ResultDelivery)>,
) {
    for (owner, mut deadline, results, running, released, drained, faulted, overdue) in &mut owners
    {
        if faulted {
            commands.entity(owner).remove::<EffectDeadline>();
            continue;
        }
        let Ok((holds, fault)) = roots.get(deadline.root) else {
            continue;
        };
        if fault.is_some() || holds.is_some_and(|holds| holds.paused) {
            continue;
        }
        deadline.age = deadline.age.saturating_add(1);
        let age = deadline.age;
        if !running || released {
            deadline.settled.get_or_insert(age);
        }
        let tail = deadline
            .settled
            .is_some_and(|settled| !drained && age - settled >= TAIL);
        let reason = if overdue {
            "a capture passed its rendering cap"
        } else if tail {
            "its parts outlived the root by the tail limit"
        } else if age >= LIFETIME {
            "it reached the lifetime limit"
        } else {
            continue;
        };
        warn!(
            "Battle effect {} passed its deadline after {age} battle frames ({reason}); forcing completion",
            deadline.label
        );
        if let Some(results) = results {
            if let Ok((playback, mut delivery)) = scopes.get_mut(results.scope) {
                for result in &results.bindings.results {
                    let pending = delivery
                        .pending
                        .iter()
                        .any(|pending| pending.result == *result);
                    if result.action == playback.resolved.id
                        && !pending
                        && !delivery.delivered.contains(result)
                    {
                        delivery.pending.push_back(PendingReveal {
                            owner: results.bindings.source,
                            result: result.clone(),
                            mode: RevealMode::Result,
                        });
                    }
                }
            }
        }
        commands
            .entity(owner)
            .despawn_children()
            .remove::<(
                EffectInvocation,
                EffectCursor,
                CaptureBindings,
                EffectDeadline,
                EffectOverdue,
            )>()
            .insert((EffectReturned, EffectReleased));
    }
}
