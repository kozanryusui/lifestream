//! Materia Check ability projections live here.
//!
//! The projection is rebuilt from the selected character record and catalog
//! whenever input or rendering needs it.

use super::state::MateriaAbilityFamily;
use lifestream_app::resource::ItemCatalog;
use lifestream_state::character_state::CharacterState;

use lifestream_formats::{MateriaAbility, MateriaCategory};
use lifestream_state::{ActivePartySlot, FF7Memory};

/// Returns Check families granted by the selected character's equipped materia.
pub(super) fn families(
    memory: &FF7Memory,
    catalog: &ItemCatalog,
    party_slot: &ActivePartySlot,
) -> Vec<MateriaAbilityFamily> {
    let Ok(record) = CharacterState::party(memory, catalog, party_slot) else {
        return Vec::new();
    };
    let mut result = Vec::new();
    for instance in record
        .materia_weapon
        .iter()
        .chain(record.materia_armor.iter())
        .filter_map(Option::as_ref)
    {
        let Some(definition) = catalog.materia(instance.instance.id()) else {
            continue;
        };
        let family = match definition.category {
            MateriaCategory::Magic => Some(MateriaAbilityFamily::Magic),
            MateriaCategory::Summon => Some(MateriaAbilityFamily::Summon),
            MateriaCategory::Command => Some(MateriaAbilityFamily::Command),
            MateriaCategory::Independent | MateriaCategory::Support => None,
        };
        if let Some(family) = family {
            if !result.contains(&family) {
                result.push(family);
            }
        }
    }
    result
}

/// Returns learned typed abilities in a selected Check family.
pub(super) fn entries(
    memory: &FF7Memory,
    catalog: &ItemCatalog,
    party_slot: &ActivePartySlot,
    family: &MateriaAbilityFamily,
) -> Vec<MateriaAbility> {
    let Ok(character) = CharacterState::party(memory, catalog, party_slot) else {
        return Vec::new();
    };
    character
        .abilities
        .into_iter()
        .map(|ability| ability.id)
        .filter(|ability| {
            matches!(
                (family, ability),
                (MateriaAbilityFamily::Magic, MateriaAbility::Magic(_))
                    | (MateriaAbilityFamily::Summon, MateriaAbility::Summon(_))
                    | (MateriaAbilityFamily::Command, MateriaAbility::Command(_))
            )
        })
        .collect()
}
