//! Stabilizes actor HP and status combinations at combat mutation boundaries.
//!
//! Hit resolution applies these rules before producing its result snapshot.
//! Fixed status processing applies them to AI writes and timer changes before
//! command selection, and resets the Reflect bounce count on Reflect entry. Callers retain ownership of reaction and display timing.
//! Death also ends a transformation and queues the stream that restores the model.

use crate::{
    action::{result::ResolvedActions, target::TargetRelations},
    combatant::{
        affinities::Affinities,
        limit::LimitGauge,
        modifiers::StatModifiers,
        state::{ActorFlags, AiActor, LiveVitals, Vitals},
        status::{StatusSet, StatusState},
        transform::Transformation,
        ActorIdentity,
    },
    presentation::{action::ActivePlayback, resources::MaximaDue},
    turn::{
        atb::AtbState,
        clock::TimerHolds,
        command::{BattleCommand, PendingCommands, QueuedCommand, QueuedWork, SchedulingClass},
    },
};

use bevy::prelude::*;
use lifestream_formats::StatusEffect;
use lifestream_vm_battle::actor::ActorSlot;

/// Applies resource and control rules when combat statuses change.
///
/// [`StatusEffect::Death`] holds HP at zero and preserves base-protected statuses
/// plus [`StatusEffect::Death`], [`StatusEffect::Frog`], [`StatusEffect::Small`]
/// and [`StatusEffect::Imprisoned`]. [`StatusEffect::Petrify`] entry clears
/// incompatible statuses. Removing [`StatusEffect::Death`] restores maximum HP
/// when the caller has supplied no HP recovery.
/// Entry into [`StatusEffect::Sleep`], [`StatusEffect::Stop`], [`StatusEffect::Petrify`]
/// or [`StatusEffect::Paralysis`] removes [`StatusEffect::Manipulate`].
/// The preceding statuses must describe the state before this mutation boundary.
pub(crate) fn stabilize(
    current: &mut StatusSet,
    previous: &StatusSet,
    vitals: &mut Vitals,
    protection: &StatusSet,
) {
    // Immobilization releases enemy control before command selection and link cleanup.
    if [
        StatusEffect::Sleep,
        StatusEffect::Stop,
        StatusEffect::Petrify,
        StatusEffect::Paralysis,
    ]
    .iter()
    .any(|effect| current.contains(effect) && !previous.contains(effect))
    {
        current.remove(&StatusEffect::Manipulate);
    }
    if current.contains(&StatusEffect::Petrify) && !previous.contains(&StatusEffect::Petrify) {
        current.remove_all(&StatusSet::PETRIFY_CLEARED);
    }
    if current.contains(&StatusEffect::Death) {
        *current = current.intersection(&protection.union(&StatusSet::DEATH_KEPT));
        vitals.hp = 0;
    } else if previous.contains(&StatusEffect::Death) && vitals.hp == 0 {
        vitals.hp = vitals.hp_max;
    }
}

/// Marks an actor whose Death entry has not yet taken effect.
///
/// Status transitions take effect after the playback of the action that caused
/// them. A dying actor therefore stays targetable while the killing action plays,
/// and every actor leaves the formation target masks at the same point, just
/// before the end-of-battle check. [`settle_death`] applies the entry; turn
/// logic then sees the Death through [`StatusState::settled`].
#[derive(Component)]
pub(crate) struct PendingDeath;

/// Schedules a dying actor's Death entry for the end of the action's playback.
pub(crate) fn die(commands: &mut Commands, actor: Entity) {
    commands.entity(actor).insert(PendingDeath);
}

/// Applies a Death entry and removes the [`PendingDeath`] marker.
///
/// An enemy loses action flags `0x18`, which removes it from targeting and
/// main-script turns. A party member keeps its flags; its ATB gauge, Limit
/// readiness boost and Limit gauge empty, and a gauge blocked by a
/// transformation gains Limit again. The lane uses the AI domain: party
/// zero through two, enemies four through nine.
pub(crate) fn settle_death(
    commands: &mut Commands,
    actor: Entity,
    flags: &mut ActorFlags,
    lane: &ActorSlot,
    atb: Option<&mut AtbState>,
    limit: Option<&mut LimitGauge>,
) {
    if usize::from(lane) >= 4 {
        flags.leave_combat();
    } else {
        if let Some(atb) = atb {
            atb.gauge.end_turn();
            atb.limit_boost = false;
        }
        if let Some(limit) = limit {
            limit.amount = 0;
            limit.target = 0;
            limit.displayed = 0;
            limit.blocked = false;
        }
    }
    commands.entity(actor).remove::<PendingDeath>();
}

/// Releases the death-reaction latch and cancels a pending Death entry on revival.
///
/// Enemies become targetable and AI-driven again. The lane uses the AI domain: party zero
/// through two, enemies four through nine.
pub(crate) fn revive(
    commands: &mut Commands,
    actor: Entity,
    flags: &mut ActorFlags,
    lane: &ActorSlot,
) {
    flags.death_entry_ran = false;
    if usize::from(lane) >= 4 {
        flags.targetable = true;
        flags.ai_controlled = true;
    }
    commands.entity(actor).remove::<PendingDeath>();
}

/// Stabilizes combat mutations before duration clocks in [`FixedUpdate`].
///
/// Stabilized HP and statuses reach the display at the settled action boundary.
/// Explicit pause holds transitions; duration processing advances the preceding
/// status snapshot after consuming these entry and exit changes.
pub(crate) fn advance(
    mut commands: Commands,
    mut roots: Query<(
        &TimerHolds,
        Option<&mut PendingCommands>,
        Has<ActivePlayback>,
        Option<&ResolvedActions>,
    )>,
    mut actors: Query<(
        Entity,
        &ActorIdentity,
        &mut StatusState,
        &mut LiveVitals,
        &mut Affinities,
        &mut ActorFlags,
        &AiActor,
        Option<&Transformation>,
        Option<&mut StatModifiers>,
        Option<&mut TargetRelations>,
        Has<PendingDeath>,
        Option<&mut AtbState>,
        Option<&mut LimitGauge>,
    )>,
) {
    let Ok((holds, mut pending, active, resolved)) = roots.single_mut() else {
        return;
    };
    // A resolved action whose playback has not started yet, for example while a
    // script resize holds it, counts as playing: its Death entries settle when it ends.
    let playing = active || resolved.is_some_and(|resolved| !resolved.pending.is_empty());
    if holds.paused {
        return;
    }
    for (
        actor,
        identity,
        mut statuses,
        mut vitals,
        mut affinities,
        mut flags,
        ai,
        transformation,
        modifiers,
        relations,
        dying,
        mut atb,
        mut limit,
    ) in &mut actors
    {
        // Without an action in playback, a pending Death entry takes effect now.
        if dying && !playing {
            settle_death(
                &mut commands,
                actor,
                &mut flags,
                &ai.slot,
                atb.as_deref_mut(),
                limit.as_deref_mut(),
            );
        }
        // Death ends a transformation once it settles at the end of the killing
        // action: control returns to the player, every stat percentage clears
        // and the saved maximum HP and status protection return.
        if let Some(transformation) =
            transformation.filter(|_| statuses.settled.contains(&StatusEffect::Death))
        {
            flags.ai_controlled = false;
            vitals.0.hp_max = transformation.hp_max;
            affinities.protection.remove_all(&transformation.protection);
            if let Some(mut modifiers) = modifiers {
                *modifiers = StatModifiers::default();
            }
            commands.entity(actor).remove::<Transformation>();
            commands.entity(actor).insert(MaximaDue);
            // Class 0 survives the member's death; the stream reloads its own model.
            if let (Some(pending), Ok(class)) = (pending.as_mut(), SchedulingClass::try_from(0)) {
                if let Some(lane) = pending.lanes.get_mut(0) {
                    lane.push_back(QueuedWork::Command(QueuedCommand {
                        actor: identity.id,
                        command: BattleCommand::RestoreModel,
                        class,
                        reservation: None,
                        mimed: false,
                        controller: None,
                        follow: false,
                        quadra: None,
                    }));
                }
            }
        }
        let previous = statuses.previous;
        stabilize(
            &mut statuses.current,
            &previous,
            &mut vitals.0,
            &affinities.protection,
        );
        if previous.contains(&StatusEffect::Death)
            && !statuses.current.contains(&StatusEffect::Death)
        {
            revive(&mut commands, actor, &mut flags, &ai.slot);
            // Revival ends the reaction exclusion of Odin and pursuit recipients.
            if let Some(mut relations) = relations {
                relations.ignored = false;
            }
        } else if !previous.contains(&StatusEffect::Death)
            && statuses.current.contains(&StatusEffect::Death)
        {
            if playing {
                die(&mut commands, actor);
            } else {
                settle_death(
                    &mut commands,
                    actor,
                    &mut flags,
                    &ai.slot,
                    atb.as_deref_mut(),
                    limit.as_deref_mut(),
                );
            }
        }
        if statuses.current.contains(&StatusEffect::Reflect)
            && !previous.contains(&StatusEffect::Reflect)
        {
            statuses.reflections = 3;
        }
    }
}
