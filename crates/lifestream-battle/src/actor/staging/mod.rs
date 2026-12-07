//! Owns finite actor hiding, vanish leases, motion holds, status freezes and pose tracks requested by effects.
//!
//! Effects capture actor entities at birth and own leases and tracks through
//! their hierarchies. Fixed expiry removes them. Visibility combines hiding
//! leases with actor eligibility; motion holds stop motion frame advancement;
//! status freezes stop the status color pulse; pose tracks override placement
//! for display and points. Leases of the same kind compose: an actor stays
//! affected while any lease selects it. Removing an effect restores the
//! underlying actor state. A vanish lease ends when its actors appear again;
//! its removal before that shows the remaining actors at once.

pub(crate) mod pose;

use crate::actor::appearance::{ActorDisplay, ActorTint, TintPass};
use crate::effect::runtime::result::LastSample;
use crate::presentation::appearance::{ModelVisibilityFade, VisibilityDirection};
use crate::{combatant::ActorIdentity, turn::clock::TimerHolds};

use bevy::ecs::{lifecycle::HookContext, world::DeferredWorld};
use bevy::prelude::*;

/// Hides birth-selected actors while its effect-owned lifetime remains active.
///
/// Effect execution creates this beneath the invocation. Display publication
/// consumes its actors until fixed expiry or owner cancellation removes the lease.
#[derive(Component)]
pub(crate) struct HiddenActors {
    /// Scene-owned root supplying pause state during the lease.
    pub root: Entity,
    /// Birth-captured combat entities; removal prunes references before publication.
    pub actors: Vec<Entity>,
    /// Lease-owned elapsed eligible updates at 15 Hz, starting at zero on birth.
    pub age: u16,
    /// Definition-owned eligible update cap, from 1 through 4096.
    pub ticks: u16,
}

/// Keeps birth-selected actors in their vanish fade until they appear again.
///
/// Effect execution creates this beneath the invocation together with the
/// actors' vanish fades. [`advance`] drops an actor once it is shown and no
/// vanish fade runs for it, for example after an appear fade, and removes the
/// lease when no actor remains or the cap passes. Removal by the cap or by
/// owner cancellation ends the remaining actors' vanish fades and shows them
/// at once with their ordinary color.
#[derive(Component)]
#[component(on_remove = restore_vanished)]
pub(crate) struct VanishedActors {
    /// Scene-owned root supplying pause state during the lease.
    pub root: Entity,
    /// Birth-captured combat entities that are still vanishing or vanished.
    pub actors: Vec<Entity>,
    /// Lease-owned elapsed eligible updates at 15 Hz, starting at zero on birth.
    pub age: u16,
    /// Definition-owned eligible update cap, from 1 through 4096.
    pub ticks: u16,
}

/// Queues the restoration of the actors that a removed [`VanishedActors`] lease still holds.
fn restore_vanished(mut world: DeferredWorld, context: HookContext) {
    let Some(lease) = world.get::<VanishedActors>(context.entity) else {
        return;
    };
    let actors = lease.actors.clone();
    if actors.is_empty() {
        return;
    }
    world.commands().queue(move |world: &mut World| {
        let fades: Vec<(Entity, Entity)> = world
            .query::<(Entity, &ModelVisibilityFade)>()
            .iter(world)
            .filter(|(_, fade)| {
                actors.contains(&fade.actor)
                    && matches!(fade.direction, VisibilityDirection::Disappear)
            })
            .map(|(entity, fade)| (entity, fade.actor))
            .collect();
        for (fade, _) in &fades {
            world.despawn(*fade);
        }
        for actor in actors {
            let Ok(mut entity) = world.get_entity_mut(actor) else {
                continue;
            };
            // An actor that an appear fade or another owner already shows keeps its state.
            let vanishing = fades.iter().any(|(_, faded)| *faded == actor);
            let suppressed = entity
                .get::<ActorDisplay>()
                .is_some_and(|display| display.suppressed);
            if !vanishing && !suppressed {
                continue;
            }
            // A zero tint weight draws the ordinary body color.
            if let Some(mut tint) = entity.get_mut::<ActorTint>() {
                tint.current.w = 0.0;
                tint.previous = tint.current;
                tint.pass = TintPass::Darken;
            }
            if let Some(mut display) = entity.get_mut::<ActorDisplay>() {
                display.suppressed = false;
            }
        }
    });
}

/// Holds the motion frames of birth-selected actors while its effect-owned lifetime remains active.
///
/// Effect execution creates this beneath the invocation. Motion advancement
/// skips the held actors' players, so their poses and motion completion waits
/// stay in place until fixed expiry or owner cancellation removes the lease.
#[derive(Component)]
pub(crate) struct HeldMotion {
    /// Scene-owned root supplying pause state during the lease.
    pub root: Entity,
    /// Birth-captured combat entities; removal prunes references before motion advancement.
    pub actors: Vec<Entity>,
    /// Lease-owned elapsed eligible updates at 15 Hz, starting at zero on birth.
    pub age: u16,
    /// Definition-owned eligible update cap, from 1 through 4096.
    pub ticks: u16,
}

/// Freezes birth-selected actors while its effect-owned lifetime remains active.
///
/// Effect execution creates this beneath the invocation. The frozen actors'
/// animation programs and motions stop: cursors, wait counters and motion
/// frames stay in place, so an actor that has not finished its own program
/// stays not ready and delays the next queued action. The status pulse
/// sampler skips the frozen actors: pulse phase, blend weight, displayed tint
/// and status color selection stay unchanged, and a status change that occurs
/// during the lease takes effect on the first update after fixed expiry or
/// owner cancellation removes the lease. The pulse then continues from the
/// held phase.
#[derive(Component)]
pub(crate) struct FrozenStatus {
    /// Scene-owned root supplying pause state during the lease.
    pub root: Entity,
    /// Birth-captured combat entities; removal prunes references before status sampling.
    pub actors: Vec<Entity>,
    /// Lease-owned elapsed eligible updates at 15 Hz, starting at zero on birth.
    pub age: u16,
    /// Definition-owned eligible update cap, from 1 through 4096.
    pub ticks: u16,
}

/// Hides the selection pointer of birth-selected actors while its effect-owned lifetime remains active.
///
/// Effect execution creates this beneath the invocation with
/// [`EffectDetached`](crate::effect::runtime::result::EffectDetached), so it
/// does not hold action continuation. The pointer hides while any lease
/// selects its actor, until fixed expiry or owner cancellation removes the lease.
#[derive(Component)]
pub(crate) struct PointerHold {
    /// Scene-owned root supplying pause state during the lease.
    pub root: Entity,
    /// Birth-captured combat entities; removal prunes references before pointer selection.
    pub actors: Vec<Entity>,
    /// Lease-owned elapsed eligible updates at 15 Hz, starting at zero on birth.
    pub age: u16,
    /// Definition-owned eligible update cap, from 1 through 4096.
    pub ticks: u16,
}

/// Prunes a lease's removed actors and advances its age; returns whether the lease expires.
///
/// Missing roots and empty selections expire at once. Pause holds the age.
fn expire(
    root: Entity,
    actors: &mut Vec<Entity>,
    age: &mut u16,
    ticks: u16,
    roots: &Query<Option<&TimerHolds>>,
    combat: &Query<(), With<ActorIdentity>>,
) -> bool {
    actors.retain(|actor| combat.contains(*actor));
    let Ok(holds) = roots.get(root) else {
        return true;
    };
    if actors.is_empty() {
        return true;
    }
    if holds.is_some_and(|holds| holds.paused) {
        return false;
    }
    *age = age.saturating_add(1);
    *age >= ticks
}

/// Expires existing hiding, vanish, motion, status and pointer leases in fixed execution.
///
/// Runs before actor display publication, motion and status sampling.
///
/// Pause holds duration. Missing roots, removed actors and elapsed durations release
/// ownership; actor eligibility remains authoritative when visibility is published.
/// Vanish leases first drop the actors that are shown without a running vanish fade.
pub(crate) fn advance(
    mut commands: Commands,
    roots: Query<Option<&TimerHolds>>,
    actors: Query<(), With<ActorIdentity>>,
    displays: Query<&ActorDisplay>,
    fades: Query<&ModelVisibilityFade>,
    mut hidden: Query<(Entity, &mut HiddenActors)>,
    mut vanished: Query<(Entity, &mut VanishedActors)>,
    mut held: Query<(Entity, &mut HeldMotion)>,
    mut frozen: Query<(Entity, &mut FrozenStatus)>,
    mut pointers: Query<(Entity, &mut PointerHold)>,
) {
    let vanishing: Vec<Entity> = fades
        .iter()
        .filter(|fade| matches!(fade.direction, VisibilityDirection::Disappear))
        .map(|fade| fade.actor)
        .collect();
    for (entity, mut lease) in &mut vanished {
        let lease = &mut *lease;
        lease.actors.retain(|actor| {
            vanishing.contains(actor)
                || displays.get(*actor).is_ok_and(|display| display.suppressed)
        });
        if expire(
            lease.root,
            &mut lease.actors,
            &mut lease.age,
            lease.ticks,
            &roots,
            &actors,
        ) {
            commands.entity(entity).despawn();
        }
    }
    for (entity, mut lease) in &mut hidden {
        let lease = &mut *lease;
        if expire(
            lease.root,
            &mut lease.actors,
            &mut lease.age,
            lease.ticks,
            &roots,
            &actors,
        ) {
            commands.entity(entity).despawn();
        }
    }
    for (entity, mut lease) in &mut held {
        let lease = &mut *lease;
        if expire(
            lease.root,
            &mut lease.actors,
            &mut lease.age,
            lease.ticks,
            &roots,
            &actors,
        ) {
            commands.entity(entity).despawn();
        }
    }
    for (entity, mut lease) in &mut frozen {
        let lease = &mut *lease;
        if expire(
            lease.root,
            &mut lease.actors,
            &mut lease.age,
            lease.ticks,
            &roots,
            &actors,
        ) {
            commands.entity(entity).despawn();
        }
    }
    for (entity, mut lease) in &mut pointers {
        let lease = &mut *lease;
        if expire(
            lease.root,
            &mut lease.actors,
            &mut lease.age,
            lease.ticks,
            &roots,
            &actors,
        ) {
            commands.entity(entity).despawn();
        }
    }
}

impl LastSample for HiddenActors {
    fn last_sample(&self) -> bool {
        self.age.saturating_add(1) >= self.ticks
    }
}

impl LastSample for HeldMotion {
    fn last_sample(&self) -> bool {
        self.age.saturating_add(1) >= self.ticks
    }
}

impl LastSample for FrozenStatus {
    fn last_sample(&self) -> bool {
        self.age.saturating_add(1) >= self.ticks
    }
}
