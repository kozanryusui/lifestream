//! Schedules timed battle messages and owns their fixed-clock presentation state.
//!
//! AI admission places messages beside actor commands in priority lanes.
//! Selection starts message display without retaining action scheduling.
//! An explicit wait retains scheduling until the display FIFO drains.
//! The HUD reads the retained encoded text each render frame.

pub(crate) mod action;
pub(crate) mod hud;
mod text;

use crate::action::result::ResultMessage;
use crate::{
    ai::{
        hook,
        runtime::{self, AiFault},
    },
    combatant::{limit::LimitGauge, state::AiActor, ActorIdentity, ActorSource},
    presentation::{action::ActivePlayback, sound},
    turn::{
        clock::TimerHolds,
        command::{PendingCommands, SchedulingClass},
    },
};
use lifestream_app::game::GameMemory;
use lifestream_app::resource::{ItemCatalog, KernelText};
use lifestream_state::catalog::ExtItemId;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::common::text::{Character, Field, Text as GameText};
use lifestream_types::SoundChannel;
use lifestream_vm_battle::actor::ActorSlot;
use log::error;
use std::collections::VecDeque;

/// Retains script-produced text until priority selection starts its display.
#[derive(Debug)]
pub(crate) struct QueuedMessage {
    /// Script actor lane supplying message order; lane 3 denotes formation scripts.
    pub source: ActorSlot,
    /// Host-assigned message argument exposed to command hooks, from zero through 63.
    pub argument: u8,
    /// Invocation-owned scheduling priority used at message start.
    pub class: SchedulingClass,
    /// Encoded text with substituted word values, awaiting name expansion.
    pub text: Vec<Character>,
}

/// Retains a script's explicit message barrier until display drains.
#[derive(Debug)]
pub(crate) struct MessageWait {
    /// Script actor lane owning the barrier; lane 3 denotes formation scripts.
    pub source: ActorSlot,
    /// Invocation priority used for command hooks and turn release.
    pub class: SchedulingClass,
    /// Low command argument byte exposed to actor scripts.
    pub argument: u8,
    /// Fixed execution latches this after invoking command hooks.
    pub started: bool,
}

/// Owns expanded text through timed display completion.
#[cfg_attr(not(feature = "dev-tools"), allow(dead_code))]
#[derive(Debug)]
pub(crate) struct MessagePlayback {
    /// Script actor lane retained for inspection.
    pub source: ActorSlot,
    /// Invocation priority retained for inspection after command completion.
    pub class: SchedulingClass,
    /// Expanded encoded glyphs and formatting read by rendering.
    pub text: Vec<Character>,
    /// Remaining battle frames; explicit pause holds this value.
    pub remaining: u16,
    /// Plays the centered sound `0x2d7` when the message becomes the display head.
    pub sound: bool,
    /// Battle frames the message still waits as the first pending message before it shows.
    pub delay: u16,
    /// Action scope whose playback must finish before the message shows; absent shows it in turn.
    pub after: Option<Entity>,
}

/// Retains message ownership on the battle root until display or scene teardown ends.
#[derive(Component, Default, Debug)]
pub(crate) struct ActiveMessage {
    /// Fixed execution publishes the display head until its countdown finishes.
    pub current: Option<MessagePlayback>,
    /// Expanded messages awaiting display in command-start order.
    pub pending: VecDeque<MessagePlayback>,
    /// Priority selection transfers text for fixed expansion and command hooks.
    pub selected: Option<QueuedMessage>,
    /// Priority selection transfers a barrier that blocks later commands.
    pub waiting: Option<MessageWait>,
    /// Status text that replaces the display head while it lasts.
    ///
    /// LIMIT BREAK sets it for 15 battle frames and Cannot escape for one frame on
    /// every tick its buttons are held. A new request replaces the previous one.
    /// The display head keeps counting down underneath.
    pub overlay: Option<StatusOverlay>,
}

/// Holds the text of the status overlay slot.
#[derive(Debug)]
pub(crate) struct StatusOverlay {
    /// Expanded encoded glyphs and formatting read by rendering.
    pub text: Vec<Character>,
    /// Remaining battle frames; explicit pause holds this value.
    pub remaining: u16,
}

/// Installs message ownership in [`Last`] after turn construction.
pub(crate) fn spawn(
    mut commands: Commands,
    roots: Query<Entity, (With<PendingCommands>, Without<ActiveMessage>)>,
) {
    for root in &roots {
        commands.entity(root).insert(ActiveMessage::default());
    }
}

/// Starts message commands and advances display in [`FixedUpdate`] after selection.
///
/// Pause and AI faults retain display. Starting text releases an automatic turn's
/// gauge after its last queued output. Explicit barriers hold selection until
/// display drains. Outcome sampling waits for pending and displayed messages.
pub(crate) fn advance(world: &mut World) {
    let mut roots = world.query_filtered::<Entity, (With<ActiveMessage>, Without<AiFault>)>();
    let Ok(root) = roots.single(world) else {
        return;
    };
    if world
        .get::<TimerHolds>(root)
        .is_some_and(|holds| holds.paused)
    {
        return;
    }
    let selected = world
        .get_mut::<ActiveMessage>(root)
        .and_then(|mut active| active.selected.take());
    if let Some(message) = selected {
        let outcome = (|| -> Result<_> {
            hook::message(world, root, &message.class, 0x21, message.argument)?;
            let text = text::resolve(world, &message.text)?;
            let remaining = duration(world)?;
            hook::finish_message(world, root, 0x21, message.argument)?;
            Ok(MessagePlayback {
                source: message.source,
                class: message.class.clone(),
                text,
                remaining,
                sound: false,
                delay: 0,
                after: None,
            })
        })();
        match outcome {
            Ok(playback) => {
                if let Some(mut active) = world.get_mut::<ActiveMessage>(root) {
                    active.pending.push_back(playback);
                }
            }
            Err(error) => {
                if let Some(mut active) = world.get_mut::<ActiveMessage>(root) {
                    active.selected = Some(message);
                }
                runtime::fault(world, error, runtime::FaultSource::Message);
                return;
            }
        }
    }
    let waiting = world
        .get_mut::<ActiveMessage>(root)
        .and_then(|mut active| active.waiting.take());
    if let Some(mut waiting) = waiting {
        let outcome = (|| -> Result<bool> {
            if !waiting.started {
                hook::message(world, root, &waiting.class, 0x24, waiting.argument)?;
                waiting.started = true;
            }
            let drained = world
                .get::<ActiveMessage>(root)
                .is_some_and(|active| active.current.is_none() && active.pending.is_empty());
            if drained {
                hook::finish_message(world, root, 0x24, waiting.argument)?;
            }
            Ok(drained)
        })();
        match outcome {
            Ok(true) => {}
            Ok(false) => {
                if let Some(mut active) = world.get_mut::<ActiveMessage>(root) {
                    active.waiting = Some(waiting);
                }
            }
            Err(error) => {
                if let Some(mut active) = world.get_mut::<ActiveMessage>(root) {
                    active.waiting = Some(waiting);
                }
                runtime::fault(world, error, runtime::FaultSource::MessageBarrier);
                return;
            }
        }
    }
    let playback = world
        .get_mut::<ActiveMessage>(root)
        .and_then(|mut active| active.current.take());
    let Some(playback) = playback else {
        // A result message waits for the action that announced it to finish playing.
        let playing = world.get::<ActivePlayback>(root).map(|active| active.scope);
        let held = world.get::<ActiveMessage>(root).is_some_and(|active| {
            active
                .pending
                .front()
                .is_some_and(|head| head.after.is_some() && head.after == playing)
        });
        if held {
            return;
        }
        // The first pending message counts down its start delay before it shows.
        let waiting = world
            .get_mut::<ActiveMessage>(root)
            .and_then(|mut active| {
                let head = active.pending.front_mut()?;
                (head.delay > 0).then(|| head.delay -= 1)
            })
            .is_some();
        if waiting {
            return;
        }
        let sound = world
            .get_mut::<ActiveMessage>(root)
            .is_some_and(|mut active| {
                active.current = active.pending.pop_front();
                active.current.as_ref().is_some_and(|current| current.sound)
            });
        if sound {
            world.spawn((
                sound::centered(0x2d7, SoundChannel::Channel1),
                ChildOf(root),
            ));
        }
        return;
    };
    let mut playback = playback;
    playback.remaining = playback.remaining.saturating_sub(1);
    if playback.remaining > 0 {
        if let Some(mut active) = world.get_mut::<ActiveMessage>(root) {
            active.current = Some(playback);
        }
    }
}

/// Returns the display duration selected by the saved battle message speed, in battle frames.
fn duration(world: &World) -> Result<u16> {
    let speed = world
        .get_resource::<GameMemory>()
        .context("message settings are absent")?
        .memory
        .config()
        .settings
        .battle_message_speed;
    // Durations count battle frames.
    Ok(u16::from(speed >> 2) + 4)
}

/// Queues a result message for display after the messages already waiting.
///
/// The entry indexes kernel battle text (section 16); its `0xffff` placeholders
/// take the message parameters in order, and placeholders beyond them stay empty.
/// `source` is the announcing actor's lane. The message holds no command scheduling.
/// With `after`, the message waits until that action scope's playback finishes,
/// as the original queues result text behind the action that produced it.
pub(crate) fn announce(
    world: &mut World,
    source: ActorSlot,
    message: &ResultMessage,
    after: Option<Entity>,
) -> Result<()> {
    let text = expand(world, message)?;
    let remaining = match message.duration {
        Some(duration) => duration,
        None => duration(world)?,
    };
    let mut roots = world.query::<&mut ActiveMessage>();
    let mut active = roots
        .single_mut(world)
        .context("battle message state is absent")?;
    active.pending.push_back(MessagePlayback {
        source,
        class: SchedulingClass::ORDINARY.clone(),
        text,
        remaining,
        sound: message.sound,
        delay: message.delay,
        after,
    });
    Ok(())
}

/// Shows a battle text entry in the status overlay slot for `frames` battle frames.
///
/// The text replaces the display head until it expires or a later request replaces it.
pub(crate) fn overlay(world: &mut World, message: &ResultMessage, frames: u16) -> Result<()> {
    let text = expand(world, message)?;
    let mut roots = world.query::<&mut ActiveMessage>();
    let mut active = roots
        .single_mut(world)
        .context("battle message state is absent")?;
    active.overlay = Some(StatusOverlay {
        text,
        remaining: frames,
    });
    Ok(())
}

/// Expands a kernel battle text entry with the message parameters and actor names.
fn expand(world: &mut World, message: &ResultMessage) -> Result<Vec<Character>> {
    let mut parameters = message.parameters.iter();
    if matches!(
        message.entry,
        ResultMessage::STOLEN_CHECK | ResultMessage::MORPH_CHECK
    ) {
        let id = ExtItemId(*parameters.next().context("missing battle check ID")?);
        let item = world
            .get_resource::<ItemCatalog>()
            .and_then(|catalog| catalog.0.extension_item(&id))
            .context("missing battle check item")?;
        let prefix = if message.entry == ResultMessage::STOLEN_CHECK {
            "Stole "
        } else {
            "Morphed into "
        };
        let mut characters = GameText::<Field>::from_str_lossy(prefix.to_string()).text;
        characters.extend_from_slice(&item.name);
        return Ok(characters);
    }
    if message.entry == ResultMessage::SKILL_CHECK {
        let attack = *parameters.next().context("missing skill check attack")?;
        let mut characters = GameText::<Field>::from_str_lossy("Check: ".to_string()).text;
        characters.push(Character::NameUsedSkill(u16::try_from(attack)?));
        return text::resolve(world, &characters);
    }
    let template = world
        .get_resource::<KernelText>()
        .context("message kernel text is absent")?
        .sections
        .get(16)
        .and_then(|entries| entries.get(message.entry))
        .context("battle text entry is absent")?;
    let mut characters = Vec::new();
    for character in template {
        // Sense can report HP above the 16-bit kernel number range.
        if let Character::Number(0xffff) = character {
            if let Some(value) = parameters.next() {
                characters.extend(GameText::<Field>::from_str_lossy(value.to_string()).text);
                continue;
            }
        }
        let mut fill = |value: &u16| -> Result<u16> {
            if *value == 0xffff {
                if let Some(parameter) = parameters.next() {
                    return u16::try_from(*parameter)
                        .context("battle message identifier exceeds 16 bits");
                }
            }
            Ok(*value)
        };
        characters.push(match character {
            Character::NameItem(value) => Character::NameItem(fill(value)?),
            Character::NameTarget(value) => Character::NameTarget(fill(value)?),
            Character::NameTargetLetter(value) => Character::NameTargetLetter(fill(value)?),
            Character::NameWeakElement(value) => Character::NameWeakElement(fill(value)?),
            Character::NameUsedSkill(value) => Character::NameUsedSkill(fill(value)?),
            Character::NameCharacterBattle(value) => Character::NameCharacterBattle(fill(value)?),
            _ => character.clone(),
        });
    }
    text::resolve(world, &characters)
}

/// Counts down the status overlay once per battle frame before that frame's overlay requests.
///
/// A request made later in the same tick therefore shows for its full frame count.
/// Explicit pause holds the countdown.
pub(crate) fn advance_overlay(mut roots: Query<(&mut ActiveMessage, &TimerHolds)>) {
    for (mut active, holds) in &mut roots {
        if holds.paused {
            continue;
        }
        if let Some(overlay) = active.overlay.as_mut() {
            overlay.remaining = overlay.remaining.saturating_sub(1);
            if overlay.remaining == 0 {
                active.overlay = None;
            }
        }
    }
}

/// Announces "<name> LIMIT BREAK" in [`FixedUpdate`] after the ATB update fills a Limit gauge.
///
/// A party member's displayed gauge that reaches 255 shows battle text `0x26`
/// with the member's character id in the status overlay for 15 battle frames.
/// A gauge that is already full when the battle starts is not announced.
pub(crate) fn announce_limit_breaks(world: &mut World, mut previous: Local<Vec<(Entity, u8)>>) {
    let mut filled = Vec::new();
    let mut gauges = world.query::<(Entity, &ActorIdentity, &AiActor, &LimitGauge)>();
    for (entity, identity, ai, gauge) in gauges.iter(world) {
        let ActorSource::Party { character, .. } = &identity.source else {
            continue;
        };
        let known = previous.iter().position(|(actor, _)| *actor == entity);
        if let Some(index) = known {
            if let Some((_, displayed)) = previous.get_mut(index) {
                if *displayed < u8::MAX && gauge.displayed == u8::MAX {
                    filled.push((ai.slot, u16::from(character.to_raw())));
                }
                *displayed = gauge.displayed;
            }
        } else {
            previous.push((entity, gauge.displayed));
        }
    }
    for (_, character) in filled {
        let message = ResultMessage {
            entry: 0x26,
            parameters: vec![u32::from(character)],
            duration: None,
            delay: 0,
            sound: false,
        };
        if let Err(error) = overlay(world, &message, 15) {
            error!("Limit Break message failed: {error:#}");
        }
    }
}
