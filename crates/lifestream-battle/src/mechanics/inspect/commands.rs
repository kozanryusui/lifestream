//! Injects command intents and actor-status changes at selected logic ticks.
//!
//! Injection runs inside the fixed battle pass after menu input and before
//! command admission. Reports expose queue ownership and available stock
//! without altering render timing.

use super::results;
use crate::{
    action::{
        reaction::{ReactionQueue, ReactionTrigger, SecondaryReaction},
        result::ResolvedActions,
        target::TargetRelations,
    },
    actor::program::{self, ActorProgram, ActorReleased},
    combatant::{
        cover::CoverChance,
        limit::LimitGauge,
        party::PartyMember,
        state::{ActorFlags, LiveVitals},
        status::StatusState,
        ActorId, ActorIdentity,
    },
    inventory::BattleInventory,
    mode::BattleMode,
    presentation::{
        action::{ActionPlayback, ActivePlayback, PlaybackBindings, PlaybackFault},
        completion::SourceReleased,
        cue::ResultDelivery,
        resources::DisplayedActor,
    },
    turn::command::{
        ActiveCommand, BattleCommand, CommandIntents, CommandPhase, LimitReel, PendingCommands,
        PlayerIntent, QueuedWork, ReelStrike, ReelSymbol, Slash,
    },
};
use lifestream_app::game::GameMemory;
use lifestream_app::resource::ItemCatalog;

use anyhow::{anyhow, ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use clap::{Args, ValueEnum};
use lifestream_formats::{
    battle::action::TargetScope, ItemId, LimitLevel, MagicId, StatusEffect, SummonId,
};
use lifestream_state::CountdownTimer;

/// Selects mechanics to submit during offscreen inspection.
#[derive(Clone, Copy, ValueEnum)]
pub(super) enum CommandKind {
    /// Queues physical attack mechanics.
    Attack,
    /// Queues a learned Magic ability.
    Magic,
    /// Queues a learned Enemy Skill selected by `--command-skill`.
    EnemySkill,
    /// Queues a Limit attack selected by `--command-limit`.
    Limit,
    /// Queues Tifa's Limit reels stopped on the `--command-reels` symbols.
    Reels,
    /// Queues Cait Sith's Slots for `--command-limit` stopped on three `--command-reels` symbols.
    Slots,
    /// Queues physical defense.
    Defend,
    /// Reserves and prepares an inventory item.
    Item,
    /// Calls a learned summon.
    Summon,
    /// Attempts to steal without damage.
    Steal,
    /// Replays the party's last action.
    Mime,
    /// Throws gil at every enemy.
    Coin,
    /// Throws a weapon from the inventory.
    Throw,
    /// Attempts to control an enemy.
    Manipulate,
    /// Attacks every enemy once.
    SlashAll,
    /// Attacks twice.
    DoubleCut,
    /// Inflicts Death on every enemy.
    Flash,
    /// Attacks four random enemies.
    QuadCut,
    /// Attacks with reduced accuracy and a forced critical hit.
    Deathblow,
    /// Attacks with reduced damage and turns a killed enemy into an item.
    Morph,
    /// Reports recipient level, HP, MP and weaknesses.
    Sense,
    /// Attacks and attempts to steal.
    Mug,
}

/// Selects command and status changes using the production logic clock.
#[derive(Args)]
pub(super) struct CommandOptions {
    /// Optional command submitted after ATB on the selected tick.
    #[arg(long, requires = "actors")]
    pub(super) command: Option<CommandKind>,
    /// Scene actor identities receiving the command in caller order.
    #[arg(long, value_delimiter = ',', default_value = "0")]
    pub(super) command_actors: Vec<u16>,
    /// One-based 30 Hz tick at which intents are submitted.
    #[arg(long, default_value_t = 150)]
    pub(super) command_tick: u32,
    /// Actor identity and Cover percentage installed at tick one for interception inspection.
    #[arg(long, num_args = 2, requires = "command", value_parser = clap::value_parser!(u8).range(0..=100))]
    actor_cover: Vec<u8>,
    /// Optional later tick submitting the same intents through ordinary readiness admission.
    #[arg(long, requires = "command")]
    command_repeat_tick: Option<u32>,
    /// Optional later tick submitting Mime for the same actors.
    #[arg(long, requires = "command")]
    mime_tick: Option<u32>,
    /// Actor identity, tick and model-table stream selected before command processing.
    #[arg(long, num_args = 3, requires = "command")]
    replace_actor_program: Vec<u32>,
    /// Actor identity, invocation generation and tick supplying a release message for inspection.
    #[arg(long, num_args = 3, requires = "command")]
    release_actor_program: Vec<u64>,
    /// Scene recipient identities retained by Attack, Magic or Item.
    #[arg(long, value_delimiter = ',')]
    pub(super) command_targets: Vec<u16>,
    /// Kernel spell identity required by Magic.
    #[arg(long)]
    command_magic: Option<u8>,
    /// Selects group Magic even when only a target group anchor is supplied.
    #[arg(long, requires = "command_magic")]
    command_magic_group: bool,
    /// Limit attack identity from 0x80 through 0xb7 required by Limit.
    #[arg(long)]
    command_limit: Option<u16>,
    /// Stopped reel symbols required by Reels (0 misses, 1 hits, 2 hits critically) or Slots (0 through 5).
    #[arg(long, value_delimiter = ',')]
    command_reels: Vec<u8>,
    /// Zero-based Enemy Skill index required by Enemy Skill.
    #[arg(long)]
    command_skill: Option<u8>,
    /// Summon-table identity required by Summon.
    #[arg(long)]
    command_summon: Option<u8>,
    /// Unified item identity required by Item.
    #[arg(long)]
    pub(super) command_item: Option<u16>,
    /// Gil amount required by Coin.
    #[arg(long)]
    command_coin: Option<u32>,
    /// Item identity and unit count added to battle stock at tick one.
    #[arg(long, num_args = 2, requires = "actors")]
    pub(super) stock_item: Vec<u16>,
    /// Limit gauge units assigned to the command actors at tick one.
    #[arg(long, requires = "actors")]
    actor_limit: Option<u8>,
    /// Limit level from 1 through 4 assigned to the command actors' gauges at tick one.
    #[arg(long, requires = "actors", value_parser = clap::value_parser!(u8).range(1..=4))]
    actor_limit_level: Option<u8>,
    /// Party gil assigned at tick one, before any command spends it.
    #[arg(long, requires = "actors")]
    party_gil: Option<u32>,
    /// Countdown seconds assigned at tick one; makes an ordinary battle timed.
    #[arg(long, requires = "actors")]
    timed: Option<u32>,
    /// Tick applying Stop to the selected actors before command admission.
    #[arg(long, requires = "command")]
    stop_at: Option<u32>,
    /// Tick removing Stop from the selected actors before command admission.
    #[arg(long, requires = "command")]
    resume_at: Option<u32>,
    /// Tick applying Death to the selected actors before command admission.
    #[arg(long, requires = "command")]
    kill_at: Option<u32>,
    /// Tick applying Death to requested recipients before command preparation.
    #[arg(long, requires = "command")]
    kill_target_at: Option<u32>,
    /// Acting MP points assigned at the selected tick and clamped to actor maxima.
    #[arg(long, requires = "command")]
    actor_mp: Option<u16>,
    /// Tick assigning acting MP; defaults to the command submission tick.
    #[arg(long, requires = "actor_mp")]
    actor_mp_at: Option<u32>,
    /// Recipient HP points assigned at command submission and clamped to actor maxima.
    #[arg(long, requires = "command")]
    target_hp: Option<u32>,
    /// Recipient MP points assigned at command submission and clamped to actor maxima.
    #[arg(long, requires = "command")]
    target_mp: Option<u16>,
    /// Unavailable recipient and replacement identities installed at command submission.
    #[arg(long, num_args = 2, value_delimiter = ',', requires = "command")]
    replace_target: Vec<u16>,
}

/// Applies caller-selected intents and status changes at their fixed tick.
///
/// Runs after menu input and before command admission.
pub(super) fn apply(world: &mut World, options: &CommandOptions, tick: u32) -> Result<()> {
    if let ([item, count], 1) = (options.stock_item.as_slice(), tick) {
        let item = ItemId::new(*item).context("stock item identity is invalid")?;
        let mut roots = world.query::<&mut BattleInventory>();
        let mut inventory = roots
            .single_mut(world)
            .context("stock inspection has no battle inventory")?;
        for _ in 0..*count {
            ensure!(inventory.add(&item), "battle stock cannot hold the item");
        }
    }
    if let Some(amount) = options.actor_limit.filter(|_| tick == 1) {
        let mut gauges = world.query::<(&ActorIdentity, &mut LimitGauge)>();
        for (identity, mut gauge) in gauges.iter_mut(world) {
            // The gauge starts the battle at this amount, as a saved gauge does.
            if options.command_actors.contains(&identity.id.value) {
                gauge.amount = amount;
                gauge.target = amount;
                gauge.displayed = amount;
            }
        }
    }
    if let Some(level) = options
        .actor_limit_level
        .filter(|_| tick == 1)
        .and_then(LimitLevel::from_raw)
    {
        let mut gauges = world.query::<(&ActorIdentity, &mut LimitGauge)>();
        for (identity, mut gauge) in gauges.iter_mut(world) {
            if options.command_actors.contains(&identity.id.value) {
                gauge.level = level;
            }
        }
    }
    if let Some(gil) = options.party_gil.filter(|_| tick == 1) {
        world
            .get_resource_mut::<GameMemory>()
            .context("party gil memory is absent")?
            .memory
            .set_gil(gil);
    }
    if let Some(seconds) = options.timed.filter(|_| tick == 1) {
        // Only an ordinary battle becomes timed, because the modes exclude each other.
        let mut modes = world.query::<&mut BattleMode>();
        for mut mode in modes.iter_mut(world) {
            if matches!(*mode, BattleMode::Ordinary) {
                *mode = BattleMode::Timed;
            }
        }
        // The countdown stores hours, minutes and seconds; 3600 seconds per hour.
        let hours = u8::try_from(seconds / 3600).context("countdown exceeds 255 hours")?;
        let minutes = ((seconds / 60) % 60) as u8;
        CountdownTimer::from_components(hours, minutes, (seconds % 60) as u8).write_to_memory(
            &mut world
                .get_resource_mut::<GameMemory>()
                .context("countdown memory is absent")?
                .memory,
        );
    }
    let Some(kind) = &options.command else {
        return Ok(());
    };
    if let [actor, percent] = options.actor_cover.as_slice() {
        if tick == 1 {
            let mut actors = world.query::<(Entity, &ActorIdentity)>();
            let entity = actors
                .iter(world)
                .find_map(|(entity, identity)| {
                    (identity.id.value == u16::from(*actor)).then_some(entity)
                })
                .context("Cover inspection actor is absent")?;
            world
                .get_mut::<CoverChance>(entity)
                .context("Cover inspection actor is not a party member")?
                .percent = *percent;
        }
    }
    if let [actor, generation, at] = options.release_actor_program.as_slice() {
        if *at == u64::from(tick) {
            let identity =
                u16::try_from(*actor).context("release actor identity exceeds its domain")?;
            let mut actors = world.query::<(Entity, &ActorIdentity)>();
            let entity = actors
                .iter(world)
                .find_map(|(entity, actor)| (actor.id.value == identity).then_some(entity))
                .context("release actor is absent")?;
            let mut invocation = world
                .get::<ActorProgram>(entity)
                .context("release actor program is absent")?
                .id;
            invocation.generation = *generation;
            println!("release tick {tick}: invocation={invocation:?}");
            world
                .get_resource_mut::<Messages<ActorReleased>>()
                .context("actor release messages are absent")?
                .write(ActorReleased {
                    program: invocation,
                });
        }
    }
    if let [actor, at, stream] = options.replace_actor_program.as_slice() {
        if *at == tick {
            let identity =
                u16::try_from(*actor).context("replacement actor identity exceeds its domain")?;
            let stream = u8::try_from(*stream).context("replacement stream exceeds its domain")?;
            let mut actors = world.query::<(Entity, &ActorIdentity)>();
            let entity = actors
                .iter(world)
                .find_map(|(entity, actor)| (actor.id.value == identity).then_some(entity))
                .context("replacement actor is absent")?;
            let invocation = program::start(world, entity, stream)?;
            println!("replacement tick {tick}: actor={identity} stream={stream} invocation={invocation:?}");
        }
    }
    if tick == options.actor_mp_at.unwrap_or(options.command_tick) {
        if let Some(mp) = options.actor_mp {
            let mut actors =
                world.query::<(&ActorIdentity, &mut LiveVitals, Option<&mut DisplayedActor>)>();
            for (identity, mut vitals, displayed) in actors.iter_mut(world) {
                if options.command_actors.contains(&identity.id.value) {
                    vitals.0.mp = mp.min(vitals.0.mp_max);
                    if let Some(mut displayed) = displayed {
                        displayed.snapshot.vitals.mp = vitals.0.mp;
                    }
                    println!(
                        "acting tick {tick}: actor={} MP={}",
                        identity.id.value, vitals.0.mp
                    );
                }
            }
        }
    }
    if options.kill_target_at == Some(tick) {
        let mut actors = world.query::<(&ActorIdentity, &mut StatusState, &mut LiveVitals)>();
        for (identity, mut statuses, mut vitals) in actors.iter_mut(world) {
            if options.command_targets.contains(&identity.id.value) {
                statuses.current.insert(&StatusEffect::Death);
                vitals.0.hp = 0;
                println!("target tick {tick}: actor={} Death", identity.id.value);
            }
        }
    }
    if tick == options.command_tick {
        if options.target_hp.is_some() || options.target_mp.is_some() {
            let mut actors =
                world.query::<(&ActorIdentity, &mut LiveVitals, Option<&mut DisplayedActor>)>();
            for (identity, mut vitals, displayed) in actors.iter_mut(world) {
                if !options.command_targets.contains(&identity.id.value) {
                    continue;
                }
                if let Some(hp) = options.target_hp {
                    vitals.0.hp = hp.min(vitals.0.hp_max);
                }
                if let Some(mp) = options.target_mp {
                    vitals.0.mp = mp.min(vitals.0.mp_max);
                }
                if let Some(mut displayed) = displayed {
                    displayed.snapshot.vitals = vitals.0;
                }
                println!(
                    "target tick {tick}: actor={} HP={} MP={}",
                    identity.id.value, vitals.0.hp, vitals.0.mp
                );
            }
        }
        if let [source, replacement] = options.replace_target.as_slice() {
            let mut actors =
                world.query::<(&ActorIdentity, &mut ActorFlags, &mut TargetRelations)>();
            for (identity, mut flags, mut relations) in actors.iter_mut(world) {
                if identity.id.value == *source {
                    flags.targetable = false;
                    relations.replacement = Some(ActorId {
                        value: *replacement,
                    });
                    println!("target tick {tick}: actor={source} replacement={replacement}");
                }
            }
        }
    }
    if options.stop_at == Some(tick)
        || options.resume_at == Some(tick)
        || options.kill_at == Some(tick)
    {
        let mut actors = world.query::<(&ActorIdentity, &mut StatusState, &mut LiveVitals)>();
        for (identity, mut statuses, mut vitals) in actors.iter_mut(world) {
            if !options.command_actors.contains(&identity.id.value) {
                continue;
            }
            if options.stop_at == Some(tick) {
                statuses.current.insert(&StatusEffect::Stop);
            }
            if options.resume_at == Some(tick) {
                statuses.current.remove(&StatusEffect::Stop);
            }
            if options.kill_at == Some(tick) {
                statuses.current.insert(&StatusEffect::Death);
                vitals.0.hp = 0;
            }
            println!(
                "command tick {tick}: actor={} statuses={:#010x}",
                identity.id.value,
                u32::from(&statuses.current)
            );
        }
    }
    let mime = options.mime_tick == Some(tick);
    if tick != options.command_tick && options.command_repeat_tick != Some(tick) && !mime {
        return Ok(());
    }
    // Reel strikes depend on each actor's learned Limits and selected level.
    let mut reels = Vec::new();
    if matches!(kind, CommandKind::Reels) {
        let symbols = options
            .command_reels
            .iter()
            .map(|symbol| match symbol {
                0 => Ok(ReelSymbol::Miss),
                1 => Ok(ReelSymbol::Hit),
                2 => Ok(ReelSymbol::Yeah),
                _ => Err(anyhow!("reel symbol {symbol} is outside 0..=2")),
            })
            .collect::<Result<Vec<_>>>()?;
        let mut members = world.query::<(&ActorIdentity, &PartyMember, &LimitGauge)>();
        let catalog = world
            .get_resource::<ItemCatalog>()
            .context("reel inspection has no item catalog")?;
        for (identity, member, gauge) in members.iter(world) {
            if options.command_actors.contains(&identity.id.value) {
                reels.push((
                    identity.id.value,
                    ReelStrike::from_symbols(
                        &LimitReel::list(catalog, &member.initial, &gauge.level),
                        &symbols,
                    ),
                ));
            }
        }
    }
    let mut roots = world.query::<&mut CommandIntents>();
    let mut intents = roots
        .single_mut(world)
        .context("command inspection has no scene queue")?;
    if mime {
        for actor in &options.command_actors {
            println!("command tick {tick}: actor={actor} intent=Mime");
            intents.queue.push_back(PlayerIntent {
                actor: ActorId { value: *actor },
                command: BattleCommand::Mime,
                follow: false,
            });
        }
        return Ok(());
    }
    for actor in &options.command_actors {
        let targets = options
            .command_targets
            .iter()
            .map(|value| ActorId { value: *value })
            .collect();
        let command = match kind {
            CommandKind::Attack => BattleCommand::Attack { targets },
            CommandKind::Magic => BattleCommand::Magic {
                scope: if options.command_magic_group || options.command_targets.len() > 1 {
                    TargetScope::Group
                } else {
                    TargetScope::Individual
                },
                ability: MagicId::new(
                    options
                        .command_magic
                        .context("Magic requires --command-magic")?,
                )
                .context("Magic identity is the absent-entry marker")?,
                targets,
            },
            CommandKind::EnemySkill => BattleCommand::EnemySkill {
                skill: options
                    .command_skill
                    .context("Enemy Skill requires --command-skill")?,
                targets,
            },
            CommandKind::Limit => BattleCommand::Limit {
                attack: options
                    .command_limit
                    .context("Limit requires --command-limit")?,
                targets,
            },
            CommandKind::Reels => BattleCommand::Reels {
                strikes: reels
                    .iter()
                    .find(|(value, _)| value == actor)
                    .map(|(_, strikes)| strikes.clone())
                    .context("Reels requires a party actor with a Limit gauge")?,
                pass: 0,
            },
            CommandKind::Slots => BattleCommand::Slots {
                attack: options
                    .command_limit
                    .context("Slots requires --command-limit")?,
                symbols: <[u8; 3]>::try_from(options.command_reels.as_slice())
                    .context("Slots requires three --command-reels symbols")?,
                summon: None,
            },
            CommandKind::Defend => BattleCommand::Defend,
            CommandKind::Mime => BattleCommand::Mime,
            CommandKind::Manipulate => BattleCommand::Manipulate { targets },
            CommandKind::Throw => BattleCommand::Throw {
                item: ItemId::new(
                    options
                        .command_item
                        .context("Throw requires --command-item")?,
                )
                .context("item identity exceeds the unified item domain")?,
                targets,
            },
            CommandKind::Coin => BattleCommand::Coin {
                amount: options
                    .command_coin
                    .context("Coin requires --command-coin")?,
                targets,
            },
            CommandKind::Steal => BattleCommand::Steal { targets },
            CommandKind::Sense => BattleCommand::Sense { targets },
            CommandKind::Morph => BattleCommand::Morph { targets },
            CommandKind::Deathblow => BattleCommand::Deathblow { targets },
            CommandKind::SlashAll
            | CommandKind::DoubleCut
            | CommandKind::Flash
            | CommandKind::QuadCut => BattleCommand::Slash {
                slash: match kind {
                    CommandKind::SlashAll => Slash::All,
                    CommandKind::DoubleCut => Slash::Double,
                    CommandKind::Flash => Slash::Flash,
                    _ => Slash::Quadruple,
                },
                targets,
                pass: 0,
            },
            CommandKind::Mug => BattleCommand::Mug { targets },
            CommandKind::Summon => BattleCommand::Summon {
                summon: SummonId::new(
                    options
                        .command_summon
                        .context("Summon requires --command-summon")?,
                )
                .context("summon identity is the absent-entry marker")?,
                targets,
            },
            CommandKind::Item => BattleCommand::Item {
                item: ItemId::new(
                    options
                        .command_item
                        .context("Item requires --command-item")?,
                )
                .context("item identity exceeds the unified item domain")?,
                targets,
                taken: false,
            },
        };
        println!("command tick {tick}: actor={actor} intent={command:?}");
        intents.queue.push_back(PlayerIntent {
            actor: ActorId { value: *actor },
            command,
            follow: false,
        });
    }
    Ok(())
}

/// Reports command ownership and checks stock reservation totals after fixed execution.
pub(super) fn report(world: &mut World) -> Result<()> {
    let mut roots = world.query::<(
        Entity,
        &PendingCommands,
        &ActiveCommand,
        &BattleInventory,
        &ResolvedActions,
        &ReactionQueue,
    )>();
    let Ok((root, pending, active, inventory, results, reactions)) = roots.single(world) else {
        return Ok(());
    };
    let pending_count: usize = pending.lanes.iter().map(|lane| lane.len()).sum();
    println!(
        "commands: pending={pending_count} deferred={} active={:?}",
        pending.deferred.len(),
        active.current
    );
    if let Some(CommandPhase::Prepared(invocation)) =
        active.current.as_ref().map(|execution| &execution.phase)
    {
        match invocation {
            Ok(invocation) => {
                ensure!(
                    !invocation.targets.is_empty(),
                    "prepared action has no recipients"
                );
                println!(
                    "invocation: targets={:?} critical={} definition={:?}",
                    invocation.targets, invocation.critical_bonus, invocation.definition
                );
            }
            Err(error) => println!("invocation failure: {error:?}"),
        }
    }
    let playback = world
        .get::<ActivePlayback>(root)
        .map(|active| {
            let bindings = world
                .get::<PlaybackBindings>(active.scope)
                .context("playback bindings are absent")?;
            println!(
                "playback bindings: acting={:?} subject={:?} targets={:?} source released={}",
                bindings.acting,
                bindings.subject,
                bindings.targets,
                world.get::<SourceReleased>(active.scope).is_some()
            );
            let playback = world
                .get::<ActionPlayback>(active.scope)
                .context("active playback scope is absent")?;
            let delivery = world
                .get::<ResultDelivery>(active.scope)
                .context("playback result delivery is absent")?;
            println!(
                "result delivery: pending={} delivered={} reactions={}",
                delivery.pending.len(),
                delivery.delivered.len(),
                delivery.reactions.len()
            );
            for reveal in &delivery.pending {
                let hit = playback
                    .resolved
                    .outcome
                    .as_ref()
                    .ok()
                    .and_then(|result| result.groups.get(reveal.result.group))
                    .and_then(|group| group.hits.get(reveal.result.hit))
                    .context("pending reveal occurrence is absent")?;
                ensure!(
                    hit.id == reveal.result,
                    "pending reveal identity differs from its result"
                );
                println!(
                    "pending reveal {:?}: owner {:?}, mode={:?}",
                    reveal.result, reveal.owner, reveal.mode
                );
            }
            Ok(playback)
        })
        .transpose()?;
    results::report(results, active, playback)?;
    if let Some(fault) = world.get::<PlaybackFault>(root) {
        println!(
            "playback selection fault {:?}: {}",
            fault.action, fault.description
        );
    }
    for request in &reactions.pending {
        let kinds = match &request.trigger {
            ReactionTrigger::Death => "3",
            ReactionTrigger::Successful { secondary: None } => "2",
            ReactionTrigger::Successful {
                secondary: Some(SecondaryReaction::DarknessSensitive),
            } => "2,4",
            ReactionTrigger::Successful {
                secondary: Some(SecondaryReaction::Ordinary),
            } => "2,5",
        };
        ensure!(
            results
                .pending
                .iter()
                .any(|action| action.id == request.action)
                || playback.is_some_and(|playback| playback.resolved.id == request.action),
            "reaction context is absent from playback and the result outbox"
        );
        println!(
            "reaction action {}: source={} target={} kinds={kinds}",
            request.action.sequence, request.source.value, request.target.value
        );
    }
    let mut owned = 0usize;
    for (class, lane) in pending.lanes.iter().enumerate() {
        for work in lane {
            let command = match work {
                QueuedWork::Command(command) => command,
                QueuedWork::WaitMessages(waiting) => {
                    ensure!(
                        usize::from(&waiting.class) == class,
                        "message barrier is in the wrong scheduling lane"
                    );
                    println!("pending message barrier class {class}: {waiting:?}");
                    continue;
                }
                QueuedWork::Message(message) => {
                    ensure!(
                        usize::from(&message.class) == class,
                        "message is in the wrong scheduling lane"
                    );
                    println!("pending message class {class}: {message:?}");
                    continue;
                }
            };
            ensure!(
                usize::from(&command.class) == class,
                "command is in the wrong scheduling lane"
            );
            println!("pending class {class}: {command:?}");
            owned += usize::from(command.reservation.is_some());
        }
    }
    for command in &pending.deferred {
        println!("deferred: {command:?}");
        owned += usize::from(command.reservation.is_some());
    }
    if let Some(execution) = &active.current {
        owned += usize::from(execution.queued.reservation.is_some());
    }
    let mut reserved = 0usize;
    for (slot, entry) in inventory.slots.iter().enumerate() {
        // A W-Item gift can lift available plus reserved above 99, never either count alone.
        ensure!(
            entry.available <= 99 && entry.reserved <= 99,
            "battle stock exceeds its stack limit"
        );
        reserved += usize::from(entry.reserved);
        if let Some(item) = &entry.item {
            println!(
                "stock slot {slot}: item={} available={} reserved={}",
                item.raw(),
                entry.available,
                entry.reserved
            );
        }
    }
    ensure!(
        owned == reserved,
        "command item ownership differs from reserved stock"
    );
    Ok(())
}
