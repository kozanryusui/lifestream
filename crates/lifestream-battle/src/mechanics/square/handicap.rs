//! Applies landed Battle Square handicaps to the participant.
//!
//! The battle copy of the participant's record receives the newest handicap.
//! The participant's loadout is then resolved again from that record, and the
//! derived handicaps of every landed draw apply again on top of it:
//!
//! | Icon | Effect |
//! | --- | --- |
//! | 0..4 | Removes equipped Magic, Summon, Support, Independent or Command materia. |
//! | 5 | Removes all equipped materia. |
//! | 6 | Removes the accessory. |
//! | 7 | Disables the Item and W-Item commands of the party for the rest of the battle. |
//! | 8 | Every round: halves Defense; two draws halve it twice. |
//! | 9 | Every round: halves Attack. |
//! | 10 | Halves the saved Dexterity. |
//! | 11 | Every round: halves the accuracy of the weapon attack; no table entry selects it. |
//! | 12, 13, 14 | Next round: adds Small, Poison or Frog unless the actor is protected. |
//! | 15 | Subtracts `hours * 30` from current HP, with hours of play time from 0 through 99. |
//! | 16, 17 | Subtracts 5 or 10 levels. |
//! | 18, 19, 20 | Halves base HP, base MP or both. |
//! | 21 | Sets current MP to zero. |
//! | 22 | No handicap. |
//! | 23 | Next round: restores half of maximum HP. |
//!
//! Subtractions wrap like the original's byte and word stores. A level of zero
//! or above 100 then becomes 1, and current HP of zero or above 9999 becomes 1.
//!
//! The record changes apply when window 28 closes. The next-round effects of
//! icons 12, 13, 14 and 23 wait in [`BattleSquare`] until the next formation
//! loads: [`next_round`] then applies them and queues a
//! [`BattleCommand::SelfEffect`] that shows the kernel attack effect on the
//! participant:
//!
//! | Icon | Change | Kernel attack effect |
//! | --- | --- | --- |
//! | 12 | Small (`0x1000`) | `10` (Mini) |
//! | 13 | Poison (`0x08`) | `39` (Bio) |
//! | 14 | Frog (`0x800`) | `10` (Mini) |
//! | 23 | Half of maximum HP | `0` (Cure) |
//!
//! The effect plays also when the actor is protected against the status.

use super::BattleSquare;
use crate::{
    combatant::{
        affinities::Affinities,
        party::{self, PartyMember},
        state::LiveVitals,
        status::StatusState,
        support::EnemySkills,
        ActorIdentity,
    },
    mode::BattleMode,
    presentation::resources::DisplayedActor,
    turn::command::{BattleCommand, PendingCommands, QueuedCommand, QueuedWork, SchedulingClass},
};
use lifestream_app::game::GameMemory;
use lifestream_app::resource::ItemCatalog;
use lifestream_state::character_state::CharacterState;

use anyhow::{Context as ContextExt, Error, Result};
use bevy::prelude::*;
use lifestream_formats::{kernel::kernel1::init::CharacterRecord, MateriaCategory, StatusEffect};
use log::info;
use std::mem;

/// Lists the next-round effects of a handicap.
pub(super) enum NextRound {
    /// Applies no next-round effect.
    None,
    /// Adds a status that the actor is not protected against.
    Status(StatusEffect),
    /// Restores half of maximum HP, capped at the maximum.
    Restore,
}

/// Applies the latest landed handicap and rebuilds the participant.
///
/// Changes the battle copy of the participant's record, then replaces the
/// participant actor's loadout, vitals, statistics, affinities, spell uses and
/// support triggers. Statuses, the Limit gauge and the row stay. The
/// next-round effect waits for [`next_round`].
pub(super) fn apply(world: &mut World, root: Entity) -> Result<()> {
    // Play time hours are capped at 99, which the 359999 second cap gives.
    let hours = world.get_resource::<GameMemory>().map_or(0, |memory| {
        memory.memory.total_seconds_played().min(359_999) / 3600
    });
    let (mut state, slot) = world.resource_scope(|world, catalog: Mut<ItemCatalog>| {
        let mut mode = world
            .get_mut::<BattleMode>(root)
            .context("battle mode is absent")?;
        let square = mode
            .square_mut()
            .context("Battle Square state disappeared")?;
        let icons: Vec<u8> = square
            .columns
            .iter()
            .map(|column| column.landed().icon)
            .collect();
        let latest = *icons
            .last()
            .context("Battle Square has no drawn handicap")?;
        square.next_round = change(&mut square.record, latest, hours, &catalog);
        let mut state = CharacterState::resolve(square.character, square.record.clone(), &catalog)?;
        for icon in &icons {
            match icon {
                7 => square.item_seal = true,
                8 => state.stats.defense >>= 1,
                9 => state.stats.attack >>= 1,
                11 => {
                    if let Some(weapon) = state.weapon.weapon_attack.as_mut() {
                        weapon.action.damage.accuracy >>= 1;
                    }
                }
                _ => {}
            }
        }
        Ok::<_, Error>((state, square.slot))
    })?;
    let mut members = world.query::<(Entity, &PartyMember)>();
    let (actor, kernel_scripts) = members
        .iter(world)
        .find(|(_, member)| member.initial.identity == state.identity)
        .map(|(entity, member)| (entity, member.initial.kernel_scripts))
        .context("Battle Square participant has no actor")?;
    // The record snapshot does not know whether the participant is the playable Sephiroth.
    state.kernel_scripts = kernel_scripts;
    let (combat, ..) = party::combat(&slot, &state)?;
    let (support, enemy_skills, triggers) = party::loadout(&state);
    let vitals = combat.vitals;
    let mut entity = world.entity_mut(actor);
    if let Some(mut displayed) = entity.get_mut::<DisplayedActor>() {
        displayed.snapshot.vitals = vitals.0;
    }
    if let Some(enemy_skills) = enemy_skills {
        entity.insert(enemy_skills);
    } else {
        entity.remove::<EnemySkills>();
    }
    entity.insert((
        vitals,
        combat.stats,
        combat.affinities,
        support,
        triggers,
        PartyMember { initial: state },
    ));
    Ok(())
}

/// Applies the waiting next-round effect when the next formation loads.
///
/// The formation transition calls this after it drops the queued work, so the
/// queued [`BattleCommand::SelfEffect`] plays in the new round. Does nothing
/// without a waiting effect.
pub(super) fn next_round(world: &mut World, root: Entity) -> Result<()> {
    let Some((next, character)) = world
        .get_mut::<BattleMode>(root)
        .and_then(|mode| mode.into_inner().square_mut())
        .map(|square: &mut BattleSquare| {
            (
                mem::replace(&mut square.next_round, NextRound::None),
                square.character,
            )
        })
    else {
        return Ok(());
    };
    let attack = match &next {
        NextRound::None => return Ok(()),
        NextRound::Status(StatusEffect::Poison) => 39,
        NextRound::Status(_) => 10,
        NextRound::Restore => 0,
    };
    let mut members = world.query::<(
        &ActorIdentity,
        &PartyMember,
        &Affinities,
        &mut LiveVitals,
        &mut StatusState,
        Option<&mut DisplayedActor>,
    )>();
    let (identity, _, affinities, mut vitals, mut statuses, displayed) = members
        .iter_mut(world)
        .find(|(_, member, ..)| member.initial.identity == character)
        .context("Battle Square participant has no actor")?;
    match &next {
        NextRound::Status(effect) => {
            if !affinities.protection.contains(effect) {
                statuses.current.insert(effect);
            }
        }
        NextRound::Restore => {
            vitals.0.hp = (vitals.0.hp + vitals.0.hp_max / 2).min(vitals.0.hp_max)
        }
        NextRound::None => {}
    }
    if let Some(mut displayed) = displayed {
        displayed.snapshot.vitals = vitals.0;
        displayed.snapshot.statuses = statuses.current;
    }
    let actor = identity.id;
    info!("Battle Square next round shows kernel attack {attack} effect");
    world
        .get_mut::<PendingCommands>(root)
        .context("battle pending commands are absent")?
        .lanes
        .get_mut(usize::from(&SchedulingClass::STATUS))
        .context("status scheduling lane is absent")?
        .push_back(QueuedWork::Command(QueuedCommand {
            actor,
            command: BattleCommand::SelfEffect { attack },
            class: SchedulingClass::STATUS,
            reservation: None,
            mimed: false,
            controller: None,
            follow: false,
            quadra: None,
        }));
    Ok(())
}

/// Applies a handicap to the saved values of `record` and returns its next-round effect.
fn change(record: &mut CharacterRecord, icon: u8, hours: u32, catalog: &ItemCatalog) -> NextRound {
    let mut next = NextRound::None;
    let category = match icon {
        0 => Some(MateriaCategory::Magic),
        1 => Some(MateriaCategory::Summon),
        2 => Some(MateriaCategory::Support),
        3 => Some(MateriaCategory::Independent),
        4 => Some(MateriaCategory::Command),
        _ => None,
    };
    match icon {
        0..=5 => {
            for socket in record
                .materia_weapon
                .iter_mut()
                .chain(record.materia_armor.iter_mut())
            {
                let broken = socket.as_ref().is_some_and(|materia| {
                    category.is_none()
                        || catalog.materia(materia.id()).is_some_and(|definition| {
                            Some(&definition.category) == category.as_ref()
                        })
                });
                if broken {
                    *socket = None;
                }
            }
        }
        6 => record.accessory = None,
        10 => record.dexterity >>= 1,
        12 => next = NextRound::Status(StatusEffect::Small),
        13 => next = NextRound::Status(StatusEffect::Poison),
        14 => next = NextRound::Status(StatusEffect::Frog),
        // Hours are at most 99, so the product is at most 2970.
        15 => record.hp_current = record.hp_current.wrapping_sub((hours * 30) as u16),
        16 => record.level = record.level.wrapping_sub(5),
        17 => record.level = record.level.wrapping_sub(10),
        18 => record.hp_base >>= 1,
        19 => record.mp_base >>= 1,
        20 => {
            record.hp_base >>= 1;
            record.mp_base >>= 1;
        }
        21 => record.mp_current = 0,
        23 => next = NextRound::Restore,
        _ => {}
    }
    if record.level == 0 || record.level > 100 {
        record.level = 1;
    }
    if record.hp_current == 0 || record.hp_current > 9999 {
        record.hp_current = 1;
    }
    next
}
