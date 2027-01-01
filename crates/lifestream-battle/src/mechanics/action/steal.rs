//! Rolls Steal and Mug attempts against an enemy's steal slots.
//!
//! Resolution calls this after a hit succeeds. The roll reads the thief's and
//! the recipient's levels, draws from the battle random stream and marks the
//! enemy once an item is taken. Inventory grants and messages stay with the caller.
//!
//! # Roll
//!
//! | Step | Rule |
//! | --- | --- |
//! | Gate | No steal slot, an earlier theft or a party recipient leaves nothing to steal. The gate draws one byte when a steal slot exists. |
//! | Factor | `thief level + 40 - recipient level`, raised to 100 when the thief's accessory raises the steal rate. |
//! | Slots | In source order, slot rate `r` succeeds when `(random & 0x3f) <= r * ((factor << 9) / 100) / 256`, rounding toward zero. |

use crate::outcome::reward::{EnemyRewards, RewardItem};
use lifestream_state::catalog::ExtItemId;

use rand::{rngs::SmallRng, RngExt};

/// Selects the outcome of a Steal or Mug attempt on a successful hit.
#[derive(Clone, Debug)]
pub(super) enum Theft {
    /// Takes the slot's reward; battle text `0x2f`.
    Stolen(
        /// Enemy-defined steal slot reward.
        RewardItem,
    ),
    /// Leaves the recipient's items in place after every slot roll fails; battle text `0x30`.
    Failed,
    /// Finds no steal slot, an earlier theft or a party recipient; battle text `0x31`.
    Nothing,
}

/// Rolls a steal attempt and marks the enemy when it succeeds.
///
/// `rewards` is absent for party recipients. `boosted` reports the thief's
/// steal-rate accessory. `credited_checks` prevents a second theft of a shared
/// reward during the battle. A success suppresses the enemy's ordinary drops.
pub(super) fn attempt(
    thief_level: u8,
    recipient_level: u8,
    boosted: bool,
    rewards: Option<&mut EnemyRewards>,
    credited_checks: &[ExtItemId],
    random: &mut SmallRng,
) -> Theft {
    let Some(rewards) = rewards else {
        return Theft::Nothing;
    };
    let Some(first) = rewards.steals.first() else {
        return Theft::Nothing;
    };
    // All replacement slots of every copy carry the same check. A group
    // action can resolve several targets before the session receives credit.
    if matches!(&first.item, RewardItem::Extension(id) if credited_checks.contains(id)) {
        return Theft::Nothing;
    }
    // The gate re-rolls the first steal slot with an always-passing threshold.
    random.random::<u8>();
    if rewards.drops_suppressed {
        return Theft::Nothing;
    }
    let mut factor = i32::from(thief_level) + 40 - i32::from(recipient_level);
    if boosted && factor < 100 {
        factor = 100;
    }
    let scale = (factor << 9) / 100;
    for slot in &rewards.steals {
        if slot.rate.is_none_or(|rate| {
            let threshold = i32::from(rate) * scale / 256;
            i32::from(random.random::<u8>() & 0x3f) <= threshold
        }) {
            rewards.drops_suppressed = true;
            return Theft::Stolen(slot.item.clone());
        }
    }
    Theft::Failed
}
