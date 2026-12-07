//! Retains party loadout factors used by battle reward preparation.
//!
//! Party construction samples the latest learned EXP Plus and Gil Plus parameters
//! per equipped materia. Ending reads these factors before AP progression changes
//! learned ranks. The actor owns them until scene teardown.

use lifestream_app::resource::{CharacterMateriaEffect, MateriaLevelEffect};
use lifestream_state::character_state::CharacterState;

use anyhow::{ensure, Result};
use bevy::prelude::*;

/// Supplies loadout-owned EXP scaling and additive gil scaling until battle teardown.
#[derive(Component, Debug)]
pub(crate) struct RewardFactors {
    /// EXP factor in sixteenths, capped at 32; zero preserves the base award.
    pub experience: u8,
    /// Additive gil factor in sixteenths, capped at 32 before party aggregation.
    pub gil_bonus: u8,
}

impl RewardFactors {
    /// Projects the latest learned reward parameter per materia and caps their sums.
    pub(super) fn from_character(character: &CharacterState) -> Result<Self> {
        let mut totals = [0_u16; 2];
        for materia in character
            .materia_weapon
            .iter()
            .chain(&character.materia_armor)
            .flatten()
        {
            let experience = materia
                .effects
                .iter()
                .rev()
                .find_map(|effect| match effect {
                    MateriaLevelEffect::Character(CharacterMateriaEffect::ExpPlus(value)) => {
                        Some(*value)
                    }
                    _ => None,
                });
            let gil = materia
                .effects
                .iter()
                .rev()
                .find_map(|effect| match effect {
                    MateriaLevelEffect::Character(CharacterMateriaEffect::GilPlus(value)) => {
                        Some(*value)
                    }
                    _ => None,
                });
            for (ratio, total) in [experience, gil].into_iter().zip(&mut totals) {
                let Some(ratio) = ratio else {
                    continue;
                };
                // Catalog ratios are raw bytes divided by 16; this restores integer sixteenths.
                let raw = ratio * 16.0;
                ensure!(
                    raw.is_finite() && (0.0..=255.0).contains(&raw) && raw.fract() == 0.0,
                    "reward materia factor is outside its byte-scale domain"
                );
                *total = (*total + raw as u16).min(0x20);
            }
        }
        let [experience, gil_bonus] = totals;
        Ok(Self {
            experience: u8::try_from(experience)?,
            gil_bonus: u8::try_from(gil_bonus)?,
        })
    }
}
