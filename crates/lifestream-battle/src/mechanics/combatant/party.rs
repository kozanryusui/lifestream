//! Installs persistent character snapshots on battle roster entities.
//!
//! Preparation owns these snapshots until scene acceptance. Construction binds
//! them by persistent slot and identity after actor registration. Battle systems
//! read the initial loadout; teardown releases it with the actor.

use super::{
    affinities::Affinities,
    cover::CoverChance,
    limit::LimitGauge,
    reward::RewardFactors,
    state::{
        ActorFlags, AiActor, CombatBundle, CombatStats, ControlOwner, LiveVitals, TargetProperties,
        Vitals,
    },
    status::{StatusSet, StatusState},
    support::{
        self, CommandUses, EnemySkills, SpellSupport, SpellUses, SummonUses, SupportTriggers,
    },
    ActorIdentity, ActorSource,
};
use crate::actor::pose::{HurtAction, IdlePose};
use lifestream_app::resource::{CharacterMateriaEffect, MateriaLevelEffect};
use lifestream_state::character_state::CharacterState;

use anyhow::Result;
use bevy::prelude::*;
use lifestream_formats::{
    CharacterRow, EquipmentSpecialEffect, MateriaAbility, MateriaInstance, StatusEffect,
};
use lifestream_state::ActivePartySlot;
use lifestream_vm_battle::actor::ActorSlot;
use log::warn;

/// Holds party snapshots awaiting accepted actor construction.
pub(crate) struct PreparedParty {
    /// Persistent slots and snapshots in slot order, consumed by scene construction.
    pub members: Vec<(ActivePartySlot, CharacterState)>,
}

/// Retains the character's initial conditions for the accepted battle.
#[derive(Component)]
pub(crate) struct PartyMember {
    /// Preparation-time character loadout, authoritative as the battle's starting state.
    pub initial: CharacterState,
}

/// Constructs live party values from the character's resolved starting state.
pub(crate) fn combat(
    slot: &ActivePartySlot,
    initial: &CharacterState,
) -> Result<(CombatBundle, RewardFactors, LimitGauge, CoverChance)> {
    let rewards = RewardFactors::from_character(initial)?;
    let cover = CoverChance::from_character(initial)?;
    let mut current = StatusSet::default();
    for effect in [StatusEffect::Sadness, StatusEffect::Fury] {
        if initial.status_effects.contains(&effect) {
            current.insert(&effect);
        }
    }
    if initial.hp_current == 0 {
        current.insert(&StatusEffect::Death);
    }
    let mut permanent = StatusSet::default();
    for special in &initial.effects.special_effects {
        let effects = match special {
            EquipmentSpecialEffect::Haste => vec![StatusEffect::Haste],
            EquipmentSpecialEffect::Berserk => vec![StatusEffect::Berserk],
            EquipmentSpecialEffect::CurseRing => vec![StatusEffect::DeathSentence],
            EquipmentSpecialEffect::Reflect => vec![StatusEffect::Reflect],
            EquipmentSpecialEffect::Barriers => {
                vec![StatusEffect::Barrier, StatusEffect::MagicBarrier]
            }
            EquipmentSpecialEffect::StealingRateIncrease
            | EquipmentSpecialEffect::ManipulationRateIncrease => continue,
        };
        let starting = StatusSet::from_effects(&effects);
        current.insert_all(&starting);
        // Starting barriers can be removed; the other accessory statuses also confer protection.
        if !matches!(special, EquipmentSpecialEffect::Barriers) {
            permanent.insert_all(&starting);
        }
    }
    let mut flags = ActorFlags::default();
    flags.targetable = true;
    flags.back_row = matches!(initial.row, CharacterRow::Back);
    Ok((
        CombatBundle {
            idle_pose: IdlePose::default(),
            hurt_action: HurtAction { selector: 5 },
            vitals: LiveVitals(Vitals {
                hp: u32::from(initial.hp_current.min(initial.hp_max)),
                hp_max: u32::from(initial.hp_max),
                mp: initial.mp_current.min(initial.mp_max),
                mp_max: initial.mp_max,
            }),
            stats: CombatStats {
                level: initial.level,
                attack: initial.stats.attack.max(1),
                magic: initial.stats.magic_attack,
                defense: initial.stats.defense,
                magic_defense: initial.stats.magic_defense,
                dexterity: initial.stats.dexterity,
                luck: initial.stats.luck,
                evasion: initial.stats.defense_percent,
                magic_evasion: initial.stats.magic_defense_percent,
            },
            modifiers: Default::default(),
            statuses: StatusState {
                settled: current,
                current,
                previous: StatusSet::default(),
                reflections: 3,
            },
            affinities: Affinities::from_equipment(&initial.effects, &permanent),
            ai: AiActor {
                slot: ActorSlot::try_from(slot.index())?,
            },
            control: ControlOwner::Player,
            flags,
            target: TargetProperties {
                row: 0,
                cover: 0,
                back_multiplier: 0x10,
            },
        },
        rewards,
        LimitGauge::new(initial)?,
        cover,
    ))
}

/// Constructs spell uses, learned Enemy Skills and support triggers from a loadout.
///
/// Enemy Skills are absent without equipped Enemy Skill materia.
pub(crate) fn loadout(
    initial: &CharacterState,
) -> (SpellSupport, Option<EnemySkills>, SupportTriggers) {
    let mut support = SpellSupport {
        spells: initial
            .abilities
            .iter()
            .filter_map(|entry| match &entry.id {
                MateriaAbility::Magic(ability) => Some(SpellUses {
                    ability: *ability,
                    all: entry.all_uses,
                    quadra: entry.quadra_uses,
                }),
                _ => None,
            })
            .collect(),
        summons: initial
            .abilities
            .iter()
            .filter_map(|entry| match &entry.id {
                MateriaAbility::Summon(summon) => Some(SummonUses {
                    summon: *summon,
                    remaining: entry.summon_uses,
                    quadra: entry.quadra_uses,
                }),
                _ => None,
            })
            .collect(),
        commands: Vec::new(),
    };
    // Each Mega All adds its learned level, at most 5, to the group uses of the
    // commands that it lets target a group.
    let mega_all: u8 = initial
        .materia_weapon
        .iter()
        .chain(&initial.materia_armor)
        .flatten()
        .filter(|materia| {
            materia.effects.iter().any(|effect| {
                matches!(
                    effect,
                    MateriaLevelEffect::Character(CharacterMateriaEffect::MegaAll(_))
                )
            })
        })
        .map(|materia| materia.level.min(5) as u8)
        .fold(0, u8::saturating_add);
    if mega_all > 0 {
        support.commands = initial
            .commands
            .iter()
            .flatten()
            .filter(|command| support::mega_all_command(command))
            .map(|command| CommandUses {
                command: *command,
                all: mega_all,
            })
            .collect();
    }
    // Learned skills combine across every equipped Enemy Skill materia.
    let enemy_skills = initial
        .materia_weapon
        .iter()
        .chain(&initial.materia_armor)
        .flatten()
        .filter_map(|materia| match &materia.instance {
            MateriaInstance::EnemySkill { learned, .. } => Some(learned.to_raw()),
            _ => None,
        })
        .reduce(|mask, learned| mask | learned)
        .map(|learned| EnemySkills {
            learned,
            initial: learned,
            listed: learned,
        });
    let triggers = SupportTriggers {
        entries: initial.triggers.clone(),
        opening: true,
    };
    (support, enemy_skills, triggers)
}

/// Binds party snapshots during scene construction in [`Last`] after actor registration.
pub(crate) fn spawn(
    In(mut prepared): In<PreparedParty>,
    mut commands: Commands,
    actors: Query<(Entity, &ActorIdentity)>,
) {
    for (slot, initial) in prepared.members.drain(..) {
        let entity = actors
            .iter()
            .find_map(|(entity, identity)| match &identity.source {
                ActorSource::Party {
                    slot: actor_slot,
                    character,
                } if actor_slot == &slot && character == &initial.identity => Some(entity),
                _ => None,
            });
        if let Some(entity) = entity {
            match combat(&slot, &initial) {
                Ok((combat, rewards, limit, cover)) => {
                    let (support, enemy_skills, triggers) = loadout(&initial);
                    if let Some(enemy_skills) = enemy_skills {
                        commands.entity(entity).insert(enemy_skills);
                    }
                    commands.entity(entity).insert((
                        combat,
                        rewards,
                        limit,
                        cover,
                        support,
                        triggers,
                        PartyMember { initial },
                    ));
                }
                Err(error) => warn!("Party slot {} construction failed: {error:#}", slot.index()),
            }
        } else {
            warn!("Prepared party slot {} has no actor", slot.index());
        }
    }
}
