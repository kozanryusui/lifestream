//! Shuffles the shop stock and sells the shop checks.
//!
//! - **Stock:** with `shop_stock` set to Shuffled, every regular offer is
//!   replaced by a random offer of the same type (item, weapon, armor,
//!   accessory or materia) from every offer of that type in the original
//!   shops, once per shop. Mixed draws from every offer of every type, so a
//!   former materia shop can sell armor. The stock is drawn once per game from the seed
//!   (local games) or from the seed name and slot (Archipelago games) and kept
//!   in the save state, so a shared seed gives the same shops.
//! - **Withheld offers:** vanilla items that the game places as progression
//!   are sold nowhere: the original stock loses them and the shuffled stock
//!   never draws them.
//! - **Kept offers:** Mimett Greens stay in the shops that sell them in the
//!   original, the Chocobo Farm, and the shuffle never draws them elsewhere.
//!   The Contain materia check in Mideel takes them, and the logic counts on
//!   the farm shop.
//! - **Checks:** each shop location of the game is a check offer for
//!   [`CHECK_PRICE`] gil after the regular offers, named after its placed
//!   item. A bought offer checks its location; the placed item arrives after
//!   the shop closes, as from a battle check.

use crate::goal::session_options;
use crate::session::{PendingItem, RandomizerSession};
use crate::{RandomizerDefinition, SAVE_SECTION};

use anyhow::Result;
use bevy::prelude::{DetectChanges, Local, MessageReader, Res, ResMut};
use lifestream_app::game::GameMemory;
use lifestream_app::resource::{ItemId, MateriaId};
use lifestream_formats::common::text::{Field as FieldText, Text};
use lifestream_menu::{
    CheckOffer, ShopData, ShopExtensions, ShopOffer, ShopOfferBought, ShopOfferShown, ShopOpened,
};
use lifestream_randomizer_logic::definition::{Binding, Category, Definition, Effect};
use lifestream_randomizer_logic::generate::item_in_game;
use lifestream_randomizer_logic::logic::Logic;
use lifestream_randomizer_logic::rng::SeedRng;
use lifestream_randomizer_logic::rule::OptionValue;
use lifestream_randomizer_logic::save::{SaveState, StockOffer};
use lifestream_state::catalog::WIND_MATERIA;
use lifestream_state::{EquipmentCategory, EquipmentId};
use log::{error, info};
use std::collections::BTreeMap;

/// Price of a check offer in gil.
const CHECK_PRICE: u32 = 100;

/// Help text of a check offer.
const CHECK_DESCRIPTION: &str = "Sold once. Holds a randomizer check.";

/// Offers that keep their original slots in the shuffled stock: Mimett
/// Greens, item 64.
const KEPT_OFFERS: [StockOffer; 1] = [StockOffer::Item(64)];

/// Lists the offer types that the shuffle keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum OfferType {
    /// Items.
    Item,
    /// Weapons.
    Weapon,
    /// Armor.
    Armor,
    /// Accessories.
    Accessory,
    /// Materia.
    Materia,
}

/// Returns the save form and the type of an original offer; `None` for check offers.
fn stock_offer(offer: &ShopOffer) -> Option<(StockOffer, OfferType)> {
    match offer {
        ShopOffer::Item(id) => {
            let kind = match EquipmentId::from_inventory_item(id).map(|id| id.category()) {
                Some(EquipmentCategory::Weapon) => OfferType::Weapon,
                Some(EquipmentCategory::Armor) => OfferType::Armor,
                Some(EquipmentCategory::Accessory) => OfferType::Accessory,
                None => OfferType::Item,
            };
            Some((StockOffer::Item(id.raw()), kind))
        }
        ShopOffer::Materia(id) => Some((StockOffer::Materia(id.raw()), OfferType::Materia)),
        ShopOffer::Check(_) => None,
    }
}

/// Returns the seed of the stock draw: the game seed, or a hash of the
/// Archipelago seed name and slot.
fn stock_seed(state: &SaveState) -> u64 {
    // A fixed salt keeps the stock draw apart from the placement draw of the same seed.
    state.game_seed() ^ 0x5348_4f50_5354_4f43
}

/// Returns the offers that no shop sells: the vanilla items and materia that
/// the game places as progression items.
pub(crate) fn withheld_offers(
    definition: &Definition,
    session: &RandomizerSession,
) -> Result<Vec<StockOffer>> {
    let logic = Logic::new(definition)?;
    let options = session_options(&logic, session);
    let encounters = matches!(
        options.get("encounter_rate"),
        Some(OptionValue::Integer(1..))
    );
    let skill_checks =
        encounters && options.get("locations_enemy_skills") == Some(&OptionValue::Integer(1));
    let steals =
        encounters && options.get("locations_enemy_steals") == Some(&OptionValue::Integer(1));
    Ok(definition
        .items
        .iter()
        .filter(|item| {
            let needed_for_skill =
                skill_checks && matches!(item.key.as_str(), "manipulate" | "enemy_skill");
            (item.categories.contains(&Category::Progression)
                || needed_for_skill
                || (steals && item.key == "steal"))
                && item_in_game(&logic, &options, item)
        })
        .filter_map(|item| match &item.effect {
            Effect::Item(id) => Some(StockOffer::Item(*id)),
            Effect::ItemPack(pack) => Some(StockOffer::Item(pack.item)),
            Effect::Materia(id) => Some(StockOffer::Materia(*id)),
            _ => None,
        })
        .collect())
}

/// Returns the original stock of the shops that sell a withheld offer, without it.
fn original_stock(shops: &ShopData, withheld: &[StockOffer]) -> BTreeMap<u8, Vec<StockOffer>> {
    shops
        .original_offers()
        .filter_map(|(shop, offers)| {
            let stock: Vec<StockOffer> = offers
                .iter()
                .filter_map(stock_offer)
                .map(|(offer, _)| offer)
                .collect();
            stock.iter().any(|offer| withheld.contains(offer)).then(|| {
                (
                    shop,
                    stock
                        .into_iter()
                        .filter(|offer| !withheld.contains(offer))
                        .collect(),
                )
            })
        })
        .collect()
}

/// Draws the shuffled stock of every shop; `mixed` puts every type into one pool.
///
/// Withheld and kept offers stay out of the pools; a slot of a kept offer
/// keeps it, and a slot whose type has no other free offer keeps its original
/// offer, unless that one is withheld. `extra` adds offers that no shop has
/// in the original stock to the pools.
fn shuffled_stock(
    shops: &ShopData,
    seed: u64,
    mixed: bool,
    withheld: &[StockOffer],
    extra: &[(StockOffer, OfferType)],
) -> BTreeMap<u8, Vec<StockOffer>> {
    // With `mixed` every offer counts as an item, so all share one pool.
    let pool_of = |kind: OfferType| if mixed { OfferType::Item } else { kind };
    let mut pools: BTreeMap<OfferType, Vec<StockOffer>> = BTreeMap::new();
    let original = shops
        .original_offers()
        .flat_map(|(_, offers)| offers.iter().filter_map(stock_offer));
    for (offer, kind) in original.chain(extra.iter().copied()) {
        let pool = pools.entry(pool_of(kind)).or_default();
        if !pool.contains(&offer) && !withheld.contains(&offer) && !KEPT_OFFERS.contains(&offer) {
            pool.push(offer);
        }
    }
    let mut rng = SeedRng::new(seed);
    let mut stock = BTreeMap::new();
    for (shop, offers) in shops.original_offers() {
        let mut drawn: Vec<StockOffer> = Vec::new();
        for (original, kind) in offers.iter().filter_map(stock_offer) {
            let free: Vec<StockOffer> = pools
                .get(&pool_of(kind))
                .map(|pool| {
                    pool.iter()
                        .filter(|offer| !drawn.contains(offer))
                        .copied()
                        .collect()
                })
                .unwrap_or_default();
            // A type without another free offer keeps the original offer.
            let offer = if free.is_empty() || KEPT_OFFERS.contains(&original) {
                original
            } else {
                free[rng.below(free.len())]
            };
            if !withheld.contains(&offer) {
                drawn.push(offer);
            }
        }
        stock.insert(shop, drawn);
    }
    stock
}

/// Draws the shop stock once per game, when the session and the shop data exist.
pub(crate) fn draw_shop_stock(
    mut session: ResMut<RandomizerSession>,
    definition: Res<RandomizerDefinition>,
    shops: Option<Res<ShopData>>,
    mut memory: ResMut<GameMemory>,
) {
    if session.state.shop_stock.is_some() {
        return;
    }
    let Some(shops) = shops else {
        return;
    };
    let withheld = match withheld_offers(&definition.0, &session) {
        Ok(withheld) => withheld,
        Err(failure) => {
            error!("Randomizer rules: {failure:#}");
            return;
        }
    };
    // Extended items put the Wind materia into the shuffled shops.
    let extra = match session.state.option(&definition.0, "extended_items") {
        Some(OptionValue::Integer(1)) => {
            vec![(StockOffer::Materia(WIND_MATERIA), OfferType::Materia)]
        }
        _ => Vec::new(),
    };
    let stock = match session.state.option(&definition.0, "shop_stock") {
        Some(OptionValue::Text(mode)) if mode == "shuffled" || mode == "mixed" => shuffled_stock(
            &shops,
            stock_seed(&session.state),
            mode == "mixed",
            &withheld,
            &extra,
        ),
        _ => original_stock(&shops, &withheld),
    };
    info!("Randomizer shop stock drawn for {} shops", stock.len());
    session.state.shop_stock = Some(stock);
    if let Err(failure) = memory.memory.set_save_section(SAVE_SECTION, &session.state) {
        error!("Randomizer save section: {failure:#}");
    }
}

/// Returns the check offers of the shops, by shop id, in slot order.
fn check_offers(definition: &Definition, state: &SaveState) -> BTreeMap<u8, Vec<CheckOffer>> {
    let mut slots: BTreeMap<u8, Vec<(u8, CheckOffer)>> = BTreeMap::new();
    for location in &definition.locations {
        let Binding::Shop(slot) = &location.binding else {
            continue;
        };
        let Ok(shop) = u8::try_from(slot.shop) else {
            continue;
        };
        if !state.is_filled(location.id) {
            continue;
        }
        let name = state
            .placed_name(definition, location.id)
            .unwrap_or_else(|| "Nothing".to_string());
        slots.entry(shop).or_default().push((
            slot.slot,
            CheckOffer {
                id: location.id,
                name: Text::<FieldText>::from_str_lossy(name).text,
                description: Text::<FieldText>::from_str_lossy(CHECK_DESCRIPTION).text,
                price: CHECK_PRICE,
                sold: state.checked.contains(&location.id),
            },
        ));
    }
    slots
        .into_iter()
        .map(|(shop, mut offers)| {
            offers.sort_by_key(|(slot, _)| *slot);
            (shop, offers.into_iter().map(|(_, offer)| offer).collect())
        })
        .collect()
}

/// Keeps the shop extensions current with the session, and clears them when it ends.
pub(crate) fn sync_shops(
    session: Option<Res<RandomizerSession>>,
    definition: Res<RandomizerDefinition>,
    mut extensions: ResMut<ShopExtensions>,
    mut active: Local<bool>,
) {
    match &session {
        Some(session) if *active && !session.is_changed() => return,
        None if !*active => return,
        _ => {}
    }
    *active = session.is_some();
    *extensions = ShopExtensions::default();
    let Some(session) = session else {
        return;
    };
    for (shop, offers) in session.state.shop_stock.iter().flatten() {
        let offers = offers
            .iter()
            .filter_map(|offer| match offer {
                StockOffer::Item(id) => ItemId::new(*id).map(ShopOffer::Item),
                StockOffer::Materia(id) => MateriaId::new(*id).map(ShopOffer::Materia),
            })
            .collect();
        extensions.stock.insert(*shop, offers);
    }
    extensions.checks = check_offers(&definition.0, &session.state)
        .into_iter()
        .collect();
}

/// Records shops and visible offers for the tracker.
///
/// Runs while a session exists.
pub(crate) fn record_opened_shops(
    mut opened: MessageReader<ShopOpened>,
    mut shown: MessageReader<ShopOfferShown>,
    mut session: ResMut<RandomizerSession>,
    mut memory: ResMut<GameMemory>,
) {
    let mut changed = false;
    for ShopOpened { shop } in opened.read() {
        changed |= session.state.visited_shops.insert(*shop);
    }
    for row in shown.read() {
        changed |= session.state.seen_offers.insert(row.offer);
    }
    if changed {
        if let Err(failure) = memory.memory.set_save_section(SAVE_SECTION, &session.state) {
            error!("Randomizer save section: {failure:#}");
        }
    }
}

/// Checks the locations of bought check offers and queues their placed items.
pub(crate) fn handle_bought_offers(
    mut bought: MessageReader<ShopOfferBought>,
    mut session: ResMut<RandomizerSession>,
    mut memory: ResMut<GameMemory>,
) {
    for offer in bought.read() {
        let location = offer.offer;
        if !session.state.checked.insert(location) {
            continue;
        }
        info!("Randomizer shop location {location} is checked");
        if let Some(item) = session.state.placement.get(&location).copied() {
            session.pending.push_back(PendingItem {
                item,
                sender: None,
                index: None,
            });
        }
        if let Err(failure) = memory.memory.set_save_section(SAVE_SECTION, &session.state) {
            error!("Randomizer save section: {failure:#}");
        }
    }
}
