//! Owns actor defense categories independently of current combat statuses.
//!
//! Construction converts scene selectors and equipment effects into element and
//! status sets per [`ResponseCategory`]. Resolution combines these base sets
//! with temporary combat effects.
//! Category order determines the first matching response for elemental AI queries.

use super::status::StatusSet;

use bevy::prelude::*;
use lifestream_formats::{Element, ElementalDefense, EquipmentEffects};
use std::array;

/// Selects how an actor responds to an element or status.
///
/// The order is the response priority: an elemental query reports the first
/// category that matches. Scene rate selectors `0..7` map to the variants in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ResponseCategory {
    /// Category 0: the hit kills the target, or revives it when it is dead.
    Death,
    /// Category 1: physical and magic actions hit for sure.
    SureHit,
    /// Category 2: doubles the amount.
    Double,
    /// Category 3: normal response.
    Normal,
    /// Category 4: halves the amount.
    Half,
    /// Category 5: nullifies the amount and drops status changes.
    Nullify,
    /// Category 6: inverts damage into healing and swaps added and removed statuses.
    Absorb,
    /// Category 7: restores HP and MP to their maximum.
    Restore,
}

impl ResponseCategory {
    /// Lists every category in priority order.
    pub const ALL: [Self; 8] = [
        Self::Death,
        Self::SureHit,
        Self::Double,
        Self::Normal,
        Self::Half,
        Self::Nullify,
        Self::Absorb,
        Self::Restore,
    ];

    /// Returns the category position in [`ResponseCategory::ALL`], `0..8`.
    pub fn index(&self) -> usize {
        *self as usize
    }
}

/// Selects the response categories that apply to a hit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Responses {
    /// Member categories, one bit per [`ResponseCategory::index`].
    bits: u8,
}

impl Responses {
    /// Returns a set with the given category only.
    pub fn only(category: &ResponseCategory) -> Self {
        let mut responses = Self::default();
        responses.insert(category);
        responses
    }

    /// Reports whether the category applies.
    pub fn contains(&self, category: &ResponseCategory) -> bool {
        self.bits & (1 << category.index()) != 0
    }

    /// Adds a category.
    pub fn insert(&mut self, category: &ResponseCategory) {
        self.bits |= 1 << category.index();
    }

    /// Removes a category.
    pub fn remove(&mut self, category: &ResponseCategory) {
        self.bits &= !(1 << category.index());
    }

    /// Reports whether the hit skips the accuracy roll (raw `0x63`).
    ///
    /// Death, sure-hit, nullify and absorb responses settle the hit before accuracy.
    pub fn bypasses_accuracy(&self) -> bool {
        [
            ResponseCategory::Death,
            ResponseCategory::SureHit,
            ResponseCategory::Nullify,
            ResponseCategory::Absorb,
        ]
        .iter()
        .any(|category| self.contains(category))
    }

    /// Reports whether a dead-target-only hit can land on a living target (raw `0xc1`).
    pub fn reaches_living(&self) -> bool {
        [
            ResponseCategory::Death,
            ResponseCategory::Absorb,
            ResponseCategory::Restore,
        ]
        .iter()
        .any(|category| self.contains(category))
    }
}

/// Selects a set of attack elements.
///
/// The AI element query passes its element mask with [`From`]; bit `i` is
/// the element with [`Element::raw`] value `i`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ElementSet {
    /// Member elements, one bit per [`Element::raw`] value below 16.
    bits: u16,
}

impl ElementSet {
    /// Contains every element.
    #[cfg(feature = "dev-tools")]
    pub const ALL: Self = Self { bits: u16::MAX };
    /// Lists the elements that Shield absorbs: Fire through Holy (raw `0x01ff`).
    pub const SHIELD_ABSORBED: Self = Self { bits: 0x01ff };
    /// Lists the elements that Shield nullifies: Restore, Cut, Hit, Punch, Shoot and Shout (raw `0x7e00`).
    pub const SHIELD_NULLIFIED: Self = Self { bits: 0x7e00 };

    /// Combines elements into a set; elements without a combat bit are skipped.
    pub fn from_elements<'element>(elements: impl IntoIterator<Item = &'element Element>) -> Self {
        let mut set = Self::default();
        for element in elements {
            set.insert(element);
        }
        set
    }

    /// Returns the set member of an element, or nothing above the sixteen combat elements.
    fn member(element: &Element) -> u16 {
        1u16.checked_shl(u32::from(element.raw())).unwrap_or(0)
    }

    /// Reports whether the set contains the element.
    pub fn contains(&self, element: &Element) -> bool {
        self.bits & Self::member(element) != 0
    }

    /// Adds an element.
    pub fn insert(&mut self, element: &Element) {
        self.bits |= Self::member(element);
    }

    /// Reports whether both sets share an element.
    pub fn intersects(&self, other: &Self) -> bool {
        self.bits & other.bits != 0
    }

    /// Adds every element of `other`.
    pub fn insert_all(&mut self, other: &Self) {
        self.bits |= other.bits;
    }

    /// Returns the elements present in either set.
    pub fn union(&self, other: &Self) -> Self {
        Self {
            bits: self.bits | other.bits,
        }
    }
}

impl From<u16> for ElementSet {
    /// Reads an element mask of the AI scripts.
    fn from(bits: u16) -> Self {
        Self { bits }
    }
}

impl From<&ElementSet> for u16 {
    /// Writes an element mask of the AI scripts.
    fn from(set: &ElementSet) -> Self {
        set.bits
    }
}

/// Retains base element and status responses for a battle actor.
#[derive(Component, Clone, Debug)]
pub(crate) struct Affinities {
    /// Element sets indexed by [`ResponseCategory::index`].
    pub elements: [ElementSet; 8],
    /// Status sets indexed by [`ResponseCategory::index`].
    pub statuses: [StatusSet; 8],
    /// Statuses protected by equipment or the enemy's allowed-status mask.
    pub protection: StatusSet,
    /// Elements that battle scripts add to the absorb category; starts empty.
    pub extra_absorb: ElementSet,
}

impl Default for Affinities {
    /// Initializes an actor with normal response to all elements and statuses.
    fn default() -> Self {
        Self {
            elements: array::from_fn(|_| ElementSet::default()),
            statuses: array::from_fn(|_| StatusSet::default()),
            protection: StatusSet::default(),
            extra_absorb: ElementSet::default(),
        }
    }
}

impl Affinities {
    /// Constructs base defenses from resolved equipment and permanent starting statuses.
    pub fn from_equipment(effects: &EquipmentEffects, permanent: &StatusSet) -> Self {
        let mut result = Self::default();
        result.protection = StatusSet::from_effects(&effects.status_immunities);
        result.protection.insert_all(permanent);
        for defense in &effects.elemental_defenses {
            let (category, elements) = match defense {
                ElementalDefense::Halve { elements } => (ResponseCategory::Half, elements),
                ElementalDefense::Nullify { elements } => (ResponseCategory::Nullify, elements),
                ElementalDefense::Absorb { elements } => (ResponseCategory::Absorb, elements),
            };
            if let Some(set) = result.elements.get_mut(category.index()) {
                set.insert_all(&ElementSet::from_elements(elements));
            }
        }
        result
    }

    /// Selects the first base response category that matches any of the elements.
    pub fn element_response(&self, elements: &ElementSet) -> ResponseCategory {
        ResponseCategory::ALL
            .into_iter()
            .zip(&self.elements)
            .find(|(_, set)| set.intersects(elements))
            .map_or(ResponseCategory::Normal, |(category, _)| category)
    }
}
