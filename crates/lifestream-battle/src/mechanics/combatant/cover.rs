//! Supplies party loadout chances for physical hit interception.
//!
//! Party construction samples the latest learned Cover parameter per materia.
//! Action resolution reads the resulting percentage while checking live actor
//! eligibility. The actor owns this value until battle teardown.

use lifestream_app::resource::{CharacterMateriaEffect, MateriaLevelEffect};
use lifestream_state::character_state::CharacterState;

use anyhow::{ensure, Result};
use bevy::prelude::*;

/// Retains the loadout's Cover chance for action resolution until scene teardown.
#[derive(Component, Debug)]
pub(crate) struct CoverChance {
    /// Construction-owned activation percentage, capped at 100.
    pub percent: u8,
}

impl CoverChance {
    /// Adds each materia's latest learned Cover percentage and caps guaranteed activation.
    pub(super) fn from_character(character: &CharacterState) -> Result<Self> {
        let mut percent = 0u16;
        for materia in character
            .materia_weapon
            .iter()
            .chain(&character.materia_armor)
            .flatten()
        {
            let ratio = materia
                .effects
                .iter()
                .rev()
                .find_map(|effect| match effect {
                    MateriaLevelEffect::Character(CharacterMateriaEffect::Cover(ratio)) => {
                        Some(*ratio)
                    }
                    _ => None,
                });
            let Some(ratio) = ratio else {
                continue;
            };
            // Catalog ratios divide the native percentage byte by 100; rounding reverses that conversion.
            let raw = ratio * 100.0;
            ensure!(
                raw.is_finite() && (0.0..=255.0).contains(&raw),
                "Cover percentage is outside its byte domain"
            );
            percent = (percent + raw.round() as u16).min(100);
        }
        Ok(Self {
            percent: percent as u8,
        })
    }
}
