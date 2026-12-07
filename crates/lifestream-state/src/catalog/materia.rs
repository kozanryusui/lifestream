//! Materia catalog definitions and progression queries live here.
//!
//! Catalog loading projects parser records into runtime values. Materia
//! instances remain authoritative in memory and provide AP progress.

use super::materia_effects::{project_effect, MateriaLevelEffect};

use lifestream_formats::common::text::Character;
use lifestream_formats::kernel::kernel1::Materia;
use lifestream_formats::{
    Element, MateriaCategory, MateriaId, MateriaInstance, StatChange, StatusEffect,
};

/// Stores the effects introduced by a materia level.
#[derive(Debug, Clone)]
pub struct MateriaLevel {
    /// Effects introduced when this level is learned.
    pub effects: Vec<MateriaLevelEffect>,
}

/// Stores a runtime materia definition.
#[derive(Debug)]
pub struct MateriaDefinition {
    /// Materia identity.
    pub id: MateriaId,
    /// Encoded materia name.
    pub name: Vec<Character>,
    /// Encoded materia description.
    pub description: Vec<Character>,
    /// Shop buy price in gil.
    pub price: u32,
    /// Materia category used by menu colors and ability projection.
    pub category: MateriaCategory,
    /// Element displayed by the detail panel.
    pub element: Element,
    /// Status affinities contributed through linked Added Effect materia.
    pub statuses: Vec<StatusEffect>,
    /// Cumulative AP thresholds in normal AP units.
    pub ap_thresholds: Vec<u64>,
    /// Statistic changes applied whenever the materia is equipped.
    pub stat_changes: Vec<StatChange>,
    /// Effects indexed by learned level.
    pub levels: Vec<MateriaLevel>,
    /// Whether linked support materia apply to the commands this materia grants (kernel type 6).
    pub commands_accept_support: bool,
    /// Whether the stock keeps the materia: it cannot be sold or trashed.
    /// [`ItemCatalog::keep_materia`](crate::catalog::ItemCatalog::keep_materia)
    /// sets it; the kernel data leaves it off.
    pub kept: bool,
}

impl MateriaDefinition {
    /// Builds a runtime definition from a kernel record.
    pub(super) fn from_record(
        id: MateriaId,
        name: &[Character],
        description: &[Character],
        price: u32,
        record: &Materia,
    ) -> Self {
        let levels = record
            .level_effects()
            .iter()
            .map(|effect| MateriaLevel {
                effects: vec![project_effect(effect)],
            })
            .collect();
        Self {
            id,
            name: name.to_vec(),
            description: description.to_vec(),
            price,
            category: *record.category(),
            element: *record.element(),
            statuses: record.linked_status_effects(),
            ap_thresholds: record.ap_levels().to_vec(),
            stat_changes: record.stat_changes(),
            levels,
            commands_accept_support: record.commands_accept_support(),
            kept: false,
        }
    }

    /// Returns the learned level count for `instance`.
    pub fn learned_level(&self, instance: &MateriaInstance) -> usize {
        match instance {
            MateriaInstance::Mastered { .. } => self.maximum_level(),
            MateriaInstance::Unmastered { ap, .. } => {
                1 + self
                    .ap_thresholds
                    .iter()
                    .filter(|threshold| u64::from(*ap) >= **threshold)
                    .count()
            }
            MateriaInstance::EnemySkill { .. } => 1,
        }
        .min(self.maximum_level())
    }

    /// Returns the number of levels displayed by the detail panel.
    pub fn maximum_level(&self) -> usize {
        self.ap_thresholds.len().saturating_add(1)
    }

    /// Iterates effects learned by `instance` in level order.
    pub(crate) fn learned_effects(
        &self,
        instance: &MateriaInstance,
    ) -> impl Iterator<Item = &MateriaLevelEffect> {
        self.levels
            .iter()
            .take(self.learned_level(instance))
            .flat_map(|level| level.effects.iter())
    }

    /// Returns the sale price for a materia instance.
    pub fn sell_price(&self, instance: &MateriaInstance) -> u32 {
        if self.price == 1 {
            return 1;
        }
        match instance {
            MateriaInstance::Mastered { .. } => self.price.saturating_mul(0x46),
            MateriaInstance::Unmastered { ap, .. } => *ap,
            MateriaInstance::EnemySkill { learned, .. } if learned.is_complete() => {
                self.price.saturating_mul(0x46)
            }
            MateriaInstance::EnemySkill { learned, .. } => learned.sale_value(),
        }
    }

    /// Returns the mastered sale value shown by the materia detail panel.
    pub fn mastered_sell_price(&self) -> u32 {
        if self.price == 1 {
            1
        } else {
            self.price.saturating_mul(0x46)
        }
    }
}
