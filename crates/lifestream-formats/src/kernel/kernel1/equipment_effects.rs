//! Equipment-effect conversion helpers live here.
//!
//! Weapon, armor, and accessory parsers use these helpers to construct the
//! domain values exposed through [`crate::EquipmentEffects`].

use super::types::ReductionType;
use crate::{Element, ElementalDefense, Stat, StatChange};

/// Converts equipment statistic pairs into semantic value changes.
///
/// # Type parameters
///
/// - `N`: Number of statistic identifiers and amounts in the equipment record.
pub(super) fn value_changes<const N: usize>(
    stats: &[Option<Stat>; N],
    amounts: &[u8; N],
) -> Vec<StatChange> {
    stats
        .iter()
        .zip(amounts)
        .filter_map(|(stat, amount)| {
            stat.as_ref().map(|stat| StatChange::Value {
                stat: *stat,
                amount: i16::from(*amount),
            })
        })
        .collect()
}

/// Converts a reduction category and element set into an elemental defense entry.
pub(super) fn elemental_defenses(
    reduction: &ReductionType,
    elements: Vec<Element>,
) -> Vec<ElementalDefense> {
    if elements.is_empty() {
        return Vec::new();
    }
    match reduction {
        ReductionType::Halve => vec![ElementalDefense::Halve { elements }],
        ReductionType::Nullify => vec![ElementalDefense::Nullify { elements }],
        ReductionType::Absorb => vec![ElementalDefense::Absorb { elements }],
        ReductionType::Normal => Vec::new(),
    }
}
