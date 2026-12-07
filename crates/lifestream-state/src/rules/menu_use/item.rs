//! Item menu transactions validate context and commit effects with their stack charge.

use super::{recovery::Recovery, MenuUseFailure, MenuUseOutcome, MenuUseTarget, MenuUseTargets};
use crate::catalog::{ItemCatalog, ItemMenuEffect};
use crate::character_state::CharacterState;

use crate::{CharacterItemEffect, CharacterRecovery, FF7Memory, ItemSlotIndex, RecoveryCost};
use lifestream_formats::{ItemId, ItemInventorySlot};
use std::num::NonZeroU16;

/// Validates the selected stack, field permissions, and explicit menu effect.
pub(super) fn availability(
    memory: &FF7Memory,
    catalog: &ItemCatalog,
    slot: &ItemSlotIndex,
    expected: &ItemId,
) -> Result<MenuUseTargets, MenuUseFailure> {
    if !matches!(memory.item_inventory_slot(slot), ItemInventorySlot::Occupied(stack)
        if stack.item_id == *expected && stack.quantity > 0)
    {
        return Err(MenuUseFailure::Unavailable);
    }
    let definition = catalog.item(expected).ok_or(MenuUseFailure::Unavailable)?;
    if !definition.usable_field {
        return Err(MenuUseFailure::Unavailable);
    }
    match definition
        .menu_effect
        .as_ref()
        .ok_or(MenuUseFailure::Unavailable)?
    {
        ItemMenuEffect::Tent if !memory.can_use_tent() => Err(MenuUseFailure::Unavailable),
        ItemMenuEffect::SaveCrystal if !memory.can_use_save_crystal() => {
            Err(MenuUseFailure::Unavailable)
        }
        ItemMenuEffect::SaveCrystal => Ok(MenuUseTargets::None),
        ItemMenuEffect::Tent | ItemMenuEffect::RestoreParty => Ok(MenuUseTargets::Party),
        _ => Ok(MenuUseTargets::Character),
    }
}

/// Executes a field item after revalidating its inventory identity and recipient policy.
pub(super) fn execute(
    memory: &mut FF7Memory,
    catalog: &ItemCatalog,
    slot: &ItemSlotIndex,
    expected: &ItemId,
    target: &MenuUseTarget,
) -> Result<MenuUseOutcome, MenuUseFailure> {
    let policy = availability(memory, catalog, slot, expected)?;
    let effect = catalog
        .item(expected)
        .and_then(|item| item.menu_effect.as_ref())
        .ok_or(MenuUseFailure::Unavailable)?;
    if policy == MenuUseTargets::None {
        if !matches!(target, MenuUseTarget::None) {
            return Err(MenuUseFailure::InvalidTarget);
        }
        return if memory.request_save_crystal(slot, expected) {
            Ok(MenuUseOutcome::CloseMenus)
        } else {
            Err(MenuUseFailure::Unavailable)
        };
    }
    let party = memory.party_members();
    let recipients = match target {
        MenuUseTarget::Character(id)
            if policy == MenuUseTargets::Character && party.contains(id) =>
        {
            vec![*id]
        }
        MenuUseTarget::ActiveParty if policy == MenuUseTargets::Party => party
            .into_iter()
            .filter(|id| memory.character_record(id).is_some())
            .collect(),
        _ => return Err(MenuUseFailure::InvalidTarget),
    };
    let mut updates = Vec::new();
    let mut benefited = false;
    let mut outcome = MenuUseOutcome::Applied;
    for id in recipients {
        if updates
            .iter()
            .any(|update: &CharacterRecovery| update.character == id)
        {
            continue;
        }
        let record = memory
            .character_snapshot(&id)
            .ok_or(MenuUseFailure::InvalidTarget)?;
        let state = CharacterState::resolve(id, record.clone(), catalog)
            .map_err(|_| MenuUseFailure::InvalidTarget)?;
        let recovery = match effect {
            ItemMenuEffect::Restore { hp, mp } => Some(Recovery::Restore { hp: *hp, mp: *mp }),
            ItemMenuEffect::RestoreParty | ItemMenuEffect::Tent => Some(Recovery::Restore {
                hp: 10000,
                mp: 10000,
            }),
            ItemMenuEffect::Revive => Some(Recovery::ReviveFraction(
                NonZeroU16::new(4).ok_or(MenuUseFailure::Unavailable)?,
            )),
            _ => None,
        };
        let (hp, mp) = recovery
            .as_ref()
            .map_or((state.hp_current, state.mp_current), |recovery| {
                recovery.apply(&state)
            });
        let change = match effect {
            ItemMenuEffect::Hyper => Some(CharacterItemEffect::Hyper),
            ItemMenuEffect::Tranquilizer => Some(CharacterItemEffect::Tranquilizer),
            // Source bonuses affect resolved attributes, not HP/MP maxima. The next
            // character read calculates attributes from the committed bonus.
            ItemMenuEffect::Source(stat) => Some(CharacterItemEffect::Source(*stat)),
            ItemMenuEffect::FinalLimit(owner) => {
                if id != *owner {
                    return Err(MenuUseFailure::WrongLimitCharacter(id));
                }
                let prerequisites = catalog.final_limit_prerequisites(owner);
                let mut staged = record.clone();
                if !staged.learn_final_limit(&prerequisites) {
                    return Err(MenuUseFailure::LimitNotReady(id));
                }
                outcome = MenuUseOutcome::LimitLearned(id);
                Some(CharacterItemEffect::FinalLimit { prerequisites })
            }
            _ => None,
        };
        benefited |= hp > state.hp_current || mp > state.mp_current || change.is_some();
        updates.push(CharacterRecovery {
            character: id,
            expected: record,
            hp,
            mp,
            maximum_hp: state.hp_max,
            maximum_mp: state.mp_max,
            effect: change,
        });
    }
    if !benefited {
        return Err(MenuUseFailure::NoEffect);
    }
    if memory.apply_recovery(
        updates,
        RecoveryCost::Item {
            slot: *slot,
            expected: expected.clone(),
        },
    ) {
        Ok(outcome)
    } else {
        Err(MenuUseFailure::NoEffect)
    }
}
