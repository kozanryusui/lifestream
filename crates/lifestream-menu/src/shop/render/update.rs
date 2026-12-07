//! Shop page update dispatch lives here.
//!
//! Interaction updates address page-owned entity handles. Page-specific
//! functions replace changed content roots and move cursor transforms while
//! leaving unrelated windows and effects unchanged.

use super::*;
use crate::art::MenuContext;
use lifestream_ui::geometry::UiDeltaCoordinates;
use lifestream_ui::resources::UiArtSet;

/// Borrows the domain values needed to update a shop page.
pub(crate) struct ShopUpdateData<'a> {
    /// Shop state before the interaction, in selector and inventory index units.
    pub(in crate::shop) previous: &'a ShopState,
    /// Shop state after the interaction, in selector and inventory index units.
    pub(in crate::shop) state: &'a ShopState,
    /// Selected definition and presentation text for the active shop session.
    pub(in crate::shop) active_shop: &'a ActiveShop,
    /// Item and materia definitions used by visible entries.
    pub(in crate::shop) catalog: &'a ItemCatalog,
    /// Character, inventory, materia, and gil values after the interaction.
    pub(in crate::shop) memory: &'a FF7Memory,
    /// Whether the interaction changed inventory or gil values.
    pub(in crate::shop) inventory_changed: bool,
}

/// Applies a same-page shop state change to existing entities.
pub(crate) fn update_shop_ui(
    ctx: &mut MenuContext,
    page: &mut ShopPageEntities,
    update: &ShopUpdateData<'_>,
    transforms: &mut Query<&mut Transform>,
) {
    match (
        &update.previous.screen,
        &update.state.screen,
        &mut page.content,
    ) {
        (ShopScreen::Root, ShopScreen::Root, ShopPageContent::Root(entities)) => {
            let selector =
                layout::root_selector(ctx.ui, &update.active_shop.text.shop.labels.root_commands);
            move_entity(
                transforms,
                entities.cursor,
                UiDeltaHighRes::new(
                    selector
                        .columns
                        .get(update.state.root_column)
                        .copied()
                        .unwrap_or(0)
                        - selector
                            .columns
                            .get(update.previous.root_column)
                            .copied()
                            .unwrap_or(0),
                    0,
                ),
            );
        }
        (ShopScreen::Buy { .. }, ShopScreen::Buy { .. }, ShopPageContent::Buy(entities)) => {
            update_buy(ctx, &page.root, page.prompt, entities, update, transforms)
        }
        (
            ShopScreen::SellCategory,
            ShopScreen::SellCategory,
            ShopPageContent::SellCategory(entities),
        ) => {
            let selector =
                layout::sell_selector(ctx.ui, &update.active_shop.text.shop.labels.sell_categories);
            move_entity(
                transforms,
                entities.cursor,
                UiDeltaHighRes::new(
                    selector
                        .columns
                        .get(update.state.sell_category)
                        .copied()
                        .unwrap_or(0)
                        - selector
                            .columns
                            .get(update.previous.sell_category)
                            .copied()
                            .unwrap_or(0),
                    0,
                ),
            );
        }
        (
            ShopScreen::ItemSell { .. },
            ShopScreen::ItemSell { .. },
            ShopPageContent::ItemSell(entities),
        ) => update_item_sell(
            ctx.commands,
            ctx.ui,
            &page.root,
            page.prompt,
            entities,
            update,
            transforms,
        ),
        (
            ShopScreen::MateriaSell,
            ShopScreen::MateriaSell,
            ShopPageContent::MateriaSell(entities),
        ) => update_materia_sell(ctx.commands, ctx.ui, entities, update, transforms),
        _ => {}
    }
}

/// Replaces the prompt text value.
pub(super) fn update_prompt(
    commands: &mut Commands,
    prompt: Entity,
    state: &ShopState,
    data: &ActiveShop,
) {
    commands.entity(prompt).insert(UiTextRun {
        text: Text::<FieldText>::from_str_lossy(prompt_text(state, data)),
        style: UiTextStyle {
            color: FontColor::White,
            kerning: TextKerning::Normal,
        },
        art: UiArtSet::High,
    });
}

/// Moves an entity by high-resolution UI pixel deltas converted to logical pixels.
pub(super) fn move_entity(
    transforms: &mut Query<&mut Transform>,
    entity: Entity,
    delta: UiDeltaHighRes,
) {
    if let Ok(mut transform) = transforms.get_mut(entity) {
        let (x, y) = delta.logical_delta();
        transform.translation.x += x;
        transform.translation.y -= y;
    }
}
