//! Menu action eligibility and atomic execution live here.
//!
//! Screens supply identities and targets. Each execution resolves current
//! character data, calculates effects, and asks memory to commit the result.
//! Selection, feedback, and animations remain owned by the requesting screen.

mod execute;
mod item;
mod recovery;
mod spell;

pub use execute::execute;

use crate::catalog::ItemCatalog;
use crate::character_state::CharacterState;

use crate::{FF7Memory, ItemSlotIndex};
use lifestream_formats::{CharacterId, ItemId, MateriaAbility};

/// Identifies the resource backing a menu action.
#[derive(Debug, Clone)]
pub enum MenuUseSource {
    /// Uses an ability currently granted to the caster.
    Spell {
        /// Persistent character identity, independent of active-party order.
        caster: CharacterId,
        /// Learned catalog identity revalidated on every execution.
        ability: MateriaAbility,
    },
    /// Uses an item from the selected inventory position.
    Item {
        /// Inventory position retained by the Item selector.
        slot: ItemSlotIndex,
        /// Expected stack identity, checked before consumption.
        expected: ItemId,
    },
}

/// Selects the recipients of a menu action.
#[derive(Debug, Clone)]
pub enum MenuUseTarget {
    /// Selects a persistent identity that must occupy the active party.
    Character(
        /// Persistent recipient identity selected by the caller.
        CharacterId,
    ),
    /// Selects occupied active-party slots, charging the action once.
    ActiveParty,
    /// Requests an action without a character recipient.
    None,
}

/// Explains why a menu action cannot change memory.
#[derive(Debug, PartialEq, Eq)]
pub enum MenuUseFailure {
    /// The source is absent, dead, unlearned, or not usable outside battle.
    Unavailable,
    /// The caster cannot afford the effective MP cost.
    InsufficientMp,
    /// The requested target does not satisfy the action's targeting policy.
    InvalidTarget,
    /// No eligible recipient benefits from the action.
    NoEffect,
    /// The selected character cannot learn this manual's Limit.
    WrongLimitCharacter(
        /// Selected recipient identity used for character-specific feedback.
        CharacterId,
    ),
    /// The designated character lacks the exact prerequisite attacks.
    LimitNotReady(
        /// Selected recipient identity used for character-specific feedback.
        CharacterId,
    ),
}

/// Describes the recipient selection permitted by a menu action.
#[derive(Debug, PartialEq, Eq)]
pub enum MenuUseTargets {
    /// Selects an occupied character slot.
    Character,
    /// Allows toggling between a character and the active party.
    CharacterOrParty,
    /// Requires all occupied active-party slots.
    Party,
    /// Requires no character selection.
    None,
}

/// Reports an accepted transaction to its presenting screen.
pub enum MenuUseOutcome {
    /// Applies a character effect and pays its cost.
    Applied,
    /// Learns the selected character's final Limit.
    LimitLearned(
        /// Persistent identity whose learned attacks changed.
        CharacterId,
    ),
    /// Requests closing the party menu so field scripts can continue.
    CloseMenus,
}

/// Checks source availability without changing memory or consuming resources.
/// Affordability is checked on execution so low MP still permits inspection.
pub fn availability(
    memory: &FF7Memory,
    catalog: &ItemCatalog,
    source: &MenuUseSource,
) -> Result<MenuUseTargets, MenuUseFailure> {
    if let MenuUseSource::Item { slot, expected } = source {
        return item::availability(memory, catalog, slot, expected);
    }
    let MenuUseSource::Spell { caster, ability } = source else {
        return Err(MenuUseFailure::Unavailable);
    };
    if !memory.party_members().contains(caster) {
        return Err(MenuUseFailure::Unavailable);
    }
    let character =
        CharacterState::read(memory, catalog, caster).map_err(|_| MenuUseFailure::Unavailable)?;
    spell::resolve(&character, catalog, ability).map(|spell| spell.targets)
}
