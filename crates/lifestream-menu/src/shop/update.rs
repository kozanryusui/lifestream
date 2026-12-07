//! Shop UI update dispatch lives here.
//!
//! The update system consumes interaction results after shop input. It
//! updates page content or replaces the page when the interaction mode
//! changes.

use super::{
    data::ActiveShop,
    render::{spawn_shop_ui, update_shop_ui, ShopUiEntities, ShopUpdateData},
    state::ShopState,
};
use crate::art::{MenuArt, MenuContext};
use lifestream_app::game::GameMemory;
use lifestream_app::resource::ItemCatalog;
use lifestream_ui::LifestreamUi;

use bevy::{ecs::message::MessageReader, prelude::*};

/// Requests a visible shop update after an interaction changes state.
#[derive(Message, Debug, Clone)]
pub(crate) struct ShopUiUpdate {
    /// Shop state before the interaction.
    pub(super) previous: ShopState,
    /// Whether the interaction changed inventory or gil values.
    pub(super) inventory_changed: bool,
}

/// Applies shop interaction results to the active shop screen.
pub(crate) fn shop_update_ui(
    art: Res<MenuArt>,
    mut commands: Commands,
    mut updates: MessageReader<ShopUiUpdate>,
    state: Res<ShopState>,
    active_shop: Res<ActiveShop>,
    catalog: Res<ItemCatalog>,
    memory: Res<GameMemory>,
    mut ui: LifestreamUi,
    mut ui_entities: ResMut<ShopUiEntities>,
    mut transforms: Query<&mut Transform>,
) {
    for update in updates.read() {
        if update.previous.screen.same_page(&state.screen) {
            update_shop_ui(
                &mut MenuContext {
                    art: &art,
                    commands: &mut commands,
                    ui: &mut ui,
                },
                &mut ui_entities.page,
                &ShopUpdateData {
                    previous: &update.previous,
                    state: &state,
                    active_shop: &active_shop,
                    catalog: &catalog,
                    memory: &memory.memory,
                    inventory_changed: update.inventory_changed,
                },
                &mut transforms,
            );
            continue;
        }
        commands.entity(ui_entities.page.root.root).despawn();
        ui_entities.page = spawn_shop_ui(
            &mut MenuContext {
                art: &art,
                commands: &mut commands,
                ui: &mut ui,
            },
            &ui_entities.screen,
            &state,
            &active_shop,
            &catalog,
            &memory.memory,
        );
    }
}
