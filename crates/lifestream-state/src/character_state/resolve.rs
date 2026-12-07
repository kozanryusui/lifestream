//! Character snapshot resolution and validation live here.

use super::{abilities, ability_state, affinities, materia, stats, trigger, CharacterState};
use crate::catalog::{CharacterMateriaEffect, ItemCatalog, MateriaLevelEffect};

use crate::{ActivePartySlot, EquipmentId, FF7Memory, LimitGaugeCondition};
use lifestream_formats::{
    battle::action::TargetDefinition,
    common::text::{Field, Text},
    kernel::kernel1::init::CharacterRecord,
    CharacterId, LimitAttackSlot, LimitLevel, StatusEffect,
};

use anyhow::{Context, Result};

impl CharacterState {
    /// Resolves a playable character without changing memory.
    ///
    /// Missing records, catalog definitions, and malformed names return errors.
    pub fn read(
        memory: &FF7Memory,
        catalog: &ItemCatalog,
        character: &CharacterId,
    ) -> Result<Self> {
        let snapshot = memory
            .character_snapshot(character)
            .context("character has no persistent record")?;
        let mut state = Self::resolve(*character, snapshot, catalog)?;
        state.kernel_scripts =
            !(*character == CharacterId::Sephiroth && memory.has_playable_sephiroth());
        Ok(state)
    }

    /// Resolves the character occupying an active-party slot.
    pub fn party(
        memory: &FF7Memory,
        catalog: &ItemCatalog,
        slot: &ActivePartySlot,
    ) -> Result<Self> {
        let members = memory.party_members();
        let character = members.get(slot.index()).context("invalid party slot")?;
        Self::read(memory, catalog, character)
    }

    /// Combines an owned memory snapshot with catalog definitions.
    pub fn resolve(
        identity: CharacterId,
        snapshot: CharacterRecord,
        catalog: &ItemCatalog,
    ) -> Result<Self> {
        let mut weapon = catalog
            .equipment(&EquipmentId::weapon(&snapshot.weapon))
            .context("missing equipped weapon")?
            .clone();
        // Long Range clears the weapon attack's short-range targeting, which also
        // removes the row penalty from every command built on the weapon attack.
        let long_range = snapshot
            .materia_weapon
            .iter()
            .chain(&snapshot.materia_armor)
            .flatten()
            .any(|instance| {
                catalog.materia(instance.id()).is_some_and(|definition| {
                    definition.learned_effects(instance).any(|effect| {
                        matches!(
                            effect,
                            MateriaLevelEffect::Character(CharacterMateriaEffect::LongRange)
                        )
                    })
                })
            });
        if long_range {
            if let Some(TargetDefinition::Selection(selection)) = weapon
                .weapon_attack
                .as_mut()
                .map(|attack| &mut attack.action.targets)
            {
                selection.short_range = false;
            }
        }
        let armor = catalog
            .equipment(&EquipmentId::armor(&snapshot.armor))
            .context("missing equipped armor")?
            .clone();
        let accessory = snapshot
            .accessory
            .as_ref()
            .map(|id| {
                catalog
                    .equipment(&EquipmentId::accessory(id))
                    .cloned()
                    .context("missing equipped accessory")
            })
            .transpose()?;
        let materia_weapon = materia::resolve_row(&snapshot.materia_weapon, &weapon, catalog)?;
        let materia_armor = materia::resolve_row(&snapshot.materia_armor, &armor, catalog)?;
        let equipment = [&weapon, &armor]
            .into_iter()
            .chain(accessory.iter())
            .collect::<Vec<_>>();
        let stats = stats::resolve(&snapshot, catalog, &equipment);
        let vitals = stats::character_derived_vitals(catalog, &snapshot);
        let effects = affinities::resolve(&snapshot, catalog, &equipment);
        let (abilities, commands) = abilities::resolve(&snapshot, catalog);
        let abilities =
            ability_state::resolve(abilities, [&materia_weapon, &materia_armor], catalog);
        let command_support = ability_state::command_support([&materia_weapon, &materia_armor]);
        let triggers = trigger::resolve([&materia_weapon, &materia_armor], &commands);
        let mut learned_limits = Vec::new();
        for level in LimitLevel::ALL {
            for slot in LimitAttackSlot::ALL {
                if snapshot.has_learned_limit(&level, &slot) {
                    learned_limits.push((level, slot));
                }
            }
        }
        Ok(Self {
            identity,
            name: Text::<Field>::parse(&snapshot.name)?.text,
            character_id: snapshot.character_id,
            level: snapshot.level,
            status_effects: snapshot.status_effects,
            row: snapshot.row,
            hp_current: snapshot.hp_current.min(vitals.maximum_hp),
            hp_max: vitals.maximum_hp,
            mp_current: snapshot.mp_current.min(vitals.maximum_mp),
            mp_max: vitals.maximum_mp,
            exp_current: snapshot.exp_current,
            exp_to_next: snapshot.exp_to_next,
            level_progress_bar: snapshot.level_progress_bar.min(58),
            limit_level: snapshot.limit_level.clamp(1, 4),
            limit_bar_status: snapshot.limit_bar_status,
            learned_limits,
            kill_count: snapshot.kill_count,
            limit_usage_count: snapshot.limit_usage_count,
            weapon,
            armor,
            accessory,
            materia_weapon,
            materia_armor,
            stats,
            effects,
            long_range,
            abilities,
            commands,
            command_support,
            triggers,
            kernel_scripts: true,
        })
    }

    /// Selects the Limit gauge condition, with a full gauge taking precedence.
    pub fn limit_gauge_condition(&self) -> LimitGaugeCondition {
        if self.limit_bar_status == 255 {
            LimitGaugeCondition::Full
        } else if self.status_effects.contains(&StatusEffect::Sadness) {
            LimitGaugeCondition::Sadness
        } else if self.status_effects.contains(&StatusEffect::Fury) {
            LimitGaugeCondition::Fury
        } else {
            LimitGaugeCondition::Normal
        }
    }

    /// Reports whether an attack at the requested Limit level is learned.
    pub fn has_learned_limit(&self, level: &LimitLevel, slot: &LimitAttackSlot) -> bool {
        self.learned_limits
            .iter()
            .any(|(learned_level, learned_slot)| learned_level == level && learned_slot == slot)
    }

    /// Reports whether the requested Limit level contains a learned attack.
    pub fn has_learned_limit_level(&self, level: &LimitLevel) -> bool {
        self.learned_limits
            .iter()
            .any(|(learned_level, _)| learned_level == level)
    }
}
