//! Injects timed messages through the AI host for offscreen inspection.
//!
//! Caller-selected source lanes include formation lane 3. Fixed injection uses
//! the production outbox and priority scheduler; reporting reads retained display.

use crate::{
    ai::{catalog::AiPrograms, host::CombatHost},
    message::{ActiveMessage, MessagePlayback},
    turn::command::SchedulingClass,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use clap::Args;
use lifestream_formats::common::text::{Field, Text};
use lifestream_vm_battle::{
    actor::{ActorMask, ActorSlot},
    host::{ActionRequest, BattleHost, TextRequest},
};

/// Selects message text, priority and fixed injection time.
#[derive(Args)]
pub(super) struct MessageOptions {
    /// Printable messages queued in option order through the AI host.
    #[arg(long = "message", requires = "ai")]
    text: Vec<String>,
    /// Encoded message bytes in decimal, including its terminator.
    #[arg(long, requires = "ai", num_args = 1.., value_delimiter = ',')]
    message_bytes: Vec<u8>,
    /// Script source lane; lane 3 selects formation ownership.
    #[arg(long, default_value_t = 3, value_parser = clap::value_parser!(u8).range(0..=9))]
    message_source: u8,
    /// Ascending scheduling class from zero through six.
    #[arg(long, default_value_t = 0, value_parser = clap::value_parser!(u8).range(0..=6))]
    message_class: u8,
    /// Logic tick that queues the requested messages before command selection.
    #[arg(long, default_value_t = 1)]
    message_tick: u32,
    /// Optional later tick that queues the same messages again.
    #[arg(long)]
    message_repeat_tick: Option<u32>,
    /// Queues an explicit message barrier after the injected text.
    #[arg(long, requires = "ai")]
    message_wait: bool,
    /// Kernel battle-text identity requested through command 0x21.
    #[arg(long, requires = "ai")]
    message_id: Option<u16>,
}

/// Queues requested text before fixed admission at the caller-selected tick.
pub(super) fn queue(world: &mut World, options: &MessageOptions, tick: u32) -> Result<()> {
    if (tick != options.message_tick && options.message_repeat_tick != Some(tick))
        || (options.text.is_empty()
            && options.message_bytes.is_empty()
            && options.message_id.is_none())
    {
        return Ok(());
    }
    let mut roots = world.query_filtered::<Entity, With<AiPrograms>>();
    let root = roots
        .single(world)
        .context("message inspection has no AI owner")?;
    let mut messages: Vec<_> = options
        .text
        .iter()
        .map(|text| Text::<Field>::from_str_lossy(text).to_raw_bytes())
        .collect();
    if !options.message_bytes.is_empty() {
        messages.push(options.message_bytes.clone());
    }
    let mut host = CombatHost {
        world,
        root,
        class: SchedulingClass::try_from(options.message_class)?,
    };
    for bytes in messages {
        host.display_text(TextRequest {
            actor: ActorSlot::try_from(usize::from(options.message_source))?,
            bytes,
        })?;
    }
    if let Some(id) = options.message_id {
        host.queue_action(ActionRequest {
            actor: ActorSlot::try_from(usize::from(options.message_source))?,
            command: 0x21,
            attack: id,
            targets: ActorMask::from(0),
        })?;
    }
    if options.message_wait {
        host.queue_action(ActionRequest {
            actor: ActorSlot::try_from(usize::from(options.message_source))?,
            command: 0x24,
            attack: 0,
            targets: ActorMask::from(0),
        })?;
    }
    Ok(())
}

/// Reports active message ownership after fixed execution and rendering.
pub(super) fn report(world: &mut World) {
    let mut roots = world.query::<&ActiveMessage>();
    if let Ok(active) = roots.single(world) {
        println!(
            "message queue: pending={} selected={:?} waiting={:?}",
            active.pending.len(),
            active.selected,
            active.waiting
        );
        match &active.current {
            Some(MessagePlayback {
                source,
                class,
                text,
                remaining,
                ..
            }) => {
                let mut display = Text::<Field>::new();
                display.text = text.clone();
                println!(
                    "message: source={} class={} remaining={remaining} text={display}",
                    usize::from(source),
                    usize::from(class)
                );
            }
            _ => println!("message: {:?}", active.current),
        }
    }
}
