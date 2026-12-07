//! Magic screen handles retain entity and clipped-material ownership.

use crate::party::region::Region;
use lifestream_ui::{
    canvas::UiCanvas,
    handles::{UiClippedTextStyle, UiCursorHandle, UiScreenHandle, UiWindowHandle},
    window::UiWindowSurface,
};

use bevy::prelude::*;
use lifestream_ui::LifestreamUi;

/// Owns Magic entities and clipped materials until the party transition removes them.
#[derive(Debug)]
pub(crate) struct MagicMenuUi {
    /// Transaction revision invalidating memory-derived drawing regions.
    pub(super) revision: u64,

    /// Character summary keyed by party slot and transaction revision.
    pub(super) header: Region<(usize, u64)>,
    /// Category labels keyed by whether the root selector is active.
    pub(super) categories: Region<bool>,
    /// Command-window title content keyed by the displayed category.
    pub(super) title: Option<(usize, UiWindowSurface)>,
    /// Ability rows keyed by category, viewport, scroll offset, and revision.
    pub(super) rows: Region<(usize, usize, i32, u64)>,
    /// Ability details keyed by category, selection, and revision.
    pub(super) details: Region<(usize, usize, u64)>,
    /// Recipient summaries keyed by the transaction revision.
    pub(super) targets: Region<u64>,
    /// Message geometry keyed by animation phase.
    pub(super) message: Region<u8>,
    /// Root selector hand retained while categories are visible.
    pub(super) category_cursor: Option<UiCursorHandle>,

    /// Root owning all windows, labels, cursors, and gauges.
    pub(crate) screen: UiScreenHandle,
    /// Collapsed title retained above the parent fade overlay.
    pub(crate) command: UiWindowHandle,
    /// White font material clipped to the ability list's viewport.
    pub(crate) available_text: UiClippedTextStyle,
    /// Gray font material clipped to the ability list's viewport.
    pub(crate) disabled_text: UiClippedTextStyle,

    /// Spell cursor that blinks while choosing recipients.
    pub(super) list_cursor: Option<UiCursorHandle>,
    /// Recipient cursor animated independently of content rebuilding.
    pub(super) target_cursor: Option<UiCursorHandle>,
    /// Global canvas used by animated cursor positions.
    pub(super) canvas: UiCanvas,
}

impl MagicMenuUi {
    /// Releases screen-owned materials and entities after the host hides this screen.
    pub(crate) fn unmount(&self, commands: &mut Commands, ui: &mut LifestreamUi) {
        ui.remove_clipped_text_style(&self.available_text);
        ui.remove_clipped_text_style(&self.disabled_text);
        commands.entity(self.screen.root).despawn();
    }
}
