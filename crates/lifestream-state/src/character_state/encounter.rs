//! Derives party-wide random encounter modifiers from equipped materia.
//!
//! Enemy Away, Enemy Lure and Pre-Emptive materia change how often random
//! battles occur and how often they start preemptive; Chocobo Lure permits world
//! chocobo encounters. Each materia contributes
//! the parameter of its highest learned level. Field and world encounter owners
//! read the result when they roll a battle. Underwater materia removes the time
//! limit of the Emerald Weapon battle; the world map publishes it to the script
//! flag that the battle trigger tests.

use super::CharacterState;
use crate::catalog::{CharacterMateriaEffect, ItemCatalog, MateriaLevelEffect};

use crate::FF7Memory;

use anyhow::Result;
use lifestream_formats::CharacterId;

/// Neutral encounter rate factor and base preemptive chance.
const BASE: u32 = 16;

/// Holds party-wide random encounter modifiers.
#[derive(Debug, Clone, Copy)]
pub struct EncounterModifiers {
    /// Encounter rate factor in sixteenths: 16 is neutral, values range from 0 through 32.
    /// Enemy Lure raises it and Enemy Away lowers it.
    pub rate_factor: u8,
    /// Chance out of 256 that a random battle starts preemptive, from 16 through 85.
    pub preemptive_chance: u8,
    /// Whether a mastered Pre-Emptive materia halves back attack and pincer attack chances.
    pub halves_back_attacks: bool,
    /// Chocobo Lure rating from 0 through 32; zero prevents chocobo encounters.
    pub chocobo_lure: u8,
}

impl EncounterModifiers {
    /// Sums the modifiers of the active party's equipped materia.
    ///
    /// Per character, Enemy Away and Enemy Lure totals cap at 255, Pre-Emptive
    /// totals at `0x55` and Chocobo Lure totals at 32. The party factor is
    /// `16 + lure - away`, or 2 when Away exceeds `16 + lure`, capped at 32. The
    /// preemptive chance is `16 + pre-emptive`, capped at `0x55`. The Chocobo
    /// Lure rating sums to at most 32.
    pub fn party(memory: &FF7Memory, catalog: &ItemCatalog) -> Result<Self> {
        let (mut away, mut lure, mut preemptive, mut chocobo) = (0_u32, 0_u32, 0_u32, 0_u32);
        let mut halves_back_attacks = false;
        for character in memory.party_members() {
            if matches!(
                character,
                CharacterId::None | CharacterId::Blocked | CharacterId::Chocobo
            ) {
                continue;
            }
            let state = CharacterState::read(memory, catalog, &character)?;
            let (mut character_away, mut character_lure, mut character_preemptive) =
                (0_u32, 0_u32, 0_u32);
            let mut character_chocobo = 0_u32;
            for materia in state
                .materia_weapon
                .iter()
                .chain(&state.materia_armor)
                .flatten()
            {
                // Effects list learned levels in order, so the last match is the highest level.
                let effect = materia
                    .effects
                    .iter()
                    .rev()
                    .find_map(|effect| match effect {
                        MateriaLevelEffect::Character(
                            effect @ (CharacterMateriaEffect::EnemyAway(_)
                            | CharacterMateriaEffect::EnemyLure(_)
                            | CharacterMateriaEffect::PreemptiveAttack(_)
                            | CharacterMateriaEffect::ChocoboLure(_)),
                        ) => Some(effect),
                        _ => None,
                    });
                // Catalog ratios divide the raw byte by 16 (Away, Lure) or 256 (Pre-Emptive);
                // Chocobo Lure stores `(raw / 8 - 1) / 100`.
                match effect {
                    Some(CharacterMateriaEffect::ChocoboLure(ratio)) => {
                        character_chocobo +=
                            ((ratio * 100.0 + 1.0) * 8.0).round().clamp(0.0, 255.0) as u32;
                    }
                    Some(CharacterMateriaEffect::EnemyAway(ratio)) => {
                        character_away += (ratio * 16.0).clamp(0.0, 255.0) as u32;
                    }
                    Some(CharacterMateriaEffect::EnemyLure(ratio)) => {
                        character_lure += (ratio * 16.0).clamp(0.0, 255.0) as u32;
                    }
                    Some(CharacterMateriaEffect::PreemptiveAttack(ratio)) => {
                        character_preemptive += (ratio * 256.0).clamp(0.0, 255.0) as u32;
                        // Pre-Emptive has five levels; the fifth is its master level.
                        halves_back_attacks |= materia.level >= 5;
                    }
                    _ => {}
                }
            }
            away += character_away.min(255);
            lure += character_lure.min(255);
            preemptive += character_preemptive.min(0x55);
            chocobo += character_chocobo.min(32);
        }
        let rate_factor = if BASE + lure < away {
            2
        } else {
            (BASE + lure - away).min(32)
        };
        Ok(Self {
            rate_factor: u8::try_from(rate_factor)?,
            preemptive_chance: u8::try_from((BASE + preemptive).min(0x55))?,
            halves_back_attacks,
            chocobo_lure: u8::try_from(chocobo.min(32))?,
        })
    }
}

/// Reports whether an active party member has Underwater materia equipped.
///
/// The same members as [`EncounterModifiers::party`] count; a learned level is
/// not needed.
pub fn party_has_underwater(memory: &FF7Memory, catalog: &ItemCatalog) -> Result<bool> {
    for character in memory.party_members() {
        if matches!(
            character,
            CharacterId::None | CharacterId::Blocked | CharacterId::Chocobo
        ) {
            continue;
        }
        let state = CharacterState::read(memory, catalog, &character)?;
        if state
            .materia_weapon
            .iter()
            .chain(&state.materia_armor)
            .flatten()
            .any(|materia| {
                materia.effects.iter().any(|effect| {
                    matches!(
                        effect,
                        MateriaLevelEffect::Character(CharacterMateriaEffect::Underwater)
                    )
                })
            })
        {
            return Ok(true);
        }
    }
    Ok(false)
}
