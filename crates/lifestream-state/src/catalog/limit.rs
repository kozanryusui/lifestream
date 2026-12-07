//! Projects character Limit attack text and damage-gain divisors.
//!
//! Kernel character definitions supply attack identities. Saved learned flags
//! filter those definitions when menus request a level's available attacks.
//! Battle resolution reads positive divisors for the selected level; battle
//! writeback reads the kill and use totals that unlock attacks.

use super::{limit_records::LIMIT_RECORDS, ItemCatalog};
use crate::character_state::CharacterState;

use anyhow::Result;
use lifestream_formats::battle::action::{ActionDefinition, AdditionalEffect};
use lifestream_formats::common::text::Character;
use lifestream_formats::kernel::kernel1::{Attack, LimitThresholds};
use lifestream_formats::{CharacterId, Kernel1, Kernel2, LimitAttackSlot, LimitLevel};
use std::num::NonZeroU32;

/// Supplies a character's Limit attack assignments and damage-gain divisors.
pub(super) struct LimitDefinition {
    /// Catalog-owned optional attacks indexed by selected level and attack position.
    attacks: [[Option<LimitAttack>; 3]; 4],
    /// Kernel scaling divisors in the Limit gain equation, indexed by level; zero is unavailable.
    divisors: [u32; 4],
    /// Kernel kill and use totals that unlock attacks.
    thresholds: LimitThresholds,
}

/// Describes a Limit attack assigned to a character's level and position.
pub struct LimitAttack {
    /// Attack identity from `0x80` through `0xfe` that selects the Limit record.
    pub id: u16,
    /// Encoded skill name owned by the runtime catalog.
    pub name: Vec<Character>,
    /// Encoded help text owned by the runtime catalog.
    pub description: Vec<Character>,
}

/// Holds attack assignments and damage-gain divisors for each kernel character.
pub(super) struct LimitCatalog {
    /// Catalog definitions in kernel-character order; absent assignments stay empty.
    characters: Vec<LimitDefinition>,
    /// Limit attack mechanics in attack identity order from `0x80`.
    actions: Vec<ActionDefinition>,
}

impl LimitCatalog {
    /// Projects character attack assignments, skill text and damage-gain divisors.
    pub(super) fn new(kernel1: &Kernel1, kernel2: &Kernel2) -> Result<Self> {
        let actions = LIMIT_RECORDS
            .iter()
            .map(|record| Ok(Attack::from_bytes(record)?.action_definition()))
            .collect::<Result<_>>()?;
        let characters = kernel1
            .character_data
            .iter()
            .map(|character| LimitDefinition {
                divisors: character.limit_bar_divisors,
                thresholds: character.limit_thresholds(),
                attacks: [
                    character.limit_commands_l1,
                    character.limit_commands_l2,
                    character.limit_commands_l3,
                    character.limit_commands_l4,
                ]
                .map(|level| {
                    level.map(|id| {
                        if !(0x80..0xff).contains(&id) {
                            return None;
                        }
                        Some(LimitAttack {
                            id: u16::from(id),
                            name: kernel2.skill_names.get(usize::from(id))?.text.clone(),
                            description: kernel2.magic_descs.get(usize::from(id))?.text.clone(),
                        })
                    })
                }),
            })
            .collect();
        Ok(Self {
            characters,
            actions,
        })
    }
}

impl ItemCatalog {
    /// Lists assigned attacks required before a final Limit manual can succeed.
    pub fn final_limit_prerequisites(
        &self,
        character: &CharacterId,
    ) -> Vec<(LimitLevel, LimitAttackSlot)> {
        let mut result = Vec::new();
        for level in [LimitLevel::First, LimitLevel::Second, LimitLevel::Third] {
            for slot in LimitAttackSlot::ALL {
                if self.limit_attack(character, &level, &slot).is_some() {
                    result.push((level, slot));
                }
            }
        }
        result
    }

    /// Resolves a character's attack assignment at the requested level and position.
    pub fn limit_attack(
        &self,
        character: &CharacterId,
        level: &LimitLevel,
        slot: &LimitAttackSlot,
    ) -> Option<&LimitAttack> {
        self.limits
            .characters
            .get(usize::from(character.to_raw()))?
            .attacks
            .get(level.index())?
            .get(slot.index())?
            .as_ref()
    }

    /// Returns an assigned attack's position among the character's assigned attacks in
    /// level and position order.
    ///
    /// Battle selects the attack's actor stream from `0x3c` plus this ordinal.
    pub fn limit_ordinal(&self, character: &CharacterId, attack: u16) -> Option<u8> {
        let definition = self
            .limits
            .characters
            .get(usize::from(character.to_raw()))?;
        let position = definition
            .attacks
            .iter()
            .flatten()
            .flatten()
            .position(|assigned| assigned.id == attack)?;
        u8::try_from(position).ok()
    }

    /// Lists the effect identities of a character's assigned Limit attacks in level and position order.
    ///
    /// Battle loads each effect's actor motion bank before the scene starts.
    pub fn limit_effects(&self, character: &CharacterId) -> Vec<u8> {
        self.limits
            .characters
            .get(usize::from(character.to_raw()))
            .map(|definition| {
                definition
                    .attacks
                    .iter()
                    .flatten()
                    .flatten()
                    .filter_map(|attack| self.limit_action(attack.id))
                    .flat_map(|action| {
                        // A follow-up additional effect plays a second attack with its own bank.
                        let follow_up = match &action.additional {
                            Some(
                                AdditionalEffect::Pursuit { attack }
                                | AdditionalEffect::FollowUp { attack },
                            ) => self.kernel_action(u16::from(*attack)),
                            _ => None,
                        }
                        .and_then(|follow_up| follow_up.presentation.effect);
                        action.presentation.effect.into_iter().chain(follow_up)
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Resolves the help text of an assigned Limit attack identity.
    pub fn limit_description(&self, attack: u16) -> Option<&[Character]> {
        self.limits
            .characters
            .iter()
            .flat_map(|definition| definition.attacks.iter().flatten().flatten())
            .find(|assigned| assigned.id == attack)
            .map(|assigned| assigned.description.as_slice())
    }

    /// Resolves the mechanics of a Limit attack identity from `0x80` through `0xb7`.
    pub fn limit_action(&self, attack: u16) -> Option<&ActionDefinition> {
        self.limits
            .actions
            .get(usize::from(attack.checked_sub(0x80)?))
    }

    /// Resolves the kill and use totals that unlock a character's Limit attacks.
    ///
    /// Only the nine kernel characters below identity 9 learn attacks from these totals.
    pub fn limit_thresholds(&self, character: &CharacterId) -> Option<&LimitThresholds> {
        if character.to_raw() >= 9 {
            return None;
        }
        Some(
            &self
                .limits
                .characters
                .get(usize::from(character.to_raw()))?
                .thresholds,
        )
    }

    /// Resolves the positive kernel divisor for a character's selected Limit level.
    pub fn limit_gain_divisor(
        &self,
        character: &CharacterId,
        level: &LimitLevel,
    ) -> Option<NonZeroU32> {
        let definition = self
            .limits
            .characters
            .get(usize::from(character.to_raw()))?;
        NonZeroU32::new(*definition.divisors.get(level.index())?)
    }

    /// Iterates learned attacks in their character-specific menu order.
    pub fn learned_limit_attacks<'a>(
        &'a self,
        record: &'a CharacterState,
        level: &'a LimitLevel,
    ) -> impl Iterator<Item = (LimitAttackSlot, &'a LimitAttack)> + 'a {
        LimitAttackSlot::ALL.into_iter().filter_map(move |slot| {
            if !record.has_learned_limit(level, &slot) {
                return None;
            }
            self.limit_attack(&record.character_id, level, &slot)
                .map(|attack| (slot, attack))
        })
    }

    /// Iterates the learned attacks that spin as slot reels at the selected level.
    ///
    /// Each item pairs the attack's reel candidate index, `3 * level + position`,
    /// with the attack. Reels cover the selected and lower levels in level and
    /// position order; the fourth level adds its first position only, so the
    /// candidates stop below 3, 6, 9 or 10.
    pub fn limit_reels<'a>(
        &'a self,
        record: &'a CharacterState,
        level: &LimitLevel,
    ) -> impl Iterator<Item = (usize, &'a LimitAttack)> + 'a {
        let end = [3, 6, 9, 10].get(level.index()).cloned().unwrap_or(0);
        LimitLevel::ALL
            .into_iter()
            .flat_map(|level| LimitAttackSlot::ALL.map(|slot| (level, slot)))
            .enumerate()
            .take(end)
            .filter_map(move |(candidate, (level, slot))| {
                if !record.has_learned_limit(&level, &slot) {
                    return None;
                }
                self.limit_attack(&record.character_id, &level, &slot)
                    .map(|attack| (candidate, attack))
            })
    }
}
