//! Equipment-effect domain values live here.
//!
//! Equipment parsers normalize weapon, armor, and accessory records into
//! [`EquipmentEffects`]. Gameplay consumers can aggregate equipment without
//! inspecting record-family layouts or packed masks.

use super::{Element, StatChange, StatusEffect};

/// Describes the elements affected by an elemental defense category.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ElementalDefense {
    /// Reduction `2` halves damage from the listed elements.
    Halve {
        /// Elements whose damage is halved.
        elements: Vec<Element>,
    },
    /// Reduction `1` negates damage from the listed elements.
    Nullify {
        /// Elements whose damage is negated.
        elements: Vec<Element>,
    },
    /// Reduction `0` absorbs damage from the listed elements.
    Absorb {
        /// Elements whose damage is absorbed.
        elements: Vec<Element>,
    },
}

/// Identifies an equipment-specific effect selected by a kernel record.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EquipmentSpecialEffect {
    /// Effect `0` selects Haste behavior.
    Haste,
    /// Effect `1` selects Berserk behavior.
    Berserk,
    /// Effect `2` selects Curse Ring behavior.
    CurseRing,
    /// Effect `3` selects Reflect behavior.
    Reflect,
    /// Effect `4` selects steal-rate behavior.
    StealingRateIncrease,
    /// Effect `5` selects manipulate-rate behavior.
    ManipulationRateIncrease,
    /// Effect `6` selects barrier behavior.
    Barriers,
}

/// Stores semantic effects contributed by any equipment family.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct EquipmentEffects {
    /// Character-stat changes in statistic units or percentage points.
    pub stat_changes: Vec<StatChange>,
    /// Elements added to attacks made with the equipment.
    pub attack_elements: Vec<Element>,
    /// Status effects that the equipment can inflict through attacks.
    pub inflicted_statuses: Vec<StatusEffect>,
    /// Element groups affected by each defensive category.
    pub elemental_defenses: Vec<ElementalDefense>,
    /// Status effects prevented while the equipment is worn.
    pub status_immunities: Vec<StatusEffect>,
    /// Equipment-specific effects interpreted by gameplay systems.
    pub special_effects: Vec<EquipmentSpecialEffect>,
}
