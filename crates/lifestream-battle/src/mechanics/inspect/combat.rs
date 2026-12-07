//! Checks combat values through registered actor components.
//!
//! The offscreen inspector enforces resource bounds and AI lane ownership.
//! Initial captures also check consistency with starting party projections.

use crate::action::manipulate::Manipulation;
use crate::ai::status::ScriptScratch;
use crate::combatant::{
    affinities::{Affinities, ElementSet},
    cover::CoverChance,
    enemy::EnemyMember,
    limit::LimitGauge,
    modifiers::StatModifiers,
    party::PartyMember,
    state::{ActorFlags, AiActor, CombatStats, ControlOwner, LiveVitals, TargetProperties},
    status::StatusState,
    support::SpellSupport,
    ActorIdentity, ActorSource,
};
use crate::status::{periodic::PeriodicHp, StatusTimers};
use lifestream_app::resource::ItemCatalog;

use anyhow::{bail, ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::StatusEffect;
use std::collections::BTreeSet;

/// Reports live combat and control-link invariants and checks starting projections when initial is true.
pub(super) fn report(world: &mut World, initial: bool) -> Result<()> {
    let mut actors = world.query::<(
        &ActorIdentity,
        &AiActor,
        &LiveVitals,
        &CombatStats,
        &StatusState,
        &Affinities,
        &ControlOwner,
        &ActorFlags,
        &TargetProperties,
        (Option<&PartyMember>, Option<&CoverChance>),
        Option<&EnemyMember>,
        Option<&SpellSupport>,
        Option<&LimitGauge>,
        &StatModifiers,
    )>();
    let catalog = world.get_resource::<ItemCatalog>();
    let mut lanes = BTreeSet::new();
    for (
        identity,
        ai,
        vitals,
        stats,
        statuses,
        affinities,
        control,
        flags,
        target,
        (party, cover),
        enemy,
        support,
        limit,
        modifiers,
    ) in actors.iter(world)
    {
        let lane = usize::from(&ai.slot);
        ensure!(lanes.insert(lane), "duplicate combat AI lane {lane}");
        ensure!(
            vitals.0.hp <= vitals.0.hp_max && vitals.0.mp <= vitals.0.mp_max,
            "combat lane {lane} exceeds maximum resources"
        );
        match &identity.source {
            ActorSource::Party { slot, .. } => {
                ensure!(
                    lane == slot.index() && matches!(control, ControlOwner::Player),
                    "party AI binding differs"
                );
                let Some(party) = party else {
                    bail!("party lane {lane} has no starting loadout");
                };
                println!("party lane {lane}: abilities={:?}", party.initial.abilities);
                println!(
                    "Cover lane {lane}: {}%",
                    cover.context("party Cover chance is absent")?.percent
                );
                let limit = limit.context("party Limit gauge is absent")?;
                println!(
                    "Limit lane {lane}: live={} target={} gauge={} level={:?} divisor={:?} blocked={}",
                    limit.amount,
                    limit.target,
                    limit.displayed,
                    limit.level,
                    catalog.and_then(|catalog| catalog
                        .limit_gain_divisor(&party.initial.character_id, &limit.level)),
                    limit.blocked
                );
                let support = support.context("party spell support is absent")?;
                for spell in &support.spells {
                    println!(
                        "spell support lane {lane}: spell={} All={}",
                        spell.ability.raw(),
                        spell.all
                    );
                }
                if initial {
                    ensure!(
                        vitals.0.hp == u32::from(party.initial.hp_current)
                            && vitals.0.mp == party.initial.mp_current,
                        "party lane {lane} differs from starting resources"
                    );
                    ensure!(
                        stats.attack == party.initial.stats.attack.max(1)
                            && stats.defense == party.initial.stats.defense,
                        "party lane {lane} differs from projected combat statistics"
                    );
                }
                // Status-only Death can retain positive HP after hit application.
                ensure!(
                    vitals.0.hp != 0 || statuses.current.contains(&StatusEffect::Death),
                    "zero party HP has no Death status"
                );
            }
            ActorSource::Enemy { slot, enemy: id } => {
                ensure!(
                    lane == usize::from(*slot) + 4 && matches!(control, ControlOwner::EnemyAi),
                    "enemy AI binding differs"
                );
                let Some(enemy) = enemy else {
                    bail!("enemy lane {lane} has no definition binding");
                };
                ensure!(
                    enemy.enemy == *id && enemy.group < 3,
                    "enemy definition binding differs"
                );
                println!(
                    "enemy lane {lane}: id={} group={}",
                    enemy.enemy, enemy.group
                );
            }
            ActorSource::Preview => bail!("preview actor has combat components"),
        }
        println!("combat lane {lane}: HP={}/{} MP={}/{} level={} attack={} magic={} defense={}/{} dex={} luck={} evade={}/{}",
            vitals.0.hp, vitals.0.hp_max, vitals.0.mp, vitals.0.mp_max, stats.level, stats.attack, stats.magic,
            stats.defense, stats.magic_defense, stats.dexterity, stats.luck, stats.evasion, stats.magic_evasion);
        println!(
            "  percentages={modifiers:?} effective={:?}",
            modifiers.effective(stats)
        );
        println!("  status={:08x} previous={:08x} protection={:08x} flags={:08x} row={} cover={:04x} back={}/8",
            u32::from(&statuses.current), u32::from(&statuses.previous), u32::from(&affinities.protection), u32::from(flags), target.row, target.cover, target.back_multiplier);
        println!(
            "  elements={:04x?} status categories={:08x?} all-element response={:?}",
            affinities
                .elements
                .iter()
                .map(u16::from)
                .collect::<Vec<_>>(),
            affinities
                .statuses
                .iter()
                .map(u32::from)
                .collect::<Vec<_>>(),
            affinities.element_response(&ElementSet::ALL)
        );
    }
    println!("combat actors: {}", lanes.len());
    let mut links = world.query::<(&ActorIdentity, &Manipulation)>();
    let mut count = 0;
    for (controller, link) in links.iter(world) {
        let statuses = actors
            .iter(world)
            .find_map(|(identity, _, _, _, statuses, ..)| {
                (identity.id == link.target).then_some(statuses)
            })
            .context("Manipulate target is absent")?;
        ensure!(
            statuses.current.contains(&StatusEffect::Manipulate)
                && !statuses.current.contains(&StatusEffect::Death),
            "Manipulate link has an uncontrolled target"
        );
        println!(
            "Manipulate link: controller={} target={}",
            controller.id.value, link.target.value
        );
        count += 1;
    }
    println!("Manipulate links: {count}");
    let mut scratch = world.query::<(&ActorIdentity, &ScriptScratch)>();
    for (identity, scratch) in scratch.iter(world) {
        println!(
            "AI scratch actor {}: flag={} value={} mode={} counter={} mask={:04x}",
            identity.id.value,
            scratch.flag,
            scratch.value,
            scratch.mode,
            scratch.counter,
            scratch.mask
        );
    }
    let mut timers = world.query::<(&ActorIdentity, &StatusTimers)>();
    for (identity, timers) in timers.iter(world) {
        println!("status timers actor {}: {timers:?}", identity.id.value);
    }
    let mut hp = world.query::<(&ActorIdentity, &PeriodicHp)>();
    for (identity, hp) in hp.iter(world) {
        println!("periodic HP actor {}: {hp:?}", identity.id.value);
    }
    Ok(())
}
