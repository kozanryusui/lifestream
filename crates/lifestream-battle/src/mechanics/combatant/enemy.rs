//! Installs enemy combat definitions on registered formation actors.
//!
//! Catalog preparation supplies slot-bound combat values. Construction consumes
//! them after model registration; teardown releases definitions with the actor.
//! The formation transition installs the enemies of a following formation in
//! the running scene.

use super::{state::CombatBundle, ActorIdentity, ActorSource};
use crate::{
    actor::{pose::ScriptIdle, program::ChildStreams},
    catalog::FormationId,
    checks::EnemyItemRemovals,
    outcome::reward::EnemyRewards,
    square::ArenaFormations,
    wave::NextFormation,
};

use bevy::prelude::*;
use lifestream_formats::common::text::Character;
use lifestream_state::rules::reward::RewardItem;
use lifestream_state::EquipmentId;
use log::{debug, warn};
use std::mem::take;

/// Holds enemy components awaiting accepted formation construction.
pub(crate) struct PreparedEnemies {
    /// Occupied formation slots in ascending source order.
    pub members: Vec<EnemySetup>,
    /// Formation that follows a victory over these enemies; absent for raw `0xffff`.
    pub next: Option<FormationId>,
    /// Formations that can follow a Battle Square round, without raw `0xffff` entries.
    pub arena: Vec<FormationId>,
}

/// Supplies combat values for an occupied formation slot.
pub(crate) struct EnemySetup {
    /// Physical formation slot from zero through five.
    pub slot: u8,
    /// Raw enemy identifier supplied by the scene collection.
    pub enemy: u16,
    /// Definition group from zero through two, selecting enemy AI.
    pub group: u8,
    /// Scene-defined encoded name transferred to the actor at construction.
    pub name: Vec<Character>,
    /// HP range of the enemy scripts; absent when they see the live HP.
    pub script_hp: Option<ScriptHp>,
    /// Starting live combat values owned by the eventual actor.
    pub combat: CombatBundle,
    /// Live reward values and definition-owned drops transferred to the enemy actor.
    pub rewards: EnemyRewards,
}

/// Retains the enemy definition identity used by AI selection.
#[derive(Component)]
pub(crate) struct EnemyMember {
    /// Raw enemy identifier supplied by the scene collection.
    pub enemy: u16,
    /// Definition group from zero through two, selecting enemy AI.
    pub group: u8,
    /// Duplicate ordinal in formation-slot order, counting preceding equal enemy IDs.
    pub ordinal: u8,
    /// Scene-defined encoded name retained through actor presentation changes.
    pub name: Vec<Character>,
}

/// Converts between the live HP of a scaled enemy and the HP its scripts see.
///
/// The scripts keep the HP range of the scene data, so their fixed HP amounts
/// mean the same share of the HP at every scaling.
#[derive(Component, Debug, Clone, Copy)]
pub(crate) struct ScriptHp {
    /// Maximum HP of the scene data.
    pub scene: u32,
    /// Maximum HP after scaling.
    pub scaled: u32,
}

impl ScriptHp {
    /// Returns the HP that scripts see for the live amount `hp`.
    ///
    /// This is the least amount that [`ScriptHp::live_hp`] converts to `hp` or
    /// more, so an amount at a script limit stays within the limit after the save.
    pub(crate) fn script_hp(&self, hp: u32) -> u32 {
        let Some(below) = hp.checked_sub(1) else {
            return 0;
        };
        let script = u64::from(below) * u64::from(self.scene) / u64::from(self.scaled.max(1)) + 1;
        u32::try_from(script).unwrap_or(u32::MAX)
    }

    /// Returns the live amount for the HP `hp` that a script wrote, rounded up.
    pub(crate) fn live_hp(&self, hp: u32) -> u32 {
        let live = (u64::from(hp) * u64::from(self.scaled)).div_ceil(u64::from(self.scene.max(1)));
        u32::try_from(live).unwrap_or(u32::MAX)
    }
}

/// Installs enemy combat components during scene construction in [`Last`] after actor registration.
///
/// The scene root `root` receives [`NextFormation`] when the formation has a follower
/// and [`ArenaFormations`] when it names Battle Square followers.
pub(crate) fn spawn(
    In((root, mut prepared)): In<(Entity, PreparedEnemies)>,
    mut commands: Commands,
    actors: Query<(Entity, &ActorIdentity)>,
    removals: Res<EnemyItemRemovals>,
) {
    if let Some(next) = prepared.next.take() {
        commands.entity(root).insert(NextFormation { id: next });
    }
    if !prepared.arena.is_empty() {
        commands.entity(root).insert(ArenaFormations {
            ids: take(&mut prepared.arena),
        });
    }
    let sources: Vec<_> = actors
        .iter()
        .map(|(entity, identity)| (entity, identity.source.clone()))
        .collect();
    install(
        &mut commands,
        prepared.members.drain(..),
        &sources,
        &removals,
    );
}

/// Inserts enemy combat components on the actors whose source matches each setup.
///
/// Action flag `0x04` also inserts [`ChildStreams`].
/// `actors` lists candidate placements with their formation sources. A setup
/// without a matching actor logs a warning. Rewards in `removals` leave the
/// drop and steal slots and the Morph reward first.
pub(crate) fn install(
    commands: &mut Commands,
    setups: impl Iterator<Item = EnemySetup>,
    actors: &[(Entity, ActorSource)],
    removals: &EnemyItemRemovals,
) {
    let mut preceding = Vec::new();
    for setup in setups {
        let ordinal = preceding
            .iter()
            .filter(|enemy| **enemy == setup.enemy)
            .count() as u8;
        preceding.push(setup.enemy);
        let entity = actors.iter().find_map(|(entity, source)| match source {
            ActorSource::Enemy { slot, enemy } if *slot == setup.slot && *enemy == setup.enemy => {
                Some(*entity)
            }
            _ => None,
        });
        if let Some(entity) = entity {
            let mut rewards = setup.rewards;
            let slots = rewards.drops.len() + rewards.steals.len();
            let removed = |item: &RewardItem| {
                removals.items.contains(item)
                    || (removals.equipment
                        && matches!(item, RewardItem::Item(id)
                            if EquipmentId::from_inventory_item(id).is_some()))
            };
            rewards.drops.retain(|drop| !removed(&drop.item));
            rewards.steals.retain(|steal| !removed(&steal.item));
            rewards.morph = rewards.morph.filter(|item| !removed(item));
            if rewards.drops.len() + rewards.steals.len() != slots {
                debug!(
                    "Enemy {} loses the reward slots of removed items",
                    setup.enemy
                );
            }
            if setup.combat.flags.hosts_child_streams {
                commands.entity(entity).insert(ChildStreams);
            }
            if let Some(script_hp) = setup.script_hp {
                commands.entity(entity).insert(script_hp);
            }
            commands.entity(entity).insert((
                setup.combat,
                rewards,
                EnemyMember {
                    enemy: setup.enemy,
                    group: setup.group,
                    ordinal,
                    name: setup.name,
                },
                ScriptIdle::default(),
            ));
        } else {
            warn!("Prepared enemy slot {} has no actor", setup.slot);
        }
    }
}
