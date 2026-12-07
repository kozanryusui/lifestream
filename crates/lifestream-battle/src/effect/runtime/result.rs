//! Forwards required effect failures, publishes continuation holds and retires action-bound effect owners.
//!
//! An effect holds its action until its root returns or releases and its
//! holding parts end; see [`hold`] for the parts that do not hold.
//!
//! Execution retains result authority on the effect owner. Fixed failure forwarding
//! requests action cancellation before completion checks; drainage then retires
//! owners whose accepted cues belong to the action's delivery queue.

use super::{
    binding::EffectResults,
    completion::{EffectDrained, EffectResource},
    invocation::{EffectFault, EffectInvocation, EffectPlacement, EffectReleased},
};
use crate::{
    action::result::ActorReaction,
    actor::{
        appearance::{fade::TintFadeLease, status::ScaleGrowth, ActorDisplay},
        auxiliary::AuxiliaryLifetime,
        staging::{pose::StagedActor, FrozenStatus, HeldMotion, HiddenActors},
    },
    arena::fade::ArenaFade,
    camera::{
        modifier::{focal::CameraFocal, pan::CameraPan, CameraModifier},
        words::WordCamera,
    },
    combatant::ActorIdentity,
    effect::{
        control::EffectControl,
        lightning::Lightning,
        line::LinePool,
        lock::BattleLock,
        marker::ScreenMarker,
        mesh::MeshSequence,
        particle::field::ParticleField,
        point::PointPool,
        polygon::PolygonPool,
        screen_layer::ScreenLayer,
        shard::ShardPool,
        sprite::sequence::SpriteSequence,
        trail::{quads::QuadTrail, Trail},
    },
    presentation::{
        action::{ActionPlayback, PlaybackFault},
        sound::SoundRequest,
    },
};
use lifestream_media::audio::SoundVoice;

use bevy::{ecs::system::SystemParam, platform::collections::HashMap, prelude::*};
use lifestream_formats::StatusEffect;

/// Marks an effect part that does not hold action continuation.
///
/// Invocation execution inserts this on the parts of detached operations and
/// on every part that an invocation starts after it releases its action. The
/// original runs these parts in its actor callback pool, which the next action
/// does not wait for. [`hold`] skips them; drainage and cancellation treat them
/// as other parts. The marker stays until the part ends.
#[derive(Component)]
pub(crate) struct EffectDetached;

/// Requests action cancellation for failed required effects after fixed execution.
///
/// Run before drainage and presentation recovery in [`FixedUpdate`]. Execution
/// already logs the failure; this system supplies the action identity needed to
/// release command ownership and cancel its remaining presentation workers. An
/// effect that released its action cancels only its own tails.
///
/// Recipients that the action removes from the battle, and recipients whose
/// resolved death makes them disappear, leave the display here. The failed
/// effect's hiding leases end on this update and the action cancellation runs
/// on a later update, so the display publication of this update would
/// otherwise show these actors again for a frame.
pub(crate) fn abort(
    mut commands: Commands,
    effects: Query<(&EffectFault, &EffectResults), Without<EffectReleased>>,
    scopes: Query<(&ActionPlayback, &ChildOf)>,
    faults: Query<&PlaybackFault>,
    mut displays: Query<(&ActorIdentity, &mut ActorDisplay)>,
) {
    for (fault, results) in &effects {
        let Ok((playback, parent)) = scopes.get(results.scope) else {
            continue;
        };
        if let Ok(outcome) = &playback.resolved.outcome {
            for hit in outcome.groups.iter().flat_map(|group| &group.hits) {
                for (identity, mut display) in &mut displays {
                    if identity.id != hit.target {
                        continue;
                    }
                    let removed = outcome.removed.contains(&hit.target);
                    let disappeared = matches!(hit.presentation.reaction, ActorReaction::Split)
                        && hit.after.statuses.contains(&StatusEffect::Death);
                    if removed || disappeared {
                        display.eligible = false;
                    }
                }
            }
        }
        if !faults.contains(parent.parent()) {
            commands.entity(parent.parent()).insert(PlaybackFault {
                action: playback.resolved.id,
                description: fault.description.clone(),
            });
        }
    }
}

/// Removes action-bound effect owners after drainage in [`FixedUpdate`].
///
/// Run after failure forwarding and drainage, before completed action collection.
/// Accepted reveal requests retain action ownership after effect root return.
pub(crate) fn retire(
    mut commands: Commands,
    effects: Query<Entity, (With<EffectResults>, With<EffectDrained>)>,
) {
    for entity in &effects {
        commands.entity(entity).despawn();
    }
}

/// Reports whether a part draws its last sample on the current update.
///
/// Part controllers remove a part on the update after its last sample. The
/// original's workers retire on the call that draws their last frame, so
/// [`hold`] stops counting a part on the update on which this returns `true`.
/// Implementors read the state that their controller left for this update.
pub(crate) trait LastSample {
    /// Returns `true` when the next controller update removes the part.
    fn last_sample(&self) -> bool;
}

impl LastSample for ArenaFade {
    fn last_sample(&self) -> bool {
        !self.held && usize::from(self.age) + 1 >= self.samples.len()
    }
}

/// Latches an effect owner whose root no longer holds and whose holding parts have ended.
///
/// [`hold`] inserts this at the end of the effect pass on the first update on
/// which the owner's root has returned or released and no holding part
/// remains. It stands for the original's empty primary effect task pool: the
/// original's drained guards read only that pool, so [`EffectDetached`] parts,
/// sounds, resources and battle locks do not delay it. Root return and release
/// latch and later births of a released root are detached, so the marker stays
/// valid until owner removal. [`BattleLock`] leases with a drained release and
/// behaviors that wait for drainage read it on the next update.
#[derive(Component)]
pub(crate) struct EffectPrimaryDrained;

/// Reads the part state that decides whether an effect part holds the action.
#[derive(SystemParam)]
pub(crate) struct HoldingParts<'w, 's> {
    /// Owner children that can hold, with their optional controller states.
    parts: Query<
        'w,
        's,
        (
            (
                Option<&'static ArenaFade>,
                Option<&'static SpriteSequence>,
                Option<&'static MeshSequence>,
                Option<&'static PolygonPool>,
                Option<&'static Trail>,
                Option<&'static QuadTrail>,
                Option<&'static ScreenLayer>,
                Option<&'static ShardPool>,
            ),
            (
                Option<&'static Lightning>,
                Option<&'static ScreenMarker>,
                Option<&'static CameraModifier>,
                Option<&'static CameraFocal>,
                Option<&'static CameraPan>,
                Option<&'static WordCamera>,
                Option<&'static ParticleField>,
                Option<&'static PointPool>,
            ),
            (
                Option<&'static LinePool>,
                Option<&'static TintFadeLease>,
                Option<&'static HiddenActors>,
                Option<&'static HeldMotion>,
                Option<&'static FrozenStatus>,
                Option<&'static StagedActor>,
                Option<&'static ScaleGrowth>,
                Option<&'static AuxiliaryLifetime>,
            ),
        ),
        (
            Without<EffectDetached>,
            Without<SoundRequest>,
            Without<SoundVoice>,
            Without<EffectResource>,
            Without<BattleLock>,
        ),
    >,
}

impl HoldingParts<'_, '_> {
    /// Reports whether `part` holds the action after this update.
    ///
    /// A part holds until the update of its last sample. Parts without a
    /// [`LastSample`] controller hold until their controller removes them.
    fn holds(&self, part: Entity) -> bool {
        let Ok((first, second, third)) = self.parts.get(part) else {
            return false;
        };
        let (fade, sprite, mesh, polygon, trail, quads, layer, shard) = first;
        let (lightning, marker, modifier, focal, pan, words, field, points) = second;
        let (lines, actor_fade, hidden, held, frozen, staged, growth, model) = third;
        let states: [Option<&dyn LastSample>; 24] = [
            fade.map(|state| state as &dyn LastSample),
            sprite.map(|state| state as &dyn LastSample),
            mesh.map(|state| state as &dyn LastSample),
            polygon.map(|state| state as &dyn LastSample),
            trail.map(|state| state as &dyn LastSample),
            quads.map(|state| state as &dyn LastSample),
            layer.map(|state| state as &dyn LastSample),
            shard.map(|state| state as &dyn LastSample),
            lightning.map(|state| state as &dyn LastSample),
            marker.map(|state| state as &dyn LastSample),
            modifier.map(|state| state as &dyn LastSample),
            focal.map(|state| state as &dyn LastSample),
            pan.map(|state| state as &dyn LastSample),
            words.map(|state| state as &dyn LastSample),
            field.map(|state| state as &dyn LastSample),
            points.map(|state| state as &dyn LastSample),
            lines.map(|state| state as &dyn LastSample),
            actor_fade.map(|state| state as &dyn LastSample),
            hidden.map(|state| state as &dyn LastSample),
            held.map(|state| state as &dyn LastSample),
            frozen.map(|state| state as &dyn LastSample),
            staged.map(|state| state as &dyn LastSample),
            growth.map(|state| state as &dyn LastSample),
            model.map(|state| state as &dyn LastSample),
        ];
        !states.iter().flatten().any(|state| state.last_sample())
    }
}

/// Publishes running effect roots and holding effect parts before action completion in [`FixedUpdate`].
///
/// Each action scope receives the count of its action-bound effect owners
/// that still run an unreleased root or own a holding part. Every direct child
/// of an owner holds until it ends, because the original's next action waits
/// until its primary effect task pool is empty and almost every effect worker
/// runs in that pool. These children do not hold:
///
/// | Child | Reason |
/// | --- | --- |
/// | Sound requests and voices | The sound driver plays them outside the task pools. |
/// | Capture resources and battle locks | They stand for state, not tasks; they end with the visuals or their own clock. |
/// | [`EffectDetached`] parts | The original runs them in the actor pool, which the gate does not read. |
/// | Parts on the update of their last sample ([`LastSample`]) | The original's worker retires on the call that draws its last frame. |
///
/// Parts whose controller removes them on the update on which their content
/// ends (point and line pools whose points leave their bounds, particles that
/// fall below their plane) stop holding on that update. Every effect owner,
/// also one without an action, receives [`EffectPrimaryDrained`] once it no
/// longer holds. Actor continuation reads the count next tick.
pub(crate) fn hold(
    mut commands: Commands,
    mut scopes: Query<(Entity, &mut EffectControl)>,
    owners: Query<
        (
            Entity,
            Option<&EffectResults>,
            Has<EffectInvocation>,
            Has<EffectReleased>,
            Option<&Children>,
            Has<EffectPrimaryDrained>,
        ),
        With<EffectPlacement>,
    >,
    parts: HoldingParts,
) {
    let mut pending: HashMap<Entity, usize> = HashMap::new();
    for (owner, results, running, released, children, drained) in &owners {
        let holding = (running && !released)
            || children.is_some_and(|children| children.iter().any(|child| parts.holds(child)));
        if holding {
            if let Some(results) = results {
                *pending.entry(results.scope).or_default() += 1;
            }
        } else if !drained {
            commands.entity(owner).insert(EffectPrimaryDrained);
        }
    }
    for (scope, mut control) in &mut scopes {
        control.pending_effects = pending.get(&scope).copied().unwrap_or(0);
    }
}
