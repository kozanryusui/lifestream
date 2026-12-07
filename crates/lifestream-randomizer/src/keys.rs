//! Locks the world map entrances and field exits of the items that the player lacks.
//!
//! With `keys` on, each area key of the definition locks its world map
//! entrances in [`WorldEntranceLocks`] and its field exits in
//! [`FieldExitLocks`] until the player owns the key. The field exits that an
//! item lists in its gateways, such as the way into the Sleeping Forest for
//! the Lunar Harp, stay locked until the player owns the item, also with
//! `keys` off. The world map or the field then refuses the way and shows the
//! lock text, which names the item, such as "Locked. The Mythril Mine Key
//! opens it.". The crater barrier locks both ways into the Northern Cave,
//! the Highwind landing (destination 59) and the chocobo entrance
//! (destination 35), while the Huge Materia condition of the goal is unmet
//! (goal query 2). Without a session nothing is locked.

use crate::goal::{owned_items, HUGE_MATERIA_MET_QUERY};
use crate::session::RandomizerSession;
use crate::RandomizerDefinition;

use bevy::prelude::{DetectChangesMut, Res, ResMut};
use lifestream_app::game::GameMemory;
use lifestream_field::triggers::exit::FieldExitLocks;
use lifestream_field::vm::FieldScriptAnswers;
use lifestream_randomizer_logic::definition::Effect;
use lifestream_worldmap::WorldEntranceLocks;
use std::collections::BTreeMap;

/// World map destinations into the Northern Cave: the chocobo entrance and
/// the Highwind landing.
const CRATER_DESTINATIONS: [u8; 2] = [35, 59];

/// Refusal text of the crater barrier.
const BARRIER_TEXT: &str = "The barrier holds. The Huge Materia break it.";

/// Writes the entrance and exit locks of the items that the player does not own.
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
) {
    let mut locked = BTreeMap::new();
    let mut locked_exits = BTreeMap::new();
    if let Some(session) = session {
        if answers.0 .0.get(&HUGE_MATERIA_MET_QUERY) == Some(&0) {
            for destination in CRATER_DESTINATIONS {
                locked.insert(destination, BARRIER_TEXT.to_owned());
            }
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
    if let Some(mut exit_locks) = exit_locks {
        exit_locks.set_if_neq(FieldExitLocks {
            locked: locked_exits,
        });
    }
}
