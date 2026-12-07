//! Party drawing layers define screen-space depths independently of title windows.
//!
//! Window bands reserve ten Bevy UI Z units. Content offsets stay inside their
//! owning band; the host places transition overlays immediately below titles.

use lifestream_ui::window::UiWindowId;

/// Selects a screen-space drawing plane in Bevy UI Z units.
pub(crate) enum PartyLayer {
    /// Settings labels above the main body window.
    Settings,
    /// Ability text above body chrome.
    BodyText,
    /// Inventory text above the party-summary panel.
    PanelText,
    /// Recipient hand above the party panel's portraits and text.
    PanelCursor,
    /// Character details and equipment selectors above stacked panels.
    Foreground,
    /// Materia hand above the header sockets and the Check and Arrange labels.
    MateriaCursor,
    /// Latched materia source hand immediately behind the active materia hand.
    SourceCursor,
    /// Recipient hand above the target popup's portraits and text.
    TargetCursor,
    /// Category hand above category windows and below the title.
    CategoryCursor,
}

impl PartyLayer {
    /// Resolves the drawing plane from window bands without a title handle.
    pub(crate) fn z(&self) -> f32 {
        // Window portraits inherit content-root Z=3 plus local Z=5. Cursor
        // Z=9 leaves its shadow at 8.9 above portraits and below the next band.
        let (depth, offset) = match self {
            Self::Settings => (4, 4.0),
            Self::BodyText => (4, 9.0),
            Self::PanelText => (5, 5.0),
            Self::PanelCursor => (5, 9.0),
            Self::Foreground => (5, 9.0),
            Self::MateriaCursor => (6, 9.0),
            Self::SourceCursor => (6, 8.9),
            Self::TargetCursor => (6, 9.0),
            Self::CategoryCursor => (7, 5.0),
        };
        UiWindowId::Party { depth }.z_position() + offset
    }
}
