//! Item screen handles own entities and clipped materials until screen replacement.

use super::state::{ArrangeChoice, ItemFocus};
use crate::party::region::Region;
use bevy::prelude::*;
use lifestream_ui::LifestreamUi;
use lifestream_ui::{
    canvas::UiCanvas,
    handles::{UiClippedTextStyle, UiCursorHandle, UiScreenHandle, UiWindowHandle},
};
use std::mem::Discriminant;

/// Retains Item drawing resources for input, animation, and cleanup.
#[derive(Debug)]
pub(crate) struct ItemMenuUi {
    /// Transaction revision invalidating memory-derived drawing regions.
    pub(super) revision: u64,
    /// Character transaction revision used by retained party summaries.
    pub(super) party_revision: u64,

    /// Party summaries keyed by tab visibility and transaction revision.
    pub(super) party: Region<(bool, u64)>,
    /// Tab labels keyed by the selected tab.
    pub(super) tabs: Region<usize>,
    /// Inventory rows keyed by tab, viewport, scroll offset, and revision.
    pub(super) rows: Region<(usize, usize, i32, u64)>,
    /// Description and selectors keyed by focus, selection, and transaction revision.
    pub(super) selection: Region<SelectionKey>,
    /// Message geometry keyed by message ID and animation phase.
    pub(super) message: Region<(usize, u8)>,

    /// Screen root owning windows and replaceable content.
    pub(crate) screen: UiScreenHandle,
    /// Command window retained above party transitions.
    pub(crate) command: UiWindowHandle,
    /// White text clipped to the inventory viewport.
    pub(crate) available_text: UiClippedTextStyle,
    /// Gray text clipped to the inventory viewport.
    pub(crate) disabled_text: UiClippedTextStyle,

    /// Screen canvas used for cursor animation.
    pub(super) canvas: UiCanvas,
    /// Tab cursor that blinks in nested selectors.
    pub(super) tab_cursor: Option<UiCursorHandle>,
    /// Inventory cursor that blinks while choosing recipients.
    pub(super) list_cursor: Option<UiCursorHandle>,
    /// Target cursor that cycles for party effects.
    pub(super) target_cursor: Option<UiCursorHandle>,
    /// Latched swap-source cursor, present when it intersects the viewport.
    pub(super) swap_cursor: Option<UiCursorHandle>,
}

impl ItemMenuUi {
    /// Releases screen-owned materials and entities after the host hides this screen.
    pub(crate) fn unmount(&self, commands: &mut Commands, ui: &mut LifestreamUi) {
        ui.remove_clipped_text_style(&self.available_text);
        ui.remove_clipped_text_style(&self.disabled_text);
        commands.entity(self.screen.root).despawn();
    }
}

/// Captures selection inputs independently of inventory row contents.
#[derive(Debug, PartialEq)]
pub(super) struct SelectionKey {
    /// Active selector variant; item identity changes also invalidate the revision.
    pub(super) focus: Discriminant<ItemFocus>,
    /// Selected inventory or key-item cell in row-major order.
    pub(super) selected: usize,
    /// First visible row in the selected list.
    pub(super) first: usize,
    /// Selected recipient row in active-party order.
    pub(super) target: usize,
    /// Selected arrangement policy owned by the Item state.
    pub(super) arrange: ArrangeChoice,
    /// Latched inventory position for manual exchange.
    pub(super) swap_source: Option<usize>,
    /// Signed scroll phase in native 60 Hz frames.
    pub(super) offset: i32,
    /// Transaction revision used for description refresh.
    pub(super) revision: u64,
}
