//! Prepares battle AI programs and scene action definitions before scene entry.
//!
//! Formation loading selects immutable program arenas and actor action bindings.
//! Construction transfers them to the accepted scene. Live combat state remains
//! on actor entities.

use crate::catalog::{BattleCatalog, FormationId};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::battle::{action::ActionDefinition, AiArenaLayout, AiScriptArena};
use lifestream_formats::common::text::Character;
use lifestream_formats::BattleLayout;
use lifestream_vm_battle::BattleProgram;
use std::{array, sync::Arc};

/// Retains immutable program arenas for the accepted battle.
#[derive(Component, Clone)]
pub(crate) struct AiPrograms {
    /// Kernel party programs selected through the session's party aliases.
    pub party: Arc<BattleProgram>,
    /// Collection enemy programs selected by each actor's definition group.
    pub enemy: Arc<BattleProgram>,
    /// Collection formation programs selected by the active formation slot.
    pub formation: Arc<BattleProgram>,
}

/// Retains a scene attack's mechanics and logical identity.
#[derive(Clone)]
pub(crate) struct SceneAction {
    /// Original zero-through-thirty-one table slot exposed as the command argument.
    pub slot: u8,
    /// Actual attack identity supplied by the collection.
    pub id: u16,
    /// Collection-owned encoded attack name retained for action-label display.
    pub name: Vec<Character>,
    /// Definition choices projected during formation preparation.
    pub definition: ActionDefinition,
}

/// Retains the actor stream and camera override for an enemy attack.
#[derive(Clone, Copy)]
pub(crate) struct EnemyActionBinding {
    /// Actual attack identity supplied by the enemy definition.
    pub attack: u16,
    /// Actor stream slot supplied by the enemy action table.
    pub animation: u8,
    /// Camera override identity; absence retains the attack's camera choices.
    pub camera: Option<u16>,
}

/// Supplies enemy selection behavior while statuses restrict ordinary scripts.
#[derive(Clone, Copy)]
pub(crate) struct EnemyTurnPolicy {
    /// First attack available through [`lifestream_formats::StatusEffect::Manipulate`], used for forced turns.
    ///
    /// Identity 0xffff has no definition.
    pub default_attack: u16,
    /// Definition flag permitting main-script selection during [`lifestream_formats::StatusEffect::Silence`].
    pub select_while_silenced: bool,
    /// Attack identities a Manipulate controller can choose, in definition order; 0xffff marks an empty entry.
    pub manipulated: [u16; 3],
}

/// Retains scene mechanics and enemy choreography bindings for command preparation.
#[derive(Component, Clone)]
pub(crate) struct SceneActions {
    /// Occupied attack entries in source order; first matching identity wins.
    pub attacks: Vec<SceneAction>,
    /// Enemy-definition groups containing occupied action bindings in source order.
    pub enemies: [Vec<EnemyActionBinding>; 3],
    /// Definition-group policies retained throughout automatic turn selection.
    pub turn_policies: [EnemyTurnPolicy; 3],
}

/// Owns formation AI inputs until accepted scene construction.
pub(crate) struct PreparedAi {
    /// Programs compiled before ownership changes.
    pub programs: AiPrograms,
    /// Scene definitions and choreography bindings.
    pub actions: SceneActions,
    /// Formation identity supplying the formation script group.
    pub formation: FormationId,
    /// Raw formation layout supplied to script initialization.
    pub layout: BattleLayout,
}

/// Compiles the collection programs of the requested formation before scene acceptance.
///
/// The party programs come from the [`BattleCatalog`]. `layout` is the formation layout after
/// the preemptive request, which the formation-type AI global reports.
pub(crate) fn prepare(
    battle: &BattleCatalog,
    id: &FormationId,
    layout: &BattleLayout,
) -> Result<PreparedAi> {
    let collection = battle
        .scene
        .battle_collections
        .get(usize::from(id.value / 4))
        .context("AI formation collection is absent")?;
    let enemy = BattleProgram::compile(AiScriptArena::from_parts(
        &collection.enemy_script_offsets,
        &collection.enemy_script_data,
        &AiArenaLayout::Enemy,
    )?)?;
    let formation = BattleProgram::compile(AiScriptArena::from_parts(
        &collection.formation_script_offsets,
        &collection.formation_script_data,
        &AiArenaLayout::Formation,
    )?)?;
    let attacks = collection
        .attack_id
        .iter()
        .zip(&collection.attack_data)
        .enumerate()
        .filter_map(|(slot, (id, attack))| id.map(|id| (slot, id, attack)))
        .map(|(slot, id, attack)| {
            Ok(SceneAction {
                slot: slot as u8,
                id,
                name: collection
                    .attack_names
                    .get(slot)
                    .context("scene attack name is absent")?
                    .text
                    .clone(),
                definition: attack.action_definition(),
            })
        })
        .collect::<Result<_>>()?;
    let enemies = array::from_fn(|group| {
        let Some(enemy) = collection.enemy_data.get(group) else {
            return Vec::new();
        };
        enemy
            .attack_ids
            .iter()
            .zip(&enemy.action_animation_ids)
            .zip(&enemy.attack_camera_ids)
            .filter_map(|((attack, animation), camera)| {
                attack.map(|attack| EnemyActionBinding {
                    attack,
                    animation: *animation,
                    camera: *camera,
                })
            })
            .collect()
    });
    Ok(PreparedAi {
        programs: AiPrograms {
            party: battle.party_ai.clone(),
            enemy: Arc::new(enemy),
            formation: Arc::new(formation),
        },
        actions: SceneActions {
            attacks,
            enemies,
            turn_policies: collection.enemy_data.each_ref().map(|enemy| {
                let [default_attack, ..] = &enemy.attack_ids_manipulated;
                EnemyTurnPolicy {
                    default_attack: *default_attack,
                    select_while_silenced: enemy.selects_while_silenced,
                    manipulated: enemy.attack_ids_manipulated,
                }
            }),
        },
        formation: *id,
        layout: *layout,
    })
}
