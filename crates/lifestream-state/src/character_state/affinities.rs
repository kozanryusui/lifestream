//! Equipment and linked-materia affinity resolution lives here.

use crate::catalog::{EquipmentDefinition, ItemCatalog, MateriaLevelEffect, MateriaSupportEffect};
use lifestream_formats::{
    kernel::kernel1::init::CharacterRecord, kernel::kernel1::types::ReductionType, Element,
    ElementalDefense, EquipmentEffects, MateriaCategory, MateriaInstance,
};

/// Combines equipment effects and every ordered pair of materia in a linked group.
pub(super) fn resolve(
    record: &CharacterRecord,
    catalog: &ItemCatalog,
    equipment: &[&EquipmentDefinition],
) -> EquipmentEffects {
    let mut result = EquipmentEffects::default();
    for item in equipment {
        result
            .attack_elements
            .extend(item.effects.attack_elements.iter().cloned());
        result
            .inflicted_statuses
            .extend(item.effects.inflicted_statuses.iter().cloned());
        result
            .elemental_defenses
            .extend(item.effects.elemental_defenses.iter().cloned());
        result
            .status_immunities
            .extend(item.effects.status_immunities.iter().cloned());
        result
            .special_effects
            .extend(item.effects.special_effects.iter().cloned());
    }
    for (index, materia) in [&record.materia_weapon, &record.materia_armor]
        .into_iter()
        .enumerate()
    {
        let Some(groups) = equipment.get(index).map(|item| &item.materia_groups) else {
            continue;
        };
        for group in groups {
            let members: Vec<&MateriaInstance> = group
                .iter()
                .filter_map(|position| materia.get(*position))
                .flatten()
                .collect();
            // Each support materia applies to every other materia of the group.
            let pairs = members.iter().enumerate().flat_map(|(first, support)| {
                members
                    .iter()
                    .enumerate()
                    .filter(move |(second, _)| *second != first)
                    .map(move |(_, linked)| (*support, *linked))
            });
            for (support, linked) in pairs {
                let (Some(definition), Some(linked_definition)) =
                    (catalog.materia(support.id()), catalog.materia(linked.id()))
                else {
                    continue;
                };
                if linked_definition.category == MateriaCategory::Support {
                    continue;
                }
                let effect = definition
                    .learned_effects(support)
                    .filter_map(|effect| match effect {
                        MateriaLevelEffect::Support(value) => Some(value),
                        _ => None,
                    })
                    .last();
                match effect {
                    Some(MateriaSupportEffect::Elemental(reduction))
                        if linked_definition.element != Element::None =>
                    {
                        let elements = vec![linked_definition.element];
                        if index == 0 {
                            result.attack_elements.extend(elements);
                        } else {
                            match reduction {
                                ReductionType::Halve => result
                                    .elemental_defenses
                                    .push(ElementalDefense::Halve { elements }),
                                ReductionType::Nullify => result
                                    .elemental_defenses
                                    .push(ElementalDefense::Nullify { elements }),
                                ReductionType::Absorb => result
                                    .elemental_defenses
                                    .push(ElementalDefense::Absorb { elements }),
                                ReductionType::Normal => {}
                            }
                        }
                    }
                    Some(MateriaSupportEffect::AddedEffect) => {
                        if index == 0 {
                            result
                                .inflicted_statuses
                                .extend(linked_definition.statuses.iter().cloned());
                        } else {
                            result
                                .status_immunities
                                .extend(linked_definition.statuses.iter().cloned());
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    result
}
