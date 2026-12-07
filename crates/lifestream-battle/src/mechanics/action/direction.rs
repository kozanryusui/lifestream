//! Computes logical facing changes for physical hit accuracy and damage.
//!
//! Formation setup initializes actor-facing flags. Physical resolution commits
//! acting facing before its roll and recipient facing after successful accuracy.
//! Model orientation remains under presentation ownership.

use super::target::FormationGroup;
use crate::combatant::state::ActorFlags;

/// Retains recipient-facing work until physical accuracy decides its lifetime.
pub(super) struct DirectionalHit {
    /// Back-hit decision enabling forced accuracy and directional damage.
    pub back_hit: bool,
    /// Recipient-facing toggle committed only when physical accuracy succeeds.
    pub turn_target: bool,
}

/// Adjusts acting facing and computes a prospective recipient turn.
pub(super) fn prepare(
    source_flags: &mut ActorFlags,
    source_group: &FormationGroup,
    target_flags: &ActorFlags,
    target_group: &FormationGroup,
) -> DirectionalHit {
    if matches!(source_group, FormationGroup::Center) {
        match target_group {
            FormationGroup::FirstOuter => source_flags.facing = true,
            FormationGroup::SecondOuter => source_flags.facing = false,
            FormationGroup::Center => {}
        }
    }
    let back_hit = source_group != target_group && source_flags.facing == target_flags.facing;
    DirectionalHit {
        back_hit,
        turn_target: back_hit,
    }
}
