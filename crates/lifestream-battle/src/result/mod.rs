//! Owns battle reward display progression and selected inventory credit.
//!
//! Ending supplies committed growth and a retained reward proposal. Result input
//! starts or finishes EXP counters and selects drops while gil credits. Separate
//! components retain counters, motion and selection until source return consumes
//! the completion phase.

mod credit;
pub(crate) mod experience;
pub(crate) mod hud;
pub(crate) mod notices;
pub(crate) mod selection;
mod state;

use state::ResultAction;
pub(crate) use state::{GilCounter, ResultMotion, ResultProgress};

use self::{
    experience::ExperienceCounter,
    notices::{ActorGrowthNotices, LimitNotice, MasterNotices, NoticeQueue},
    selection::DropSelection,
};
use crate::{
    combatant::party::PartyMember,
    outcome::{
        growth::GrowthResults, presentation::EndingPresentation, reward::RewardProgress,
        state::BattleOutcome,
    },
    presentation::sound,
    BattleSystems, BattleUpdate,
};
use lifestream_app::player_input::{InputButton, PlayerInput};
use lifestream_media::audio::{RepeatSound, SoundEffect, StopSound};
use lifestream_state::rules::reward::RewardItem;

use anyhow::{bail, Context as ContextExt, Error, Result};
use bevy::prelude::*;
use lifestream_types::{SoundChannel, SoundPan};
use log::warn;
use std::time::Duration;

/// Registers the result screen presentation in [`BattleSystems::Present`].
///
/// Values and notices update before text and gauge meshes rebuild.
pub(crate) fn configure(app: &mut App) {
    app.add_systems(
        BattleUpdate,
        (
            hud::present_motion,
            hud::present_notices,
            hud::present_values,
        )
            .in_set(BattleSystems::Present),
    );
}

/// Applies result navigation from the per-frame input in [`Update`].
///
/// Start belongs to result navigation after ending becomes ready.
pub(crate) fn input(world: &mut World) {
    let action = world.get_resource::<PlayerInput>().and_then(|input| {
        action(
            |button| input.was_pressed(button),
            |button| input.was_pressed_or_repeated(button),
        )
    });
    if let Some(action) = action {
        step(world, &action);
    }
}

/// Applies result navigation from the fixed-tick input for the inspector.
#[cfg(feature = "dev-tools")]
pub(crate) fn input_fixed(world: &mut World) {
    let action = world
        .get_resource::<lifestream_app::player_input::FixedPlayerInput>()
        .and_then(|input| {
            action(
                |button| input.was_pressed(button),
                |button| input.was_pressed_or_repeated(button),
            )
        });
    if let Some(action) = action {
        step(world, &action);
    }
}

/// Maps button edges to a result request.
fn action(
    pressed: impl Fn(InputButton) -> bool,
    pressed_or_repeated: impl Fn(InputButton) -> bool,
) -> Option<ResultAction> {
    if pressed(InputButton::Ok) || pressed(InputButton::Start) {
        Some(ResultAction::Confirm)
    } else if pressed_or_repeated(InputButton::Up) {
        Some(ResultAction::Previous)
    } else if pressed_or_repeated(InputButton::Down) {
        Some(ResultAction::Next)
    } else if [
        InputButton::Cancel,
        InputButton::Left,
        InputButton::Right,
        InputButton::Switch,
        InputButton::Assist,
    ]
    .into_iter()
    .any(pressed)
    {
        Some(ResultAction::Other)
    } else {
        None
    }
}

/// Advances result initialization and clocks once per fixed tick, without reading input.
///
/// Two display steps per 30 Hz tick preserve the menu's 60 Hz counters.
pub(crate) fn advance(world: &mut World) {
    let mut roots = world.query_filtered::<Entity, With<BattleOutcome>>();
    let Ok(root) = roots.single(world) else {
        return;
    };
    if !matches!(
        world.get::<BattleOutcome>(root),
        Some(BattleOutcome::Ready { .. })
    ) {
        return;
    }
    // The ending poses, fanfare, camera and darkening ramp play before the result screen opens.
    if world
        .get::<EndingPresentation>(root)
        .is_some_and(|presentation| !presentation.finished())
    {
        return;
    }
    let update = (|| -> Result<()> {
        if world.get::<ResultProgress>(root).is_none() {
            initialize(world, root)?;
            return Ok(());
        }
        let phase = world
            .get::<ResultProgress>(root)
            .context("result progress disappeared")?
            .clone();
        if let Some(mut motion) = world.get_mut::<ResultMotion>(root) {
            motion.previous = motion.current;
        }
        // Counting phases name their sound; other phases stop it.
        let mut counting_sound = None;
        match phase {
            ResultProgress::OpeningExperience
            | ResultProgress::OpeningLoot
            | ResultProgress::Closing => {
                let closing = matches!(phase, ResultProgress::Closing);
                let done = {
                    let mut motion = world
                        .get_mut::<ResultMotion>(root)
                        .context("result motion is absent")?;
                    // Slide3 or fade6 per 60 Hz update becomes two steps per 30 Hz tick.
                    // Fade255 spans the same retained 80-unit presentation sample range.
                    let step = if matches!(phase, ResultProgress::OpeningExperience) {
                        6.0
                    } else {
                        80.0 * 12.0 / 255.0
                    };
                    motion.current = if closing {
                        (motion.current + step).min(80.0)
                    } else {
                        (motion.current - step).max(0.0)
                    };
                    if closing {
                        motion.current == 80.0
                    } else {
                        motion.current == 0.0
                    }
                };
                if done {
                    world.entity_mut(root).insert(match phase {
                        ResultProgress::OpeningExperience => ResultProgress::AwaitExperience,
                        ResultProgress::OpeningLoot => ResultProgress::Loot,
                        _ => ResultProgress::Complete,
                    });
                }
            }
            ResultProgress::Experience => {
                let results = world
                    .get::<GrowthResults>(root)
                    .context("result growth is absent")?;
                let changes: Vec<_> = results
                    .changes
                    .iter()
                    .map(|change| (change.character, change.intervals.clone()))
                    .collect();
                let mut actors = world.query::<(&PartyMember, &mut ExperienceCounter)>();
                let mut counting = false;
                for (member, mut counter) in actors.iter_mut(world) {
                    counting |= !counter.complete();
                    if let Some((_, intervals)) = changes
                        .iter()
                        .find(|(character, _)| *character == member.initial.identity)
                    {
                        counter.advance(intervals);
                    }
                }
                if counting {
                    counting_sound = Some(COUNT_EXPERIENCE);
                }
                notices::advance(world, root, true)?;
            }
            ResultProgress::Loot => {
                let crediting = world
                    .get::<GilCounter>(root)
                    .is_some_and(|counter| counter.remaining > 0);
                credit::advance(world, root, 2)?;
                if crediting {
                    counting_sound = Some(COUNT_GIL);
                }
            }
            _ => {}
        }
        count_sound(world, root, counting_sound);
        Ok(())
    })();
    if let Err(error) = update {
        fault(world, root, error);
    }
}

/// Sound played while displayed EXP counts up.
const COUNT_EXPERIENCE: u16 = 0x2d;

/// Sound played while gil is credited.
const COUNT_GIL: u16 = 0x2c;

/// Time between counting sounds.
///
/// The menu plays the sound on 60 Hz updates whose frame counter has bit 1 set,
/// restarting it on the second of each pair: one start per four updates.
const COUNT_PERIOD: Duration = Duration::from_nanos(1_000_000_000 * 4 / 60);

/// Retains the counting sound that repeats on channel 1 while the result screen counts.
///
/// [`advance`] owns it and changes the repetition only when the counting sound changes.
#[derive(Component, Default)]
pub(crate) struct CountSound {
    /// Sound repeating on channel 1, or none.
    sound: Option<u16>,
}

/// Starts, replaces or stops the repeating counting sound on channel 1.
///
/// The audio stream repeats the sound every [`COUNT_PERIOD`] with sample-exact
/// spacing, so the count sounds evenly spaced regardless of frame timing.
fn count_sound(world: &mut World, root: Entity, sound: Option<u16>) {
    let current = world.get::<CountSound>(root).and_then(|count| count.sound);
    if current == sound {
        return;
    }
    world.entity_mut(root).insert(CountSound { sound });
    match sound {
        Some(sound) => {
            if let Some(mut messages) = world.get_resource_mut::<Messages<RepeatSound>>() {
                messages.write(RepeatSound {
                    sound_id: SoundEffect::Id(sound),
                    channel: SoundChannel::Channel1,
                    pan: SoundPan::center(),
                    period: COUNT_PERIOD,
                });
            }
        }
        None => {
            if let Some(mut messages) = world.get_resource_mut::<Messages<StopSound>>() {
                messages.write(StopSound {
                    channel: SoundChannel::Channel1,
                });
            }
        }
    }
}

/// Applies semantic result input without advancing display clocks.
fn step(world: &mut World, action: &ResultAction) {
    let mut roots = world.query_filtered::<Entity, With<ResultProgress>>();
    let Ok(root) = roots.single(world) else {
        return;
    };
    let update = (|| -> Result<()> {
        let phase = world
            .get::<ResultProgress>(root)
            .context("result progress disappeared")?
            .clone();
        match phase {
            ResultProgress::AwaitExperience => {
                world.entity_mut(root).insert(ResultProgress::Experience);
            }
            ResultProgress::Experience => {
                let mut counters = world.query::<&mut ExperienceCounter>();
                let complete = counters.iter(world).all(ExperienceCounter::complete);
                if complete {
                    world.entity_mut(root).insert((
                        ResultProgress::OpeningLoot,
                        ResultMotion {
                            previous: 80.0,
                            current: 80.0,
                        },
                    ));
                } else {
                    for mut counter in counters.iter_mut(world) {
                        counter.finish();
                    }
                    notices::advance(world, root, false)?;
                }
            }
            ResultProgress::Loot => match action {
                ResultAction::Previous | ResultAction::Next => {
                    world
                        .get_mut::<DropSelection>(root)
                        .context("result drop selection is absent")?
                        .navigate(matches!(action, ResultAction::Next));
                }
                ResultAction::Confirm => {
                    let selection = world
                        .get::<DropSelection>(root)
                        .context("result drop selection is absent")?;
                    if selection.cursor == selection.selected.len() + 1 {
                        credit::commit(world, root)?;
                    } else {
                        world
                            .get_mut::<DropSelection>(root)
                            .context("result drop selection disappeared")?
                            .choose();
                    }
                }
                ResultAction::Other => {}
            },
            _ => {}
        }
        Ok(())
    })();
    if let Err(error) = update {
        fault(world, root, error);
    }
}

/// Seeds display and selection after the ending controller publishes readiness.
///
/// The battle sound channels stop first, with or without rewards, which ends
/// looping sounds such as Rufus's helicopter.
fn initialize(world: &mut World, root: Entity) -> Result<()> {
    for channel in [
        SoundChannel::Channel1,
        SoundChannel::Channel2,
        SoundChannel::Channel3,
        SoundChannel::Channel4,
    ] {
        sound::stop(world, channel);
    }
    let rewards = matches!(
        world.get::<BattleOutcome>(root),
        Some(BattleOutcome::Ready { rewards: true, .. })
    );
    // Battles without rewards show the screen only for extra drops.
    let extra_drops = matches!(
        world.get::<RewardProgress>(root),
        Some(RewardProgress::Prepared(proposal)) if !proposal.drops.is_empty()
    );
    if !rewards && !extra_drops {
        world.entity_mut(root).insert(ResultProgress::Complete);
        return Ok(());
    }
    let Some(RewardProgress::Prepared(proposal)) = world.get::<RewardProgress>(root) else {
        bail!("result reward proposal is absent");
    };
    let gil = proposal.gil;
    // Extension rows, such as randomizer checks, are always taken.
    let forced: Vec<bool> = proposal
        .drops
        .iter()
        .map(|drop| matches!(drop.item, RewardItem::Extension(_)))
        .collect();
    let results = world
        .get::<GrowthResults>(root)
        .context("result growth is absent")?;
    let changes: Vec<_> = results
        .changes
        .iter()
        .map(|change| {
            (
                change.character,
                change.previous.exp_current,
                change.grown.exp_current,
                ExperienceCounter::new(change.previous.exp_current, change.grown.exp_current)
                    .display(&change.intervals, &change.grown, 1.0)
                    .level,
            )
        })
        .collect();
    let mut actors = world.query::<(Entity, &PartyMember)>();
    let counters: Vec<_> = actors
        .iter(world)
        .filter_map(|(actor, member)| {
            changes
                .iter()
                .find(|(character, _, _, _)| *character == member.initial.identity)
                .map(|(_, previous, current, level)| {
                    (
                        actor,
                        ExperienceCounter::new(*previous, *current),
                        ActorGrowthNotices {
                            level: *level,
                            level_remaining: 0,
                            materia: NoticeQueue::default(),
                            limit: LimitNotice::default(),
                        },
                    )
                })
        })
        .collect();
    for (actor, counter, notices) in counters {
        world.entity_mut(actor).insert((counter, notices));
    }
    world.entity_mut(root).insert((
        ResultProgress::OpeningExperience,
        ResultMotion {
            previous: 80.0,
            current: 80.0,
        },
        GilCounter { remaining: gil },
        DropSelection::new(forced),
        MasterNotices::default(),
    ));
    Ok(())
}

/// Retains a result fault and blocks source return without repeating committed rewards.
fn fault(world: &mut World, root: Entity, error: Error) {
    let description = format!("{error:#}");
    warn!("Battle results stopped: {description}");
    world
        .entity_mut(root)
        .insert(ResultProgress::Fault { description });
}
