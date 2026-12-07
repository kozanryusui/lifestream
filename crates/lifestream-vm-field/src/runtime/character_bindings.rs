//! Character binding storage for `PC` field opcodes.

use crate::entity::EntityIndex;
use crate::opcode::CharacterId;

use std::collections::HashMap;

/// Stores the entity currently bound to each playable character.
#[derive(Debug, Default)]
pub struct CharacterBindings {
    bindings: HashMap<CharacterId, EntityIndex>,
}

impl CharacterBindings {
    /// Builds an empty character binding map.
    pub fn new() -> Self {
        Self::default()
    }

    /// Rebinds a character to the given entity.
    pub fn bind(&mut self, character: CharacterId, entity: EntityIndex) {
        self.bindings
            .retain(|_mapped_character, mapped_entity| *mapped_entity != entity);
        self.bindings.insert(character, entity);
    }

    /// Returns the entity currently bound to the given character, if any.
    pub fn lookup(&self, character: &CharacterId) -> Option<&EntityIndex> {
        self.bindings.get(character)
    }
}
