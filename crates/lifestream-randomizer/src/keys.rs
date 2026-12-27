//! Locks the world map entrances and field exits of the items that the player lacks.
//!
//! With `keys` on, each area key of the definition locks its world map
//! entrances in [`WorldEntranceLocks`] and its field exits in
//! [`FieldExitLocks`] until the player owns the key. The field exits that an
//! item lists in its gateways, such as the way into the Sleeping Forest for
//! the Lunar Harp, stay locked until the player owns the item, also with
//! `keys` off. The world map or the field then refuses the way and shows the
//! lock text, which names the item, such as "Locked. The Mythril Mine Key
//! opens it.". While the Huge Materia condition of the goal is unmet
//! (goal query 2), [`WorldCraterBarrier`] keeps the Highwind away from the
//! Northern Crater, and the chocobo entrance (destination 35) is locked.
//! Without a session nothing is locked.

use crate::goal::{owned_items, HUGE_MATERIA_MET_QUERY};
use crate::session::RandomizerSession;
use crate::RandomizerDefinition;

use bevy::prelude::{DetectChangesMut, Res, ResMut};
use lifestream_app::game::GameMemory;
use lifestream_field::triggers::exit::FieldExitLocks;
use lifestream_field::vm::FieldScriptAnswers;
use lifestream_randomizer_logic::definition::Effect;
use lifestream_worldmap::{WorldCraterBarrier, WorldEntranceLocks};
use std::collections::BTreeMap;

/// World map destination of the chocobo entrance into the Northern Cave.
const CRATER_CHOCOBO_DESTINATION: u8 = 35;

/// Refusal text of the crater barrier.
const BARRIER_TEXT: &str = "The barrier holds. The Huge Materia break it.";

/// Writes the entrance and exit locks of the items that the player does not own, and the crater barrier.
///
/// Runs every frame; the world map reads the locks before its next script
/// pass, so a received key opens its entrances at once.
pub(crate) fn sync_entrance_locks(
    session: Option<Res<RandomizerSession>>,
    definition: Res<RandomizerDefinition>,
    memory: Res<GameMemory>,
    answers: Res<FieldScriptAnswers>,
    locks: Option<ResMut<WorldEntranceLocks>>,
    exit_locks: Option<ResMut<FieldExitLocks>>,
    barrier: Option<ResMut<WorldCraterBarrier>>,
) {
    let mut locked = BTreeMap::new();
    let mut locked_exits = BTreeMap::new();
    let mut barrier_text = None;
    if let Some(session) = session {
        if answers.0 .0.get(&HUGE_MATERIA_MET_QUERY) == Some(&0) {
            locked.insert(CRATER_CHOCOBO_DESTINATION, BARRIER_TEXT.to_owned());
            barrier_text = Some(BARRIER_TEXT.to_owned());
        }
        // Key items count by their bits in the game memory.
        let owned = owned_items(&definition.0, &session, &memory.memory);
        for item in &definition.0.items {
            if owned.contains_key(item.key.as_str()) {
                continue;
            }
            let text = format!("Locked. The {} opens it.", item.name);
            for gateway in &item.gateways {
                locked_exits.insert((gateway.field.clone(), gateway.exit), text.clone());
            }
            let Effect::Key(key) = &item.effect else {
                continue;
            };
            for entrance in &key.entrances {
                locked.insert(*entrance, text.clone());
            }
            for gateway in &key.gateways {
                locked_exits.insert((gateway.field.clone(), gateway.exit), text.clone());
            }
        }
    }
    if let Some(mut locks) = locks {
        locks.set_if_neq(WorldEntranceLocks { locked });
    }
    if let Some(mut barrier) = barrier {
        barrier.set_if_neq(WorldCraterBarrier { text: barrier_text });
    }
    if let Some(mut exit_locks) = exit_locks {
        exit_locks.set_if_neq(FieldExitLocks {
            locked: locked_exits,
        });
    }
}
