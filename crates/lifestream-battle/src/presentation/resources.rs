//! Owns displayed actor snapshots and delayed resource commits.
//!
//! Construction snapshots combat values after actor setup. Result delivery changes
//! displayed statuses immediately and schedules HP/MP commits on scope children.
//! Settled action boundaries publish live statuses, HP and MP after AI formation
//! work, so a caster's paid MP shows when its action ends.
//! Combat values remain authoritative for mechanics while these snapshots drive UI.

use crate::{
    action::result::ResultId,
    combatant::{state::Vitals, status::StatusSet},
};

use bevy::prelude::*;
use lifestream_formats::StatusEffect;

/// Requests publication of an actor's maximum HP and MP at the next settled action boundary.
///
/// Party transformation, party combination and the Death that ends a
/// transformation insert it; [`settle_status`](crate::mechanics::settle::settle_status) consumes it. Other maximum changes,
/// such as AI script writes, never reach the display.
#[derive(Component)]
pub(crate) struct MaximaDue;

/// Marks a removed actor whose removal took effect at the end of an action's playback.
///
/// [`settle_removal`](crate::mechanics::settle::settle_removal) inserts it; the party panel hides the actor's row from then on.
#[derive(Component)]
pub(crate) struct RemovalSettled;

/// Retains the hit-level and action-end actor values that battle presentation shows.
///
/// Presentation systems (party panel, menu lists, status markers, actor
/// appearance and poses) read actor values through this component and the
/// settled statuses of [`StatusState`](crate::combatant::status::StatusState).
/// The live combat values, which change when an action starts, are visible
/// only to the battle mechanics.
///
/// | Level | Field | Changes at |
/// | --- | --- | --- |
/// | Hit | [`DisplayedActor::snapshot`] | Hit cues, delayed result commits, refreshes at the settled boundary |
/// | Refresh | [`DisplayedActor::detail`] | Each presentation refresh |
/// | Action end | [`DisplayedActor::settled`] (MP) and [`StatusState::settled`](crate::combatant::status::StatusState::settled) | The settled boundary in [`settle_status`](crate::mechanics::settle::settle_status) |
#[derive(Component)]
pub(crate) struct DisplayedActor {
    /// Hit-level resources and statuses, initialized after setup.
    ///
    /// Current HP and MP follow delayed result commits and the settled boundary;
    /// maxima change only through [`MaximaDue`].
    pub snapshot: DisplayedValues,
    /// Action-end statuses and MP, initialized after setup.
    pub settled: SettledDisplay,
    /// Live statuses copied at the last presentation refresh; the panel's Limit
    /// colours and the stat detail window read them.
    ///
    /// During playback a hit refresh copies the statuses that resolution left,
    /// so this level can show statuses of later hits of the same action.
    pub detail: StatusSet,
    /// Counts presentation refreshes: hit status deliveries, AI state copies and settled refreshes.
    ///
    /// The value wraps; consumers compare it with the value they last saw. Each
    /// change restarts the status tint pulse.
    pub refreshes: u32,
    /// Permits Death-qualified disappearance; latched from [`HitResult::final_death`]
    /// of the latest delivered hit.
    ///
    /// Initialization clears it. It stays authoritative until the next hit delivery.
    pub final_death: bool,
}

impl DisplayedActor {
    /// Returns the HP the party panel targets, in HP points.
    ///
    /// Adds the uncommitted periodic HP change `preview` (see
    /// [`PeriodicHp`](crate::status::periodic::PeriodicHp)) to
    /// the hit-level HP and clamps the sum to zero through the hit-level
    /// maximum. The panel digits and the weak idle pose both use this value, so
    /// Regen and drain move them during an action.
    pub(crate) fn shown_hp(&self, preview: i64) -> u32 {
        let hp = (i64::from(self.snapshot.vitals.hp) + preview)
            .clamp(0, i64::from(self.snapshot.vitals.hp_max));
        u32::try_from(hp).unwrap_or(self.snapshot.vitals.hp)
    }
}

/// Holds the hit-level resources and statuses of an actor.
#[derive(Clone)]
pub(crate) struct DisplayedValues {
    /// HP and MP points and maxima.
    pub vitals: Vitals,
    /// Statuses that hit cues and presentation refreshes publish.
    pub statuses: StatusSet,
}

/// Holds the action-end MP that menu lists show.
///
/// The action-end statuses are [`StatusState::settled`](crate::combatant::status::StatusState::settled).
#[derive(Clone, Copy, Default)]
pub(crate) struct SettledDisplay {
    /// Live MP in magic points copied at the last settled action boundary.
    pub mp: u16,
}

impl SettledDisplay {
    /// Reports whether a Magic, Summon or Enemy Skill entry shows as castable.
    ///
    /// `statuses` are the actor's settled statuses, `cost` is the entry's MP cost
    /// and `attack` its kernel attack id. Silence disables every entry and Frog
    /// every entry except spell 10. The actor flag `0x400` and the Death Sentence
    /// expiry bypass apply only when the command executes, so they do not enable
    /// an entry here.
    pub(crate) fn castable(&self, statuses: &StatusSet, cost: u16, attack: u16) -> bool {
        self.mp >= cost
            && !statuses.contains(&StatusEffect::Silence)
            && (!statuses.contains(&StatusEffect::Frog) || attack == 10)
    }
}

/// Delays the displayed resource boundary for a delivered result.
#[derive(Component)]
pub(crate) struct ResourceCommit {
    /// Resolution-owned occurrence identity retained until commit or scope teardown.
    pub result: ResultId,
    /// Scene-owned actor receiving this resource boundary.
    pub actor: Entity,
    /// Result-owned resource points; the commit publishes current HP and MP only.
    pub vitals: Vitals,
    /// Remaining 15 Hz decrements; creation starts at three and counts as the first decrement.
    pub remaining: u8,
    /// Scope-owned reveal ordinal preserving delivery order for coincident commits.
    pub order: usize,
}

/// Commits due displayed resources in [`FixedUpdate`] after result delivery.
///
/// The counter decrements on birth and commits on its fourth invocation. Scene
/// pauses retain combat execution holds while these already-delivered UI commits
/// continue. Scope teardown cancels children before they can publish stale values.
pub(crate) fn advance(
    mut commands: Commands,
    mut commits: Query<(Entity, &mut ResourceCommit)>,
    mut actors: Query<&mut DisplayedActor>,
) {
    let mut ordered: Vec<_> = commits
        .iter()
        .map(|(entity, commit)| (commit.result.action.sequence, commit.order, entity))
        .collect();
    ordered.sort_unstable_by_key(|(action, order, _)| (*action, *order));
    for (_, _, entity) in ordered {
        let Ok((_, mut commit)) = commits.get_mut(entity) else {
            continue;
        };
        if commit.remaining != 0 {
            commit.remaining -= 1;
            continue;
        }
        if let Ok(mut displayed) = actors.get_mut(commit.actor) {
            // Result rows carry current HP and MP; displayed maxima change only through MaximaDue.
            displayed.snapshot.vitals.hp = commit.vitals.hp;
            displayed.snapshot.vitals.mp = commit.vitals.mp;
        }
        commands.entity(entity).despawn();
    }
}
