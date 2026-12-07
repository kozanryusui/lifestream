//! Gives the Shinra Building key cards of the progressive Shinra Keycard item.
//!
//! The doors and elevator stops above the 59th floor read the access level
//! (`Bank1U8[224]`), not the key card key items. Each owned copy of the
//! Shinra Keycard item gives the next key card of the original order and
//! raises the access level to the floor it opens. [`sync_keycards`] writes
//! both once the session changes; it never lowers the access level.
//!
//! | Copies | Key card | Key item | Access level | Opens |
//! | --- | --- | --- | --- | --- |
//! | 1 | Keycard 60 | 30 | 60 | 60th floor |
//! | 2 | Keycard 62 | 31 | 62 | 61st and 62nd floors |
//! | 3 | Keycard 65 | 32 | 65 | 63rd to 65th floors |
//! | 4 | Keycard 66 | 33 | 67 | 66th and 67th floors |
//! | 5 | Keycard 68 | 34 | 69 | 68th and 69th floors and the roof |
//!
//! No original key card gives the levels 67 and 69: the story opens those
//! floors. The fourth and fifth card give them here, so the floors open in
//! the order of the cards.

use crate::goal::owned_items;
use crate::session::RandomizerSession;
use crate::RandomizerDefinition;

use bevy::prelude::{DetectChanges, Local, Res, ResMut};
use lifestream_app::game::GameMemory;
use lifestream_formats::KeyItemId;
use lifestream_state::BankId;
use log::error;

/// Item key of the progressive Shinra Keycard.
const KEYCARD: &str = "shinra_keycard";

/// Address of the access level in bank 1.
const ACCESS_LEVEL: u8 = 224;

/// Key item bit and access level of each key card, in the order of the copies.
const KEYCARDS: [(u8, u8); 5] = [(30, 60), (31, 62), (32, 65), (33, 67), (34, 69)];

/// Writes the key cards and the access level of the owned Shinra Keycards.
///
/// Runs every frame and acts on the first frame of a session and whenever
/// the session changes, such as when a Shinra Keycard arrives.
pub(crate) fn sync_keycards(
    session: Option<Res<RandomizerSession>>,
    definition: Res<RandomizerDefinition>,
    memory: Option<ResMut<GameMemory>>,
    mut checked: Local<bool>,
) {
    let (Some(session), Some(mut memory)) = (session, memory) else {
        *checked = false;
        return;
    };
    if *checked && !session.is_changed() {
        return;
    }
    *checked = true;
    let memory = &mut memory.memory;
    let owned = owned_items(&definition.0, &session, memory)
        .get(KEYCARD)
        .copied()
        .unwrap_or(0);
    let mut level = 0;
    for (bit, access) in KEYCARDS.iter().take(owned as usize) {
        match KeyItemId::new(*bit) {
            Some(key_item) => memory.set_key_item(&key_item, true),
            None => error!("Shinra Keycard key item {bit} is invalid"),
        }
        level = *access;
    }
    if memory.read_u8(&BankId::Bank1U8, ACCESS_LEVEL) < level {
        memory.write_u8(&BankId::Bank1U8, ACCESS_LEVEL, level);
    }
}
