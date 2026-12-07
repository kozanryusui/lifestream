//! Normalizes action targeting controls into recipient-selection policies.
//!
//! Record projection preserves selection scope and the actor-relative default
//! side. Gameplay combines these policies with live roster eligibility, saved
//! selection and formation reachability.

use crate::kernel::kernel1::types::TargetFlags;

/// Chooses the default recipient side relative to the acting actor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetSide {
    /// Defaults to the acting actor's allies.
    Allies,
    /// Defaults to the acting actor's opponents.
    Opponents,
}

/// Chooses the recipient-selection scope declared by an action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetScope {
    /// Reduces eligible selection to a recipient.
    Individual,
    /// Expands selection across the eligible side and formation row groups.
    Group,
}

/// Retains side and scope controls for ordinary recipient selection.
#[derive(Clone, Debug)]
pub struct TargetSelection {
    /// Definition-selected default side relative to the acting actor.
    pub side: TargetSide,
    /// Definition-selected scope before runtime repeat and selection overrides.
    pub scope: TargetScope,
    /// Definition permission for player recipient selection.
    pub player_selection: bool,
    /// Definition permission for changing individual/group selection.
    pub toggle_scope: bool,
    /// Definition restriction to the default side.
    pub forced_side: bool,
    /// Definition range restriction; eligibility uses it when forced side is false.
    pub short_range: bool,
    /// Definition random-selection flag consumed by amount and recipient policies.
    pub random: bool,
}

/// Selects the action's recipient policy before live roster filtering.
#[derive(Clone, Debug)]
pub enum TargetDefinition {
    /// Target byte zero selects the acting actor.
    SelfOnly,
    /// Target bit 0x40 selects all living targetable actors.
    AllLiving {
        /// Target bit 0x80: each scan strikes a random actor of the set instead of every actor.
        random: bool,
    },
    /// Retains ordinary selection controls from the definition.
    Selection(
        /// Definition-owned side, scope and selection permissions.
        TargetSelection,
    ),
}

impl From<&TargetFlags> for TargetDefinition {
    /// Normalizes self, all-living and ordinary selection branches.
    fn from(flags: &TargetFlags) -> Self {
        if flags.flag_byte == 0 {
            return Self::SelfOnly;
        }
        if flags.select_all {
            return Self::AllLiving {
                random: flags.random,
            };
        }
        Self::Selection(TargetSelection {
            side: if flags.select_enemies {
                TargetSide::Opponents
            } else {
                TargetSide::Allies
            },
            scope: if flags.select_row {
                TargetScope::Group
            } else {
                TargetScope::Individual
            },
            player_selection: flags.selection_enabled,
            toggle_scope: flags.can_toggle_single_multi,
            forced_side: flags.forced_side,
            short_range: flags.short_range,
            random: flags.random,
        })
    }
}
