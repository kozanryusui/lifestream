//! Immutable script metadata for a field entity.

use crate::script::{ParsedArena, ScriptIndex};

use anyhow::{anyhow, Result};
use lifestream_formats::fld::ENTITY_SCRIPT_COUNT;
use std::sync::Arc;

/// Immutable script metadata for an entity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct EntityDefinition {
    /// Source diagnostic name shared with field-owned entity tokens.
    name: Arc<str>,
    entrypoints: [usize; ENTITY_SCRIPT_COUNT],
    pub(super) init_entrypoint: usize,
    pub(super) main_entrypoint: usize,
}

impl EntityDefinition {
    /// Builds an immutable entity definition and validates script slot `0`.
    pub(super) fn new(
        name: String,
        entrypoints: [usize; ENTITY_SCRIPT_COUNT],
        arena: &ParsedArena,
    ) -> Result<Self> {
        let (init_entrypoint, main_entrypoint) = arena
            .split_script_zero_entrypoints(&entrypoints)
            .map_err(|error| anyhow!("entity {}: {}", name, error))?;

        Ok(Self {
            name: Arc::from(name),
            entrypoints,
            init_entrypoint,
            main_entrypoint,
        })
    }

    /// Returns the entity name stored in the field data.
    pub(super) fn name(&self) -> &Arc<str> {
        &self.name
    }

    /// Returns the opcode index entrypoint for a script slot.
    pub(super) fn entrypoint(&self, script_slot: ScriptIndex) -> usize {
        self.entrypoints[script_slot.as_index()]
    }
}
