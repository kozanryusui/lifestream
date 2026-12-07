//! Extracted shop data mapping lives here.
//!
//! The mapper produces the exact schema deserialized by the runtime. Shop text
//! comes from `tools gen ui-text`, so a definition keeps only its title index.

use super::{
    executable::{ExecutableShopOffer, ShopExecutableData},
    schema::{ItemPricesJson, OfferJson, ShopDataJson, ShopJson},
};

use anyhow::Result;

/// Builds runtime-oriented shop and price resources from executable data.
pub(super) fn build_resources(
    extracted: ShopExecutableData,
) -> Result<(ShopDataJson, ItemPricesJson)> {
    let ShopExecutableData {
        shops: extracted_shops,
        item_prices,
        materia_prices,
    } = extracted;
    let shops = extracted_shops
        .into_iter()
        .map(|shop| ShopJson {
            title: shop.title_index,
            offers: shop
                .offers
                .into_iter()
                .map(|offer| match offer {
                    ExecutableShopOffer::Item(id) => OfferJson::Item(id),
                    ExecutableShopOffer::Materia(id) => OfferJson::Materia(id),
                })
                .collect(),
        })
        .collect();
    Ok((
        ShopDataJson { shops },
        ItemPricesJson {
            items: item_prices,
            materia: materia_prices,
        },
    ))
}
