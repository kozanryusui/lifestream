//! Runs the party switch prompt of split party battles.
//!
//! The enemy HP persistence setup option marks the Bizarro Sephiroth battles
//! of field `lastmap`, where the player splits the members into two or three
//! parties. The outcome controller calls [`check`] at each settled action
//! boundary before it samples the end condition. When an enemy lane that was
//! available at the last check is no longer available and an enemy remains,
//! the battle holds its timers, removes the party from the player ready queue,
//! waits [`OPEN_DELAY`] battle frames and opens window 9:
//!
//! | Choice | Result |
//! | --- | --- |
//! | `Yeah, a little` (initial) | The battle ends with its current end flags. The field then starts the battle of the next party. |
//! | `Not really` | Timers resume and the members that were ready return to the ready queue. A later loss opens the prompt again. |
//!
//! An enemy lane is available while it has flag `0x08` or `0x10`. A lane that
//! becomes available later does not count. The latch starts at the first check
//! of a formation, so a battle start never opens the prompt. The enemy scripts
//! write the next party for the field; this module does not.

use crate::{
    action::target::TargetingPolicy,
    ai::globals::SetupFlags,
    combatant::{ActorId, ActorIdentity},
    menu,
    outcome::state::EndFlags,
    turn::{
        atb::{AtbGauge, AtbState},
        clock::TimerHolds,
        ready::ReadyActors,
    },
};
#[cfg(feature = "dev-tools")]
use lifestream_app::player_input::FixedPlayerInput;
use lifestream_app::player_input::{InputButton, PlayerInput};
use lifestream_media::audio::{PlaySound, SoundEffect};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use log::info;

/// Battle frames between the loss and window 9: four action timeline passes
/// without pending playback, one battle frame each.
const OPEN_DELAY: u8 = 4;

/// Enemy lanes 4 through 9 in AI lane masks.
const ENEMY_LANES: u16 = 0x3f0;

/// Holds the available enemy lanes of the last check.
///
/// [`check`] inserts it on the scene root at the first check of a formation
/// and updates it at each check without a loss and after `Not really`. A
/// formation transition removes it.
#[derive(Component)]
pub(crate) struct SwitchLatch {
    /// Available enemy lanes in AI lane bits.
    mask: u16,
}

/// Drives window 9 while the party switch prompt is open.
///
/// [`check`] inserts it on the scene root with timers held; [`input`] removes
/// it when the player chooses. The outcome controller does not sample end
/// conditions while it is present.
#[derive(Component)]
pub(crate) struct PartySwitch {
    /// Prompt state, advanced by the battle clock and by confirmation.
    pub phase: SwitchPhase,
    /// Members removed from the player ready queue, in queue order.
    removed: Vec<ActorId>,
}

/// Lists the states of the party switch prompt.
pub(crate) enum SwitchPhase {
    /// Counts the battle frames before window 9 opens.
    Waiting(u8),
    /// Shows window 9 with the cursor on `Not really` when `stay` is set.
    Choice {
        /// Whether the cursor rests on `Not really`.
        stay: bool,
    },
}

/// Marks the next field battle as the battle of the next party after an
/// accepted switch.
///
/// The outcome controller inserts it when a switch ends the battle; the
/// application takes it with the next field battle request, which then starts
/// without the swirl and its sound.
#[derive(Resource, Debug)]
pub struct PartySwitchBattle;

/// Carries the end flags of an accepted switch to the outcome controller.
///
/// [`input`] inserts it when the player chooses `Yeah, a little`; the outcome
/// controller takes it and ends the battle with these flags.
#[derive(Component)]
pub(crate) struct SwitchAccepted {
    /// End flags at the choice.
    pub flags: EndFlags,
}

/// Opens the prompt after an enemy loss; returns whether the prompt opened.
///
/// Runs at a settled action boundary of an undecided battle with the enemy HP
/// persistence setup option. Without it, or before the first mask sample, it does nothing.
pub(crate) fn check(world: &mut World, root: Entity) -> Result<bool> {
    if !SetupFlags::of_scene(world, root)?.persists_enemy_hp {
        return Ok(false);
    }
    let Some(available) = world
        .get::<TargetingPolicy>(root)
        .and_then(|policy| policy.masks.as_ref())
        .map(|masks| (masks.active | masks.scripted) & ENEMY_LANES)
    else {
        return Ok(false);
    };
    let Some(latch) = world.get::<SwitchLatch>(root).map(|latch| latch.mask) else {
        world
            .entity_mut(root)
            .insert(SwitchLatch { mask: available });
        return Ok(false);
    };
    let remaining = available & latch;
    if latch == remaining || remaining == 0 {
        if let Some(mut stored) = world.get_mut::<SwitchLatch>(root) {
            stored.mask = available;
        }
        return Ok(false);
    }
    info!("Enemy lanes {latch:#05x} dropped to {available:#05x}; opening the party switch prompt");
    world
        .get_mut::<TimerHolds>(root)
        .context("battle timer holds are absent")?
        .phase
        .switch = true;
    menu::close(world, root);
    let removed = world
        .get_mut::<ReadyActors>(root)
        .context("battle readiness is absent")?
        .player
        .drain(..)
        .collect();
    world.entity_mut(root).insert(PartySwitch {
        phase: SwitchPhase::Waiting(OPEN_DELAY),
        removed,
    });
    Ok(true)
}

/// Counts the open delay down once per battle frame in [`FixedUpdate`].
///
/// Pause holds the count.
pub(crate) fn advance(mut roots: Query<(&mut PartySwitch, &TimerHolds)>) {
    for (mut switch, holds) in &mut roots {
        if holds.paused {
            continue;
        }
        if let SwitchPhase::Waiting(frames) = &mut switch.phase {
            *frames = frames.saturating_sub(1);
            if *frames == 0 {
                switch.phase = SwitchPhase::Choice { stay: false };
            }
        }
    }
}

/// Applies window 9 input from the per-frame input in [`Update`].
///
/// Runs in the menu input set; pause ignores the input.
pub(crate) fn input(world: &mut World) {
    let request = world
        .get_resource::<PlayerInput>()
        .and_then(|input| action(|button| input.was_pressed(button)));
    if let Some(request) = request {
        step(world, &request);
    }
}

/// Applies window 9 input from the fixed-tick input for the inspector.
#[cfg(feature = "dev-tools")]
pub(crate) fn input_fixed(world: &mut World) {
    let request = world
        .get_resource::<FixedPlayerInput>()
        .and_then(|input| action(|button| input.was_pressed(button)));
    if let Some(request) = request {
        step(world, &request);
    }
}

/// Lists the window 9 requests.
enum SwitchAction {
    /// Confirm picks the choice under the cursor.
    Confirm,
    /// Left or Right moves the cursor to the other choice.
    Toggle,
}

/// Maps button edges to a window 9 request; Cancel, Up and Down do nothing.
fn action(pressed: impl Fn(InputButton) -> bool) -> Option<SwitchAction> {
    if pressed(InputButton::Ok) {
        Some(SwitchAction::Confirm)
    } else if pressed(InputButton::Left) || pressed(InputButton::Right) {
        Some(SwitchAction::Toggle)
    } else {
        None
    }
}

/// Applies a request to window 9 and runs the choice it makes.
fn step(world: &mut World, request: &SwitchAction) {
    let mut roots = world.query::<(Entity, &mut PartySwitch, &TimerHolds)>();
    let Ok((root, mut switch, holds)) = roots.single_mut(world) else {
        return;
    };
    if holds.paused {
        return;
    }
    let SwitchPhase::Choice { stay } = &mut switch.phase else {
        return;
    };
    match request {
        SwitchAction::Toggle => {
            *stay = !*stay;
            if let Some(mut sounds) = world.get_resource_mut::<Messages<PlaySound>>() {
                sounds.write(PlaySound::menu(SoundEffect::Cursor));
            }
        }
        SwitchAction::Confirm if *stay => resume(world, root),
        SwitchAction::Confirm => {
            world.entity_mut(root).remove::<PartySwitch>();
            let flags = EndFlags::read(world, root).unwrap_or_default();
            info!("Party switch accepted; the battle ends with end flags {flags:?}");
            world.entity_mut(root).insert(SwitchAccepted { flags });
        }
    }
}

/// Closes the prompt, releases the timers and returns the ready members.
///
/// A member returns when its gauge is still full and no submitted command holds it.
fn resume(world: &mut World, root: Entity) {
    let Some(switch) = world.entity_mut(root).take::<PartySwitch>() else {
        return;
    };
    if let Some(mut holds) = world.get_mut::<TimerHolds>(root) {
        holds.phase.switch = false;
    }
    let mut gauges = world.query::<(&ActorIdentity, &AtbState)>();
    let ready: Vec<ActorId> = switch
        .removed
        .into_iter()
        .filter(|id| {
            gauges
                .iter(world)
                .any(|(identity, gauge)| identity.id == *id && gauge.gauge == AtbGauge::Ready)
        })
        .collect();
    if let Some(mut queue) = world.get_mut::<ReadyActors>(root) {
        for id in ready {
            if !queue.player.contains(&id) {
                queue.player.push_back(id);
            }
        }
    }
    let available = world
        .get::<TargetingPolicy>(root)
        .and_then(|policy| policy.masks.as_ref())
        .map(|masks| (masks.active | masks.scripted) & ENEMY_LANES);
    if let (Some(available), Some(mut latch)) = (available, world.get_mut::<SwitchLatch>(root)) {
        latch.mask = available;
    }
}
