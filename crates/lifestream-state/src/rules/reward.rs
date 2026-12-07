//! Credits selected battle drops through an inventory transaction.
//!
//! Result selection supplies typed identities and positive quantities. Insertion
//! stages the entire selection before publishing inventory and acquisition flags.
//! Capacity failures leave memory unchanged for the caller to revise its selection.

use crate::catalog::ExtItemId;
use crate::{EnemySkillSet, FF7Memory, MateriaInstance};
use lifestream_formats::{ItemId, MateriaId};
use std::num::NonZeroU8;

/// Identifies an item or zero-AP materia offered by battle rewards.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RewardItem {
    /// Adds units to the item inventory.
    Item(
        /// Catalog identity selected by the result screen.
        ItemId,
    ),
    /// Adds copies to empty materia stock positions.
    Materia(
        /// Catalog identity selected by the result screen.
        MateriaId,
    ),
    /// Credits an extension item, such as a randomizer check item; the
    /// inventory does not change, and the item's owner handles the credit.
    Extension(
        /// Extension item identity.
        ExtItemId,
    ),
}

/// Supplies a positive inventory grant selected by the result screen.
pub struct RewardGrant {
    /// Result-owned catalog identity retained until insertion succeeds.
    pub item: RewardItem,
    /// Result-owned quantity in item units or materia copies.
    pub quantity: NonZeroU8,
}

/// Reports whether the selected inventory batch commits.
#[derive(Debug)]
pub enum GrantOutcome {
    /// Publishes all selected drops and their acquisition flags.
    Completed,
    /// Retains memory when a selected grant exceeds inventory capacity.
    CapacityReached {
        /// Zero-based position in the caller's grant list that failed insertion.
        grant: usize,
    },
}

/// Inserts selected rewards atomically into item and materia inventory.
///
/// Item stacks must fit within the stack limit. Materia requires empty stock
/// positions; Enemy Skill identity `0x2c` starts with no learned skills.
pub fn apply(memory: &mut FF7Memory, grants: &[RewardGrant]) -> GrantOutcome {
    let mut staged = memory.clone();
    for (index, grant) in grants.iter().enumerate() {
        let inserted = match &grant.item {
            RewardItem::Item(id) => staged.try_add_item_stack(id, grant.quantity.get()),
            RewardItem::Materia(id) => {
                let instance = if id.raw() == 0x2c {
                    MateriaInstance::EnemySkill {
                        id: id.clone(),
                        learned: EnemySkillSet::from_raw(0),
                    }
                } else {
                    MateriaInstance::Unmastered {
                        id: id.clone(),
                        ap: 0,
                    }
                };
                (0..grant.quantity.get()).all(|_| staged.add_materia(instance.clone()))
            }
            RewardItem::Extension(_) => true,
        };
        if !inserted {
            return GrantOutcome::CapacityReached { grant: index };
        }
    }
    *memory = staged;
    GrantOutcome::Completed
}
