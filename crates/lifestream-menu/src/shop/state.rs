//! Shop interaction and selector state lives here.
//!
//! The resource owns the active screen, stable selection indices, scroll
//! offsets, quantities, and initial-render flag. Catalog, inventory, input
//! repeat, and UI entities remain owned by their respective modules.

use crate::widgets::ScrollList;
use bevy::prelude::*;

/// Active shop page and its optional quantity modal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ShopScreen {
    /// Root Buy, Sell, and Exit commands.
    Root,
    /// Shop offer list with optional purchase quantity selection.
    Buy {
        /// Whether the purchase quantity modal is open.
        quantity_open: bool,
    },
    /// Two-column normal-item inventory with optional sale quantity selection.
    ItemSell {
        /// Whether the sale quantity modal is open.
        quantity_open: bool,
    },
    /// Materia inventory and detail view.
    MateriaSell,
    /// Item or Materia sale category.
    SellCategory,
}

impl ShopScreen {
    /// Returns whether two interaction states belong to the same active page.
    pub(super) fn same_page(&self, other: &Self) -> bool {
        matches!(
            (self, other),
            (Self::Root, Self::Root)
                | (Self::Buy { .. }, Self::Buy { .. })
                | (Self::ItemSell { .. }, Self::ItemSell { .. })
                | (Self::MateriaSell, Self::MateriaSell)
                | (Self::SellCategory, Self::SellCategory)
        )
    }

    /// Returns whether the active page owns an open quantity modal.
    pub(super) fn quantity_open(&self) -> bool {
        matches!(
            self,
            Self::Buy {
                quantity_open: true
            } | Self::ItemSell {
                quantity_open: true
            }
        )
    }
}

/// Mutable state for an active shop session.
#[derive(Resource, Debug, Clone)]
pub(crate) struct ShopState {
    /// Active interaction screen.
    pub(super) screen: ShopScreen,
    /// Selected Root command in `0..=2`.
    pub(super) root_column: usize,
    /// Selected Buy offer and first visible offer.
    pub(super) buy: ScrollList,
    /// Selected normal-item inventory slot and first visible row.
    pub(super) item_sell: ScrollList,
    /// Selected materia inventory slot and first visible slot.
    pub(super) materia_sell: ScrollList,
    /// Selected Sell Category command in `0..=1`.
    pub(super) sell_category: usize,
    /// Quantity in item units for buy or sell confirmation.
    pub(super) quantity: u8,
    /// Portrait-highlight animation position in fixed menu frames.
    pub(super) portrait_frame: u32,
}

impl ShopState {
    /// Creates a shop session at the Root command screen.
    pub(crate) fn new() -> Self {
        Self {
            screen: ShopScreen::Root,
            root_column: 0,
            buy: ScrollList::default(),
            item_sell: ScrollList::default(),
            materia_sell: ScrollList::default(),
            sell_category: 0,
            quantity: 1,
            portrait_frame: 0,
        }
    }

    /// Returns portrait-highlight grayscale intensity in normalized color units.
    pub(super) fn portrait_brightness(&self) -> f32 {
        let phase = self.portrait_frame & 0x7F;
        let triangle = if phase <= 0x3F {
            phase
        } else {
            0x7F_u32.saturating_sub(phase)
        };
        triangle.saturating_mul(4) as f32 / 255.0
    }
}
