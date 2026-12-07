//! Materia focus handlers report refresh and transition effects here.

/// Describes the effect of a Materia input dispatch.
pub(super) enum MateriaInputOutcome {
    /// Leaves focus and rendered content unchanged.
    Unchanged,
    /// Rebuilds selection-dependent screen content.
    Refresh,
    /// Returns from Exchange to the Arrange popup.
    CloseExchange,
    /// Starts the Materia-to-Main transition.
    ToMain,
    /// Starts the Materia-to-Equip transition.
    ToEquip,
}
