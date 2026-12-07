//! Effective ability costs, targeting, and linked support live here.
//!
//! Character resolution combines every equipped source of an ability. Menu
//! queries read these values without consuming battle support-use counters.

use super::EquippedMateria;
use crate::catalog::{
    is_magic_spell, AbilityTarget, CharacterMateriaEffect, ItemCatalog, MateriaLevelEffect,
    MateriaSupportEffect,
};

use lifestream_formats::MateriaAbility;
use std::mem::discriminant;

/// Holds a learned action's effective cost and equipped support contributions.
#[derive(Debug, Clone)]
pub struct CharacterAbility {
    /// Catalog identity granted by equipped materia.
    pub id: MateriaAbility,
    /// MP points charged per use after linked MP Turbo, capped at 255.
    pub mp_cost: u16,
    /// Kernel target policy retained for menu and battle consumers.
    pub target: AbilityTarget,
    /// Equipped All use count; menu use does not decrement it.
    pub all_uses: u8,
    /// Combined MP Turbo level, capped at five.
    pub turbo_level: u16,
    /// Combined Quadra Magic battle-use count after ability restrictions.
    pub quadra_uses: u8,
    /// Summon battle-use count: the levels of every materia granting the summon, or
    /// [`UNLIMITED_USES`] with Master Summon. Zero for other abilities.
    pub summon_uses: u8,
    /// Latest learned effect from each linked support materia.
    pub support: Vec<MateriaSupportEffect>,
}

/// Marks an ability use count that battle consumption never decrements.
pub const UNLIMITED_USES: u8 = 0xff;

/// Resolves effective abilities from both equipment rows without changing memory.
pub(super) fn resolve(
    ids: Vec<MateriaAbility>,
    rows: [&[Option<EquippedMateria>; 8]; 2],
    catalog: &ItemCatalog,
) -> Vec<CharacterAbility> {
    let mut abilities = Vec::new();
    for id in ids {
        let Some(definition) = catalog.materia_ability(&id) else {
            continue;
        };
        let mut result = CharacterAbility {
            id,
            mp_cost: definition.mp_cost,
            target: definition.target,
            all_uses: 0,
            turbo_level: 0,
            quadra_uses: 0,
            summon_uses: 0,
            support: Vec::new(),
        };
        let mut turbo = 0_u16;
        if matches!(&result.id, MateriaAbility::Magic(id) if is_magic_spell(id)) {
            for materia in rows.iter().flat_map(|row| row.iter().flatten()) {
                if let Some(uses) = materia
                    .effects
                    .iter()
                    .rev()
                    .find_map(|effect| match effect {
                        MateriaLevelEffect::Character(CharacterMateriaEffect::MegaAll(_)) => {
                            Some(materia.level.min(5) as u8)
                        }
                        _ => None,
                    })
                {
                    result.all_uses = result.all_uses.saturating_add(uses);
                }
            }
        }
        for row in rows {
            for materia in row.iter().flatten() {
                let grants = materia.effects.iter().any(|effect| match effect {
                    MateriaLevelEffect::Ability(ability) => ability == &result.id,
                    MateriaLevelEffect::Character(CharacterMateriaEffect::MasterMagic) => {
                        matches!(&result.id, MateriaAbility::Magic(id) if is_magic_spell(id))
                    }
                    MateriaLevelEffect::Character(CharacterMateriaEffect::MasterSummon) => {
                        matches!(result.id, MateriaAbility::Summon(_))
                    }
                    _ => false,
                });
                if !grants {
                    continue;
                }
                if matches!(result.id, MateriaAbility::Summon(_)) {
                    // Master Summon latches unlimited uses; other summon materia add their levels below it.
                    result.summon_uses = if result.summon_uses == UNLIMITED_USES
                        || materia.effects.iter().any(|effect| {
                            matches!(
                                effect,
                                MateriaLevelEffect::Character(CharacterMateriaEffect::MasterSummon)
                            )
                        }) {
                        UNLIMITED_USES
                    } else {
                        result
                            .summon_uses
                            .saturating_add(materia.level.min(5) as u8)
                            .min(UNLIMITED_USES - 1)
                    };
                }
                // Every support materia of the group applies.
                let linked_materia = materia
                    .linked_sockets
                    .iter()
                    .filter_map(|slot| row.get(slot.index()))
                    .flatten();
                for linked in linked_materia {
                    let Some(effect) =
                        linked.effects.iter().rev().find_map(|effect| match effect {
                            MateriaLevelEffect::Support(effect) => Some(effect),
                            _ => None,
                        })
                    else {
                        continue;
                    };
                    // Only commands of kernel type 6 materia take linked support, and
                    // never All, MP Turbo or Quadra Magic. 2x-Cut with MP Absorb absorbs nothing.
                    if matches!(result.id, MateriaAbility::Command(_))
                        && (!materia.commands_accept_support
                            || matches!(
                                effect,
                                MateriaSupportEffect::All(_)
                                    | MateriaSupportEffect::MpTurbo(_)
                                    | MateriaSupportEffect::QuadraMagic(_)
                            ))
                    {
                        continue;
                    }
                    match effect {
                        MateriaSupportEffect::QuadraMagic(_) => {
                            result.quadra_uses =
                                result.quadra_uses.saturating_add(linked.level.min(5) as u8)
                        }
                        MateriaSupportEffect::All(_) if matches!(&result.id, MateriaAbility::Magic(id) if is_magic_spell(id)) => {
                            result.all_uses =
                                result.all_uses.saturating_add(linked.level.min(5) as u8)
                        }
                        MateriaSupportEffect::MpTurbo(_) => {
                            turbo = turbo.saturating_add(linked.level.min(5) as u16).min(5)
                        }
                        _ => {}
                    }
                    result.support.push(effect.clone());
                }
            }
        }
        if matches!(&result.id, MateriaAbility::Magic(id) if id.raw() == 0x19)
            || matches!(&result.id, MateriaAbility::Summon(id) if id.raw() == 0x0f)
        {
            result.quadra_uses = 0;
        }
        if turbo > 0 {
            result.turbo_level = turbo;
            // MP Turbo adds 1 after integer division, even for an exact multiple.
            result.mp_cost =
                (u32::from(result.mp_cost) * (10 + u32::from(turbo)) / 10 + 1).min(255) as u16;
        }
        abilities.push(result);
    }
    abilities
}

/// Returns the support that support materia paired with Master Command give every command.
///
/// The original adds HP Absorb, MP Absorb, Steal as Well and Added Cut to every
/// row of the command list (`005cc9bd`); other support kinds do nothing there.
pub(super) fn command_support(
    rows: [&[Option<EquippedMateria>; 8]; 2],
) -> Vec<MateriaSupportEffect> {
    let mut support = Vec::new();
    for row in rows {
        for materia in row.iter().flatten() {
            let master = materia.effects.iter().any(|effect| {
                matches!(
                    effect,
                    MateriaLevelEffect::Character(CharacterMateriaEffect::MasterCommand)
                )
            });
            if !master {
                continue;
            }
            let linked_materia = materia
                .linked_sockets
                .iter()
                .filter_map(|slot| row.get(slot.index()))
                .flatten();
            for linked in linked_materia {
                let effect = linked.effects.iter().rev().find_map(|effect| match effect {
                    MateriaLevelEffect::Support(
                        effect @ (MateriaSupportEffect::HpAbsorb
                        | MateriaSupportEffect::MpAbsorb
                        | MateriaSupportEffect::StealAsWell
                        | MateriaSupportEffect::AddedCut),
                    ) => Some(effect),
                    _ => None,
                });
                if let Some(effect) = effect {
                    if !support
                        .iter()
                        .any(|known| discriminant(known) == discriminant(effect))
                    {
                        support.push(effect.clone());
                    }
                }
            }
        }
    }
    support
}
