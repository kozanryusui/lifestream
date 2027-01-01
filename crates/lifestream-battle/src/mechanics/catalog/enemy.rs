//! Converts scene enemy definitions into actor-owned combat components.
//!
//! Preparation assigns AI lanes from physical formation slots. Scene records
//! remain inputs; runtime components retain statistics and defense categories.

use crate::actor::pose::{HurtAction, IdlePose};
use crate::combatant::{
    affinities::{Affinities, ResponseCategory},
    enemy::EnemySetup,
    state::{
        ActorFlags, AiActor, CombatBundle, CombatStats, ControlOwner, LiveVitals, TargetProperties,
        Vitals,
    },
    status::{StatusSet, StatusState},
};
use crate::outcome::reward::{DropChance, EnemyRewards, RewardItem, StealChance};

use anyhow::{Context, Result};
use lifestream_formats::{
    ElementModification, ElementRate, EnemyData, EnemyItemKind, FormationData, SceneItem,
};
use lifestream_formats::{ItemId, MateriaId};
use lifestream_vm_battle::actor::ActorSlot;
use std::num::NonZeroU8;

/// Constructs live enemy values from a definition and its formation slot.
pub(super) fn prepare(
    slot: u8,
    group: u8,
    formation: &FormationData,
    definition: &EnemyData,
) -> Result<EnemySetup> {
    let enemy = formation
        .enemy_id
        .context("enemy formation slot is empty")?;
    let mut affinities = Affinities::default();
    affinities.protection = StatusSet::from_effects(&definition.immunities);
    for (selector, rate) in definition
        .element_modifications
        .iter()
        .zip(&definition.element_rates)
    {
        let category = match rate {
            ElementRate::Death => ResponseCategory::Death,
            ElementRate::SureHit => ResponseCategory::SureHit,
            ElementRate::DoubleDamage => ResponseCategory::Double,
            ElementRate::Normal => ResponseCategory::Normal,
            ElementRate::HalfDamage => ResponseCategory::Half,
            ElementRate::NullifyDamage => ResponseCategory::Nullify,
            ElementRate::Absorb => ResponseCategory::Absorb,
            ElementRate::FullCure => ResponseCategory::Restore,
            ElementRate::None => continue,
        };
        match selector {
            ElementModification::Element { element } => {
                if let Some(elements) = affinities.elements.get_mut(category.index()) {
                    elements.insert(element);
                }
            }
            ElementModification::Status { status } => {
                if let Some(mask) = affinities.statuses.get_mut(category.index()) {
                    mask.insert(status);
                }
            }
        }
    }
    let mut flags = ActorFlags::default();
    flags.visible_at_start = formation.visible;
    flags.second_outer_group = formation.face_away;
    flags.hosts_child_streams = formation.display_eligible;
    flags.targetable = formation.targetable;
    flags.ai_controlled = formation.main_script_active;
    let mut drops = Vec::new();
    let mut steals = Vec::new();
    for slot in &definition.items {
        let item = reward_item(&slot.item)?;
        match &slot.kind {
            EnemyItemKind::Steal { rate } => steals.push(StealChance {
                item,
                rate: Some(*rate),
            }),
            EnemyItemKind::Drop { chance } => drops.push(DropChance {
                item,
                chance: NonZeroU8::new(*chance).context("enemy drop chance is zero")?,
            }),
        }
    }
    Ok(EnemySetup {
        slot,
        enemy,
        group,
        name: definition.name.text.clone(),
        script_stats: None,
        rewards: EnemyRewards {
            experience: definition.exp,
            gil: definition.gil,
            ap: definition.ap,
            drops,
            steals,
            morph_check: None,
            morph: definition.morph.as_ref().map(reward_item).transpose()?,
            drops_suppressed: false,
            stolen_item: None,
            stolen_gil: 0,
            kill_credited: false,
        },
        combat: CombatBundle {
            idle_pose: IdlePose::default(),
            hurt_action: HurtAction { selector: 1 },
            vitals: LiveVitals(Vitals {
                hp: definition.hp,
                hp_max: definition.hp,
                mp: definition.mp,
                mp_max: definition.mp,
            }),
            stats: CombatStats {
                level: definition.level,
                attack: u16::from(definition.strength),
                magic: u16::from(definition.magic),
                defense: u16::from(definition.defense_physical) * 2,
                magic_defense: u16::from(definition.defense_magic) * 2,
                dexterity: u16::from(definition.speed),
                luck: u16::from(definition.luck),
                evasion: u16::from(definition.evade),
                magic_evasion: 0,
            },
            modifiers: Default::default(),
            statuses: StatusState {
                current: StatusSet::default(),
                previous: StatusSet::default(),
                settled: StatusSet::default(),
                reflections: 3,
            },
            affinities,
            ai: AiActor {
                slot: ActorSlot::try_from(usize::from(slot) + 4)?,
            },
            control: ControlOwner::EnemyAi,
            flags,
            target: TargetProperties {
                row: formation.row,
                cover: formation.cover_categories,
                back_multiplier: definition.multiplier_back_damage,
            },
        },
    })
}

/// Converts a scene item into an inventory item or a materia.
fn reward_item(item: &SceneItem) -> Result<RewardItem> {
    match item {
        SceneItem::Item(id) => Ok(RewardItem::Item(
            ItemId::new(*id).context("enemy reward item exceeds the inventory domain")?,
        )),
        SceneItem::Materia(id) => {
            let id =
                u8::try_from(*id).context("enemy reward materia exceeds its numeric domain")?;
            Ok(RewardItem::Materia(MateriaId::new(id).context(
                "enemy reward materia exceeds the catalog domain",
            )?))
        }
    }
}
