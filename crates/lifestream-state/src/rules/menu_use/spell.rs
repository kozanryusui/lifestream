//! Spell eligibility resolves borrowed ability data from a character snapshot.
//!
//! Availability and execution use the same eligibility rules. Callers validate
//! active-party membership and supply a current snapshot when committing effects.

use super::{MenuUseFailure, MenuUseTargets};
use crate::catalog::{ItemCatalog, MenuRecovery};
use crate::character_state::{CharacterAbility, CharacterState};
use lifestream_formats::MateriaAbility;

/// Borrows the learned ability and catalog effect accepted for menu use.
pub(super) struct AvailableSpell<'a> {
    /// Learned ability from the caller's character snapshot, including MP cost.
    pub(super) ability: &'a CharacterAbility,
    /// Catalog-owned menu recovery policy.
    pub(super) effect: &'a MenuRecovery,
    /// Permitted recipient selection, independent of MP affordability.
    pub(super) targets: MenuUseTargets,
}

/// Checks a living character's learned spell without resolving another snapshot.
pub(super) fn resolve<'a>(
    character: &'a CharacterState,
    catalog: &'a ItemCatalog,
    ability: &MateriaAbility,
) -> Result<AvailableSpell<'a>, MenuUseFailure> {
    if character.hp_current == 0 {
        return Err(MenuUseFailure::Unavailable);
    }
    let ability = character
        .abilities
        .iter()
        .find(|entry| &entry.id == ability)
        .ok_or(MenuUseFailure::Unavailable)?;
    let effect = catalog
        .materia_ability(&ability.id)
        .and_then(|definition| definition.menu_effect.as_ref())
        .ok_or(MenuUseFailure::Unavailable)?;
    let targets = if ability.all_uses > 0
        && ability.target.select_row
        && ability.target.can_toggle_single_multi
        && !matches!(effect, MenuRecovery::FullCure)
    {
        MenuUseTargets::CharacterOrParty
    } else {
        MenuUseTargets::Character
    };
    Ok(AvailableSpell {
        ability,
        effect,
        targets,
    })
}
