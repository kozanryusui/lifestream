//! Shop page entity ownership lives here.
//!
//! Rendering constructs these handles with each page. Update systems use them
//! to replace content and move cursors without searching the ECS world.

use lifestream_ui::{handles::UiScreenHandle, window::UiWindowSurface};

use bevy::prelude::*;

/// Owns the shop page hierarchy and its common prompt text.
#[derive(Debug, Clone)]
pub(in crate::shop) struct ShopPageEntities {
    /// Root entity whose descendants contain the active page in logical UI space.
    pub(in crate::shop) root: UiScreenHandle,
    /// Mutable prompt text root owned by the page header.
    pub(super) prompt: Entity,
    /// Page-specific surfaces and content roots.
    pub(super) content: ShopPageContent,
}

/// Owns page-specific surfaces and replaceable content roots.
#[derive(Debug, Clone)]
pub(super) enum ShopPageContent {
    /// Root command page entities.
    Root(RootPageEntities),
    /// Buy page entities.
    Buy(BuyPageEntities),
    /// Sell-category page entities.
    SellCategory(SellCategoryPageEntities),
    /// Item Sell page entities.
    ItemSell(ItemSellPageEntities),
    /// Materia Sell page entities.
    MateriaSell(MateriaSellPageEntities),
}

/// Owns Root page cursor content.
#[derive(Debug, Clone, Copy)]
pub(super) struct RootPageEntities {
    /// Cursor content root positioned in window-local logical UI pixels.
    pub(super) cursor: Entity,
}

/// Owns Sell-category cursor content.
#[derive(Debug, Clone, Copy)]
pub(super) struct SellCategoryPageEntities {
    /// Cursor content root positioned in window-local logical UI pixels.
    pub(super) cursor: Entity,
}

/// Owns Buy page surfaces, replaceable groups, and optional modal content.
#[derive(Debug, Clone)]
pub(super) struct BuyPageEntities {
    /// Description window surface in logical UI pixels.
    pub(super) description_surface: UiWindowSurface,
    /// Offer-list window surface in logical UI pixels.
    pub(super) list_surface: UiWindowSurface,
    /// Gil and inventory-count window surface in logical UI pixels.
    pub(super) counts_surface: UiWindowSurface,
    /// Equipment-comparison window surface in logical UI pixels.
    pub(super) comparison_surface: UiWindowSurface,
    /// Selected-description content root.
    pub(super) description: Entity,
    /// Visible offer-row content root.
    pub(super) rows: Entity,
    /// Offer cursor content root.
    pub(super) cursor: Entity,
    /// Gil and inventory-count content root.
    pub(super) counts: Entity,
    /// Equipment-comparison content root.
    pub(super) comparison: Entity,
    /// Quantity and equipment modal entities while quantity selection is open.
    pub(super) modal: Option<BuyModalEntities>,
}

/// Owns Buy quantity and equipment modal entities.
#[derive(Debug, Clone)]
pub(super) struct BuyModalEntities {
    /// Root entity removed when quantity selection closes.
    pub(super) root: Entity,
    /// Quantity window surface in logical UI pixels.
    pub(super) quantity_surface: UiWindowSurface,
    /// Quantity-value content root.
    pub(super) quantity: Entity,
    /// Price of each selected item in gil.
    pub(super) unit_price: u32,
}

/// Owns Item Sell page surfaces, replaceable groups, and optional modal content.
#[derive(Debug, Clone)]
pub(super) struct ItemSellPageEntities {
    /// Inventory window surface in logical UI pixels.
    pub(super) surface: UiWindowSurface,
    /// Selected-description content root.
    pub(super) description: Entity,
    /// Visible inventory-row content root.
    pub(super) rows: Entity,
    /// Inventory cursor content root.
    pub(super) cursor: Entity,
    /// Sale quantity modal entities while quantity selection is open.
    pub(super) modal: Option<ItemSellModalEntities>,
}

/// Owns Item Sell quantity modal entities.
#[derive(Debug, Clone)]
pub(super) struct ItemSellModalEntities {
    /// Quantity window root removed when quantity selection closes.
    pub(super) root: Entity,
    /// Quantity window surface in logical UI pixels.
    pub(super) surface: UiWindowSurface,
    /// Quantity-value content root.
    pub(super) quantity: Entity,
    /// Stable prices and inventory values shown while the modal remains open.
    pub(super) values: ItemSaleValues,
}

/// Stores resolved values displayed by the Item Sell quantity modal.
#[derive(Debug, Clone, Copy)]
pub(super) struct ItemSaleValues {
    /// Sale price of each selected item in gil.
    pub(super) unit_price: u32,
    /// Gil owned when the modal opens.
    pub(super) gil: u32,
    /// Selected item units in inventory when the modal opens.
    pub(super) owned: u32,
    /// Selected item units equipped by characters when the modal opens.
    pub(super) equipped: u32,
}

/// Owns Materia Sell page surfaces and replaceable groups.
#[derive(Debug, Clone)]
pub(super) struct MateriaSellPageEntities {
    /// Sale-summary window surface in logical UI pixels.
    pub(super) description_surface: UiWindowSurface,
    /// Selected-name window surface in logical UI pixels.
    pub(super) name_surface: UiWindowSurface,
    /// Materia-detail window surface in logical UI pixels.
    pub(super) detail_surface: UiWindowSurface,
    /// Inventory window surface in logical UI pixels.
    pub(super) inventory_surface: UiWindowSurface,
    /// Sale-summary content root.
    pub(super) description: Entity,
    /// Selected-name content root.
    pub(super) name: Entity,
    /// Materia-detail content root.
    pub(super) detail: Entity,
    /// Visible inventory-row content root.
    pub(super) rows: Entity,
    /// Inventory cursor content root.
    pub(super) cursor: Entity,
}
