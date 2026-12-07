//! Reports AI program inputs, action context and live actor history.
//!
//! Inspection checks choreography identities and resource projections after
//! fixed execution. Reporting preserves program and pending-output ownership.

use crate::actor::pose::IdlePose;
use crate::ai::{
    catalog::{AiPrograms, SceneActions},
    formation::PendingFormationScripts,
    globals::AiGlobals,
    history::AiHistory,
    host::CombatHost,
    output::{AiOutput, AiOutputs},
    runtime::AiFault,
    spawn::AiFormation,
    status,
};
use crate::combatant::{
    state::{AiActor, LiveVitals},
    ActorIdentity,
};

use crate::turn::command::SchedulingClass;

use anyhow::{bail, ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_vm_battle::{
    actor::ActorMask,
    host::{ActionRequest, BattleHost},
    instruction::ValueWidth,
    memory::MemoryAccess,
};

/// Reports the accepted formation's AI inputs without executing scripts.
pub(super) fn report(world: &mut World) -> Result<()> {
    let mut scenes = world.query::<(&AiFormation, &AiPrograms, &SceneActions)>();
    let Ok((formation, programs, actions)) = scenes.single(world) else {
        return Ok(());
    };
    println!(
        "AI formation {}: layout={:?} party={} enemy={} formation={} selectors",
        formation.id.value,
        formation.layout,
        programs.party.entries().count(),
        programs.enemy.entries().count(),
        programs.formation.entries().count(),
    );
    for attack in &actions.attacks {
        println!(
            "AI attack {}: MP={} power={} formula={:?}",
            attack.id,
            attack.definition.mp_cost,
            attack.definition.damage.power,
            attack.definition.damage.calculation.formula,
        );
    }
    for (group, policy) in actions.turn_policies.iter().enumerate() {
        println!(
            "AI enemy policy {group}: default={} select_while_silenced={}",
            policy.default_attack, policy.select_while_silenced,
        );
    }
    for (group, bindings) in actions.enemies.iter().enumerate() {
        for binding in bindings {
            ensure!(
                actions
                    .attacks
                    .iter()
                    .any(|attack| attack.id == binding.attack),
                "enemy action binding has no scene attack"
            );
            println!(
                "AI enemy group {group}: attack={} stream={} camera={:?}",
                binding.attack, binding.animation, binding.camera,
            );
        }
    }
    let mut faults = world.query::<&AiFault>();
    if let Ok(fault) = faults.single(world) {
        bail!("battle AI fault: {}", fault.description);
    }
    let mut outputs = world.query::<&AiOutputs>();
    if let Ok(outputs) = outputs.single(world) {
        for entry in &outputs.pending {
            match &entry.output {
                AiOutput::Action(request) => println!(
                    "AI output class {}: actor={} command={:02x} attack={} targets={:03x}",
                    usize::from(&entry.class),
                    usize::from(&request.actor),
                    request.command,
                    request.attack,
                    u16::from(&request.targets)
                ),
                AiOutput::Text { request, argument } => println!(
                    "AI text class {}: actor={} argument={argument} bytes={:02x?}",
                    usize::from(&entry.class),
                    usize::from(&request.actor),
                    request.bytes
                ),
            }
        }
    }
    let mut globals = world.query::<&AiGlobals>();
    if let Ok(globals) = globals.single(world) {
        println!(
            "AI action context: command={:02x} argument={:02x} attack={} elements={:04x} flags={:04x}",
            MemoryAccess::Byte { byte: 0 }.read(&globals.bytes)?,
            MemoryAccess::Byte { byte: 1 }.read(&globals.bytes)?,
            MemoryAccess::Word { byte: 0x2a }.read(&globals.bytes)?,
            MemoryAccess::Word { byte: 0x24 }.read(&globals.bytes)?,
            MemoryAccess::Word { byte: 0x2e }.read(&globals.bytes)?,
        );
    }
    let mut formation = world.query::<(&PendingFormationScripts, &AiGlobals)>();
    if let Ok((pending, globals)) = formation.single(world) {
        println!(
            "AI formation dispatch: pending={:04x} setup={:04x} state={:04x}",
            pending.mask,
            MemoryAccess::Word { byte: 0x2c }.read(&globals.bytes)?,
            MemoryAccess::Word { byte: 0x22 }.read(&globals.bytes)?,
        );
    }
    let mut actors = world.query::<(
        Entity,
        &ActorIdentity,
        &AiActor,
        &LiveVitals,
        &AiHistory,
        &IdlePose,
    )>();
    for (entity, identity, lane, vitals, history, pose) in actors.iter(world) {
        ensure!(
            status::read(world, entity, &MemoryAccess::Dword { byte: 0x2c })? == vitals.0.hp
                && status::read(world, entity, &MemoryAccess::Word { byte: 0x28 })?
                    == u32::from(vitals.0.mp),
            "AI resource projection differs from combat state"
        );
        println!(
            "AI status lane {}: actor={} HP={} MP={} idle={}",
            usize::from(&lane.slot),
            identity.id.value,
            vitals.0.hp,
            vitals.0.mp,
            pose.selector,
        );
        println!(
            "AI history lane {}: targets={:03x} successful={:03x} clear={:03x} set={:03x}",
            usize::from(&lane.slot),
            history.targets,
            history.successful,
            history.flag_clear,
            history.flag_set,
        );
    }
    Ok(())
}

/// Applies inspection status writes in argument order before fixed AI and command execution.
///
/// Repeated options supply groups of actor identity, bit address, width and value.
pub(super) fn apply(world: &mut World, arguments: &[u32]) -> Result<()> {
    if arguments.is_empty() {
        return Ok(());
    }
    ensure!(
        arguments.len().is_multiple_of(4),
        "AI status writes require groups of actor, bit address, width and value"
    );
    for arguments in arguments.chunks_exact(4) {
        let [actor, address, width, value] = arguments else {
            continue;
        };
        ensure!(
            *address >= 0x4000,
            "AI status write requires an actor-relative bit address"
        );
        let width = match width {
            0 => ValueWidth::Bit,
            1 => ValueWidth::Byte,
            2 => ValueWidth::Word,
            3 => ValueWidth::Dword,
            _ => bail!("AI status width exceeds three"),
        };
        let mut actors = world.query::<(Entity, &ActorIdentity)>();
        let entity = actors
            .iter(world)
            .find_map(|(entity, identity)| {
                (u32::from(identity.id.value) == *actor).then_some(entity)
            })
            .context("AI status write actor is absent")?;
        let access = MemoryAccess::from_bit_address(address - 0x4000, &width);
        status::write(world, entity, &access, *value)?;
        println!(
            "AI status write: actor={actor} address={address:04x} width={width:?} value={}",
            status::read(world, entity, &access)?
        );
    }
    Ok(())
}

/// Queues caller-selected requests through the live AI host before fixed ticks.
///
/// Arguments select actor identity, command and argument words, target-lane bits
/// and scheduling class in groups of five. All numeric domains are checked
/// before the first request changes the outbox.
pub(super) fn queue(world: &mut World, arguments: &[u32]) -> Result<()> {
    if arguments.is_empty() {
        return Ok(());
    }
    ensure!(
        arguments.len().is_multiple_of(5),
        "AI actions require groups of actor, command, argument, targets and class"
    );
    let mut roots = world.query_filtered::<Entity, With<AiPrograms>>();
    let root = roots
        .single(world)
        .context("AI action has no scene owner")?;
    let mut actors = world.query::<(&ActorIdentity, &AiActor)>();
    let mut requests = Vec::new();
    for arguments in arguments.chunks_exact(5) {
        let [actor, command, attack, targets, class] = arguments else {
            continue;
        };
        let lane = actors
            .iter(world)
            .find_map(|(identity, ai)| (u32::from(identity.id.value) == *actor).then_some(ai.slot))
            .context("AI action actor is absent")?;
        ensure!(
            *targets <= 0x03ff,
            "AI target mask exceeds the ten-lane domain"
        );
        requests.push((
            ActionRequest {
                actor: lane,
                targets: ActorMask::from(u16::try_from(*targets)?),
                command: u16::try_from(*command)?,
                attack: u16::try_from(*attack)?,
            },
            SchedulingClass::try_from(u8::try_from(*class)?)?,
        ));
    }
    for (request, class) in requests {
        CombatHost { world, root, class }.queue_action(request)?;
    }
    Ok(())
}
