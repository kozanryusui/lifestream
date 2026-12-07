//! Materia redraw scopes live here.
//!
//! Input maps the active focus to a content group. The renderer replaces that
//! group while retaining content owned by unaffected windows.

use super::super::state::MateriaMenuFocus;

/// Selects the content groups replaced after Materia input changes focus or data.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum MateriaViewChange {
    /// Replaces normal-screen character, selection, and stock content.
    Normal,
    /// Replaces normal-screen content and its active modal overlay.
    NormalOverlay,
    /// Replaces stock selection and materia detail content.
    Stock,
    /// Replaces materia detail content and its active modal overlay.
    Overlay,
    /// Replaces the Check grid and selected-materia detail content.
    Check,
    /// Replaces the selected ability, description, and status content.
    Abilities,
    /// Replaces the Exchange character, stock, and selection content.
    Exchange,
}

impl MateriaViewChange {
    /// Returns the content group owned by the active [`MateriaMenuFocus`].
    pub(crate) fn for_focus(focus: &MateriaMenuFocus) -> Self {
        match focus {
            MateriaMenuFocus::Sockets(_) | MateriaMenuFocus::Header(_) => Self::Normal,
            MateriaMenuFocus::Stock { .. } | MateriaMenuFocus::Trash { .. } => Self::Stock,
            MateriaMenuFocus::Arrange { .. } => Self::NormalOverlay,
            MateriaMenuFocus::TrashConfirm { .. } => Self::Overlay,
            MateriaMenuFocus::Check { .. } => Self::Check,
            MateriaMenuFocus::Abilities { .. } => Self::Abilities,
            MateriaMenuFocus::Exchange(_) => Self::Exchange,
        }
    }
}
