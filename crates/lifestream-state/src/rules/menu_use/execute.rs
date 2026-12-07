//! Recovery calculation and resource charging live here.

use super::{
    recovery::Recovery, spell, MenuUseFailure, MenuUseOutcome, MenuUseSource, MenuUseTarget,
    MenuUseTargets,
};
use crate::catalog::{ItemCatalog, MenuRecovery};
use crate::character_state::CharacterState;

use crate::{CharacterRecovery, FF7Memory, RecoveryCost};
use lifestream_formats::CharacterId;
use std::{iter, num::NonZeroU16};

/// Executes a freshly validated action, charging only when a recipient benefits.
pub fn execute(
    memory: &mut FF7Memory,
    catalog: &ItemCatalog,
    source: &MenuUseSource,
    target: &MenuUseTarget,
) -> Result<MenuUseOutcome, MenuUseFailure> {
    if let MenuUseSource::Item { slot, expected } = source {
        return super::item::execute(memory, catalog, slot, expected, target);
    }
    let MenuUseSource::Spell { caster, ability } = source else {
        return Err(MenuUseFailure::Unavailable);
    };
    let party = memory.party_members();
    if !party.contains(caster) {
        return Err(MenuUseFailure::Unavailable);
    }
    let caster_record = memory
        .character_snapshot(caster)
        .ok_or(MenuUseFailure::Unavailable)?;
    let character = CharacterState::resolve(*caster, caster_record.clone(), catalog)
        .map_err(|_| MenuUseFailure::Unavailable)?;
    let spell = spell::resolve(&character, catalog, ability)?;
    if character.mp_current < spell.ability.mp_cost {
        return Err(MenuUseFailure::InsufficientMp);
    }
    let group = matches!(target, MenuUseTarget::ActiveParty);
    let recovery = match spell.effect {
        MenuRecovery::Cure(base) => {
            let amount = 6 * (u32::from(character.stats.magic_attack) + u32::from(character.level))
                + u32::from(*base);
            Recovery::Restore {
                hp: if group { amount * 2 / 3 } else { amount },
                mp: 0,
            }
        }
        MenuRecovery::Life => {
            let divisor =
                NonZeroU16::new(if group { 8 } else { 4 }).ok_or(MenuUseFailure::Unavailable)?;
            Recovery::ReviveFraction(divisor)
        }
        MenuRecovery::Life2 => Recovery::Revive(if group { 5000 } else { 10000 }),
        MenuRecovery::FullCure => Recovery::Restore { hp: 10000, mp: 0 },
    };
    let recipients = match target {
        MenuUseTarget::Character(id)
            if party.contains(id) && memory.character_record(id).is_some() =>
        {
            vec![*id]
        }
        MenuUseTarget::ActiveParty if spell.targets == MenuUseTargets::CharacterOrParty => party
            .into_iter()
            .filter(|id| memory.character_record(id).is_some())
            .collect(),
        _ => return Err(MenuUseFailure::InvalidTarget),
    };
    let mut updates = Vec::new();
    let mut benefited = false;
    for id in recipients.iter().chain(iter::once(caster)) {
        if updates
            .iter()
            .any(|update: &CharacterRecovery| &update.character == id)
        {
            continue;
        }
        let expected;
        let recipient;
        // A self-cast or party cast uses the same caster snapshot for eligibility,
        // effect calculation, resource cost, and guarded writeback.
        let state = if id == caster {
            expected = caster_record.clone();
            &character
        } else {
            expected = memory
                .character_snapshot(id)
                .ok_or(MenuUseFailure::Unavailable)?;
            recipient = CharacterState::resolve(*id, expected.clone(), catalog)
                .map_err(|_| MenuUseFailure::Unavailable)?;
            &recipient
        };
        let (hp, mp) = if recipients.contains(id) {
            recovery.apply(state)
        } else {
            (state.hp_current, state.mp_current)
        };
        benefited |= hp > state.hp_current || mp > state.mp_current;
        updates.push(CharacterRecovery {
            effect: None,
            character: *id,
            expected,
            hp,
            mp,
            maximum_hp: state.hp_max,
            maximum_mp: state.mp_max,
        });
    }
    if !benefited {
        return Err(MenuUseFailure::NoEffect);
    }
    let cost = RecoveryCost::Magic {
        caster: *caster,
        points: spell.ability.mp_cost,
        // The flashback Sephiroth casts without MP; the playable one pays.
        exempt: *caster == CharacterId::Sephiroth && !memory.has_playable_sephiroth(),
    };
    if memory.apply_recovery(updates, cost) {
        Ok(MenuUseOutcome::Applied)
    } else {
        Err(MenuUseFailure::Unavailable)
    }
}
