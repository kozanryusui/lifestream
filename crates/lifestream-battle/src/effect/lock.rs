//! Holds battle timers and refuses recipient confirmation while an effect owns the battle lock.
//!
//! Effect execution spawns [`BattleLock`] leases beneath the invocation for the
//! effect lock of the original: while a lease lives, ATB gauges and status
//! clocks stop, and [`TimerHolds::battle_locked`] makes the menu refuse
//! recipient confirmation with sound 3, blink the recipient hands at a fixed
//! anchor and empty the recipient help. [`advance`] ages the leases on battle
//! frames and publishes [`TimerHolds::locked`] for every scene root. Expiry
//! removes a lease; effect cancellation despawns it with the invocation, so the
//! next battle frame releases the hold. Leases do not block visual drainage of
//! their owner, but total drainage waits for them. A lease release also clears
//! the actor-stream lock [`TimerHolds::effect`], because both set the same lock;
//! cancellation leaves it for the action completion to clear.
//!
//! A lease without [`BattleLock::timers`] publishes
//! [`TimerHolds::untargetable`] instead: it holds the recipient selection, but
//! gauges and clocks run on, and its release leaves the actor-stream lock.
//!
//! A drained lease counts its frames after its owner's root has returned or
//! released and the owner's holding parts have ended
//! ([`EffectPrimaryDrained`]); detached parts, sounds and resources do not delay
//! it. A drained lease whose owner does not drain within
//! [`deadline::LIFETIME`] battle frames starts its tail anyway and logs a
//! warning, so that a stalled owner cannot hold the battle timers forever.

use crate::{
    effect::runtime::{deadline, result::EffectPrimaryDrained},
    turn::clock::TimerHolds,
};

use bevy::{platform::collections::HashSet, prelude::*};
use log::warn;

/// Holds the battle lock of a scene root until its release.
///
/// Effect execution creates this beneath the invocation. [`advance`] owns the
/// age and despawns the lease at release. Several leases of one root compose:
/// the hold lasts while any of them lives.
#[derive(Component)]
pub(crate) struct BattleLock {
    /// Scene-owned root whose timer holds the lease sets.
    pub root: Entity,
    /// Definition-owned choice to stop ATB gauges and status clocks; without it
    /// the lease holds only the recipient selection.
    pub timers: bool,
    /// Lease-owned elapsed battle frames outside explicit pause, starting at zero.
    ///
    /// A `drained` lease starts counting on the first battle frame after its
    /// owner's holding parts end.
    pub age: u16,
    /// Lease-owned battle frames outside explicit pause that a `drained` lease has waited for its owner to drain.
    pub waited: u32,
    /// Definition-owned battle frames until release: from 1 through 4096, or
    /// from 0 through 4096 when `drained` is set.
    pub ticks: u16,
    /// Definition-owned choice to count `ticks` from the owner's drainage ([`EffectPrimaryDrained`]).
    ///
    /// [`advance`] clears it when the wait exceeds [`deadline::LIFETIME`].
    pub drained: bool,
}

/// Ages battle locks and publishes the lock hold of every scene root.
///
/// Runs on due battle frames in [`FixedUpdate`] before ATB advancement, so a
/// lease that the effect starts holds the timers from the next battle frame.
/// Pause holds the age. A lease whose age reaches its lifetime releases the
/// hold on the same frame; with [`BattleLock::timers`] it also clears
/// [`TimerHolds::effect`] of its root.
pub(crate) fn advance(
    mut commands: Commands,
    mut locks: Query<(Entity, &mut BattleLock, Option<&ChildOf>)>,
    drained: Query<(), With<EffectPrimaryDrained>>,
    mut roots: Query<(Entity, &mut TimerHolds)>,
) {
    let mut locked = HashSet::new();
    let mut untargetable = HashSet::new();
    let mut released = HashSet::new();
    for (entity, mut lock, owner) in &mut locks {
        let paused = roots
            .get(lock.root)
            .map(|(_, holds)| holds.paused)
            .unwrap_or(false);
        let mut counting =
            !lock.drained || owner.is_some_and(|owner| drained.contains(owner.parent()));
        if !paused && !counting {
            lock.waited = lock.waited.saturating_add(1);
            if lock.waited >= deadline::LIFETIME {
                warn!(
                    "Battle lock waited {} battle frames for its effect to drain; releasing after its tail",
                    lock.waited
                );
                lock.drained = false;
                counting = true;
            }
        }
        if !paused && counting {
            lock.age = lock.age.saturating_add(1);
        }
        if counting && lock.age >= lock.ticks {
            if lock.timers {
                released.insert(lock.root);
            }
            commands.entity(entity).despawn();
        } else if roots.get(lock.root).is_err() {
            commands.entity(entity).despawn();
        } else if lock.timers {
            locked.insert(lock.root);
        } else {
            untargetable.insert(lock.root);
        }
    }
    for (root, mut holds) in &mut roots {
        let value = locked.contains(&root);
        if holds.locked != value {
            holds.locked = value;
        }
        let value = untargetable.contains(&root);
        if holds.untargetable != value {
            holds.untargetable = value;
        }
        // The effect and the actor stream set the same lock, so a release also
        // clears the actor stream lock.
        if holds.effect && released.contains(&root) {
            holds.effect = false;
        }
    }
}
