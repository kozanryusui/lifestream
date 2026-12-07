//! Serialized shop resource schema lives here.
//!
//! These output types match the embedded runtime JSON contract.

use serde::Serialize;

/// Serialized shop resource root.
#[derive(Serialize)]
pub(super) struct ShopDataJson {
    /// Shop definitions in field shop-identifier order.
    pub(super) shops: Vec<ShopJson>,
}

/// Serialized shop definition.
#[derive(Serialize)]
pub(super) struct ShopJson {
    /// Index into the shop titles of the localization crate.
    pub(super) title: u8,
    /// Active offers in display order.
    pub(super) offers: Vec<OfferJson>,
}

/// Serialized shop offer identity.
#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum OfferJson {
    /// Unified normal-item identifier.
    Item(
        /// Unified item identifier in `0x000..=0x13F`.
        u16,
    ),
    /// Materia identifier.
    Materia(
        /// Materia identifier in `0x00..=0x7F`.
        u8,
    ),
}

/// Serialized catalog price resource root.
#[derive(Serialize)]
pub(super) struct ItemPricesJson {
    /// Normal-item prices indexed by unified item identifier.
    pub(super) items: Vec<u32>,
    /// Materia prices indexed by materia identifier.
    pub(super) materia: Vec<u32>,
}
