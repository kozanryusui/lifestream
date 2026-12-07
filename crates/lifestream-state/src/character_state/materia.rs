//! Equipped materia progression and socket relationships live here.

use crate::catalog::{EquipmentDefinition, ItemCatalog, MateriaLevelEffect};

use crate::MateriaSocketIndex;
use anyhow::{Context, Result};
use lifestream_formats::MateriaInstance;
use std::array;

/// Holds an equipped materia's owned progress and learned effects.
#[derive(Debug, Clone)]
pub struct EquippedMateria {
    /// Persistent materia identity and AP or learned Enemy Skill flags.
    pub instance: MateriaInstance,
    /// Learned level count, starting at 1.
    pub level: usize,
    /// Learned effects in level order; level-dependent modifiers use the latest entry.
    pub effects: Vec<MateriaLevelEffect>,
    /// Other sockets of the linked group in the same equipment row, even
    /// when they are empty; empty for an unlinked socket.
    pub linked_sockets: Vec<MateriaSocketIndex>,
    /// Whether linked support materia apply to the commands this materia grants.
    pub commands_accept_support: bool,
}

/// Resolves occupied sockets and validates their catalog definitions.
pub(super) fn resolve_row(
    instances: &[Option<MateriaInstance>; 8],
    equipment: &EquipmentDefinition,
    catalog: &ItemCatalog,
) -> Result<[Option<EquippedMateria>; 8]> {
    let mut result = array::from_fn(|_| None);
    for (index, (instance, destination)) in instances.iter().zip(&mut result).enumerate() {
        let Some(instance) = instance else {
            continue;
        };
        let definition = catalog
            .materia(instance.id())
            .context("missing equipped materia")?;
        let linked_sockets = equipment
            .materia_groups
            .iter()
            .find(|group| group.contains(&index))
            .map(|group| {
                group
                    .iter()
                    .filter(|other| **other != index)
                    .filter_map(|other| MateriaSocketIndex::new(*other))
                    .collect()
            })
            .unwrap_or_default();
        *destination = Some(EquippedMateria {
            instance: instance.clone(),
            level: definition.learned_level(instance),
            effects: definition.learned_effects(instance).cloned().collect(),
            linked_sockets,
            commands_accept_support: definition.commands_accept_support,
        });
    }
    Ok(result)
}
