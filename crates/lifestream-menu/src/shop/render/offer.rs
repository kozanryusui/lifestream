//! Shop-specific drawing primitives live here.
//!
//! Page renderers consume these helpers for icons, labels, cursors, scrollbars,
//! number-adjacent glyphs, windows, and beveled menu geometry.

use super::*;

use lifestream_formats::common::text::{Field as FieldText, Text};
use lifestream_ui::text::mutable::UiTextFit;

/// Right end of offer names in high-resolution window pixels; a six-digit
/// price starts right of it.
const NAME_END: i16 = 286;

/// Borrows a catalog definition resolved from a shop offer.
pub(super) enum ResolvedShopOffer<'a> {
    /// Normal-item, weapon, armor, or accessory definition.
    Item(&'a ItemDefinition),
    /// Materia definition.
    Materia(&'a MateriaDefinition),
    /// Check offer of the shop extensions.
    Check(&'a CheckOffer),
}

impl ResolvedShopOffer<'_> {
    /// Returns the kernel description displayed for the offer.
    pub(super) fn description(&self) -> &[Character] {
        match self {
            Self::Item(definition) => &definition.description,
            Self::Materia(definition) => &definition.description,
            Self::Check(check) => &check.description,
        }
    }

    /// Returns owned count, equipped count, and unit price.
    pub(super) fn values(&self, memory: &FF7Memory) -> (u32, u32, u32) {
        match self {
            Self::Check(check) => (0, 0, check.price),
            Self::Item(definition) => (
                u32::from(memory.item_count(definition.id.raw())),
                memory.equipped_item_count(definition.id.raw()),
                definition.price,
            ),
            Self::Materia(definition) => {
                let count = memory
                    .iter_party_materia()
                    .filter_map(Option::as_ref)
                    .filter(|materia| materia.id() == &definition.id)
                    .count() as u32;
                (
                    count,
                    memory.equipped_materia_count(definition.id.raw()),
                    definition.price,
                )
            }
        }
    }
}

/// Resolves an embedded shop offer through the item catalog.
pub(super) fn resolve_offer<'a>(
    offer: &'a ShopOffer,
    catalog: &'a ItemCatalog,
) -> Option<ResolvedShopOffer<'a>> {
    match offer {
        ShopOffer::Item(id) => catalog.item(id).map(ResolvedShopOffer::Item),
        ShopOffer::Materia(id) => catalog.materia(id).map(ResolvedShopOffer::Materia),
        ShopOffer::Check(check) => Some(ResolvedShopOffer::Check(check)),
    }
}

/// Resolves the offer selected by the Buy cursor.
pub(super) fn resolve_selected_offer<'a>(
    state: &ShopState,
    shop: &'a ShopDefinition,
    catalog: &'a ItemCatalog,
) -> Option<ResolvedShopOffer<'a>> {
    shop.offers
        .get(state.buy.selected)
        .and_then(|offer| resolve_offer(offer, catalog))
}

/// Returns selected-offer counts and price, or blank-page values when unresolved.
pub(super) fn selected_offer_values(
    state: &ShopState,
    shop: &ShopDefinition,
    catalog: &ItemCatalog,
    memory: &FF7Memory,
) -> (u32, u32, u32) {
    resolve_selected_offer(state, shop, catalog)
        .map(|offer| offer.values(memory))
        .unwrap_or((0, 0, 0))
}

/// Draws an offer row with its icon, name, and price.
///
/// Names that reach [`NAME_END`] narrow to fit, so the long names of check
/// offers stay clear of the price.
pub(super) fn draw_offer(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    surface: &UiWindowSurface,
    offer: &ResolvedShopOffer<'_>,
    y: i16,
) {
    let (name, color, name_x, price) = match offer {
        ResolvedShopOffer::Item(definition) => {
            item_icon(
                commands,
                ui,
                surface,
                definition,
                UiPointHighRes::new(43, y - 6),
            );
            (&definition.name, FontColor::White, 73, definition.price)
        }
        ResolvedShopOffer::Materia(definition) => {
            materia_icon(
                commands,
                ui,
                surface,
                definition,
                UiPointHighRes::new(43, y),
            );
            (&definition.name, FontColor::White, 67, definition.price)
        }
        // Check offers show in cyan, the check item color of the spoils
        // screen, and in gray once sold.
        ResolvedShopOffer::Check(check) => (
            &check.name,
            if check.sold {
                FontColor::Normal
            } else {
                FontColor::Cyan
            },
            73,
            check.price,
        ),
    };
    let mut text = Text::<FieldText>::new();
    text.text = name.clone();
    let label = ui.mutable_text(
        commands,
        surface,
        text,
        color,
        UiPointHighRes::new(name_x, y),
        CONTENT_Z,
        1.0,
    );
    // The fit takes logical pixels, half of the high-resolution pixels.
    commands.entity(label.root).insert(UiTextFit {
        max_width: f32::from(NAME_END - name_x) / 2.0,
    });
    ui.number(
        commands,
        surface,
        price,
        NumberFormat::digits(10),
        NumberColor::Normal,
        UiPointHighRes::new(260, y),
        CONTENT_Z,
    );
}

/// Draws a normal-item family icon from a window-local top-left point.
pub(super) fn item_icon(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    surface: &UiWindowSurface,
    definition: &ItemDefinition,
    point: UiPointHighRes,
) {
    let icon = ui.gui.shop_icons.item(&definition.id).clone();
    ui.atlas_sprite(commands, surface, &icon, point, CONTENT_Z);
}

/// Draws a category-colored materia orb from a window-local top-left point.
pub(super) fn materia_icon(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    surface: &UiWindowSurface,
    definition: &lifestream_app::resource::MateriaDefinition,
    point: UiPointHighRes,
) {
    let icon = ui.gui.materia.orb(&definition.category).clone();
    ui.atlas_sprite(commands, surface, &icon, point, CONTENT_Z);
}
