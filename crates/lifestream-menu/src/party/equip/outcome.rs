//! Equip focus handlers report state and view changes here.
//!
//! Input modules return [`EquipInputOutcome`] without rebuilding UI content.
//! The Equip dispatcher applies focus changes and refreshes after focus-specific
//! input processing completes.

use super::{render::EquipViewChange, state::EquipMenuFocus};

/// Describes the effect of one Equip input dispatch.
#[derive(Debug)]
pub(super) enum EquipInputOutcome {
    /// Leaves focus and rendered content unchanged.
    Unchanged,
    /// Rebuilds the specified rendered content while retaining focus.
    Refresh(EquipViewChange),
    /// Replaces focus before rebuilding the specified rendered content.
    ChangeFocus {
        /// Focus active after the input action.
        focus: EquipMenuFocus,
        /// Rendered content invalidated by the focus change.
        refresh: EquipViewChange,
    },
    /// Leaves screen replacement to the active party transition.
    TransitionToMain,
    /// Starts the transition to Materia: Switch, or Cancel after a weapon or armor change.
    TransitionToMateria,
}
