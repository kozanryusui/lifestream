//! Embedded shop definitions live here.
//!
//! Required-resource loading parses the committed JSON once, converts offer
//! identifiers into catalog types, validates all fixed counts, and inserts the
//! owned [`ShopData`] resource. The menu transition clones a selected
//! [`ActiveShop`] configuration after the field screen reaches black.
//!
//! Plugins change shops through [`ShopExtensions`]: a replacement stock and
//! check offers per shop. A bought check offer writes [`ShopOfferBought`]
//! instead of adding an item. Vanilla leaves the extensions empty.

use lifestream_app::resource::{ItemCatalog, ItemId, MateriaId};
use lifestream_app::state::{AppLoadSystems, AppState};
use lifestream_localization::{game::GameText, Localization};

use anyhow::anyhow;
use bevy::prelude::*;
use lifestream_formats::common::text::Character;
use log::info;
use serde::Deserialize;
use std::collections::HashMap;

/// Embedded shop-specific runtime source.
const SHOP_DATA_JSON: &str = include_str!("shop_data.json");

/// Runtime shop definitions.
#[derive(Resource, Deserialize)]
pub struct ShopData {
    /// Shop definitions in field shop-identifier order.
    pub(super) shops: Vec<ShopDefinition>,
}

impl ShopData {
    /// Creates session configuration for `shop_id` when its definition exists.
    ///
    /// A replacement stock of the extensions takes the place of the offers;
    /// the check offers follow them.
    pub(crate) fn activate(
        &self,
        shop_id: u8,
        text: &Localization,
        extensions: Option<&ShopExtensions>,
    ) -> Option<ActiveShop> {
        let mut definition = self.shops.get(usize::from(shop_id)).cloned()?;
        if let Some(extensions) = extensions {
            if let Some(stock) = extensions.stock.get(&shop_id) {
                definition.offers = stock.clone();
            }
            if let Some(checks) = extensions.checks.get(&shop_id) {
                definition
                    .offers
                    .extend(checks.iter().cloned().map(ShopOffer::Check));
            }
        }
        Some(ActiveShop {
            shop_id,
            definition,
            text: text.game,
            bought: Vec::new(),
        })
    }

    /// Returns the original offers of every shop, by shop id.
    pub fn original_offers(&self) -> impl Iterator<Item = (u8, &[ShopOffer])> {
        self.shops
            .iter()
            .enumerate()
            .filter_map(|(id, shop)| Some((u8::try_from(id).ok()?, shop.offers.as_slice())))
    }
}

/// Holds the shop changes of other plugins.
///
/// The owner keeps it current, for example from a randomizer session; the
/// shop reads it when it opens. Empty in vanilla.
#[derive(Resource, Debug, Clone, Default)]
pub struct ShopExtensions {
    /// Offers that replace the original offers of a shop, by shop id.
    pub stock: HashMap<u8, Vec<ShopOffer>>,
    /// Single-purchase check offers after the offers of a shop, by shop id.
    pub checks: HashMap<u8, Vec<CheckOffer>>,
}

/// Describes a single-purchase offer whose purchase reports to its owner.
///
/// Buying it takes the gil and writes [`ShopOfferBought`]; no item enters
/// the inventory.
#[derive(Debug, Clone, PartialEq)]
pub struct CheckOffer {
    /// Id that [`ShopOfferBought`] reports, chosen by the owner.
    pub id: u32,
    /// Name in the offer row.
    pub name: Vec<Character>,
    /// Text in the help window while the offer is selected.
    pub description: Vec<Character>,
    /// Price in gil.
    pub price: u32,
    /// Whether the offer was bought; a sold offer shows in gray and cannot be bought.
    pub sold: bool,
}

/// Reports a bought check offer.
///
/// The shop writes it in the update of the purchase; the owner of the offer
/// reads it.
#[derive(Message, Debug, Clone, Copy)]
pub struct ShopOfferBought {
    /// Field shop id.
    pub shop: u8,
    /// [`CheckOffer::id`] of the offer.
    pub offer: u32,
}

/// Reports a check row drawn in the Buy window.
///
/// The tracker records the id in the current game. Redraws can repeat it.
#[derive(Message, Debug, Clone, Copy)]
pub struct ShopOfferShown {
    /// Location id from [`CheckOffer::id`].
    pub offer: u32,
}

/// Reports that a shop window opened.
///
/// The menu writes it when the field script opens the shop; plugins read it,
/// for example to list the visited shops.
#[derive(Message, Debug, Clone, Copy)]
pub struct ShopOpened {
    /// Field shop id.
    pub shop: u8,
}

/// Owns the definition and presentation text for the active shop session.
#[derive(Resource, Clone)]
pub(crate) struct ActiveShop {
    /// Selected shop title and offers in display order.
    pub(super) definition: ShopDefinition,
    /// Text that the session latches when the shop opens.
    pub(super) text: &'static GameText,
    /// Field shop id.
    pub(super) shop_id: u8,
    /// Ids of check offers bought in this update; the input system reports them.
    pub(super) bought: Vec<u32>,
}

/// Runtime shop definition.
#[derive(Debug, Clone, Deserialize)]
pub(super) struct ShopDefinition {
    /// Index into the shop titles of [`GameText`].
    pub(super) title: usize,
    /// Active offers in renderer display order.
    pub(super) offers: Vec<ShopOffer>,
}

/// Typed object offered by a shop.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShopOffer {
    /// Unified normal-item catalog identity.
    Item(ItemId),
    /// Materia catalog identity.
    Materia(MateriaId),
    /// Check offer of [`ShopExtensions`]; the shop data never holds it.
    #[serde(skip)]
    Check(CheckOffer),
}

/// Registers shop data loading during required-resource startup.
pub(super) fn register_shop_data(app: &mut App) {
    app.init_resource::<ShopExtensions>()
        .add_message::<ShopOfferBought>()
        .add_message::<ShopOpened>()
        .add_message::<ShopOfferShown>()
        .add_systems(
            OnEnter(AppState::LoadRequiredResources),
            load_shop_data.in_set(AppLoadSystems::RequiredResources),
        )
        .add_systems(
            OnEnter(AppState::LoadOptionalResources),
            validate_shop_catalog.in_set(AppLoadSystems::OptionalResources),
        );
}

/// Parses and validates the embedded shop resource.
fn load_shop_data(mut commands: Commands) -> bevy::prelude::Result {
    let data: ShopData = serde_json::from_str(SHOP_DATA_JSON)?;
    commands.insert_resource(data);
    info!("Shop data loaded");
    Ok(())
}

/// Validates that every embedded offer resolves through the loaded item catalog.
fn validate_shop_catalog(data: Res<ShopData>, catalog: Res<ItemCatalog>) -> bevy::prelude::Result {
    for (shop_index, shop) in data.shops.iter().enumerate() {
        for offer in &shop.offers {
            let resolves = match offer {
                ShopOffer::Item(id) => catalog.item(id).is_some(),
                ShopOffer::Materia(id) => catalog.materia(id).is_some(),
                ShopOffer::Check(_) => true,
            };
            if !resolves {
                return Err(anyhow!("shop {shop_index} contains an unresolved offer").into());
            }
        }
    }
    Ok(())
}
