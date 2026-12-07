//! Script-requested screens are constructed under the opaque menu overlay.
//!
//! Shop identifiers are validated before resources and entities are published.
//! The transition owner handles rejection by returning to field gameplay.

use super::{name_entry, party_select, shop, shop::ShopOpened, state::ScriptedMenu};
use crate::art::{MenuArt, MenuContext};
use lifestream_app::game::save::NativeSaveDirectory;
use lifestream_app::resource::ItemCatalog;
use lifestream_ui::LifestreamUi;

use bevy::prelude::*;
use lifestream_state::FF7Memory;
use log::warn;

/// Constructs the accepted screen or rejects a shop without a definition.
pub(super) fn spawn(
    art: &MenuArt,
    menu: &ScriptedMenu,
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    (shop_data, shop_extensions): (&shop::ShopData, &shop::ShopExtensions),
    catalog: &ItemCatalog,
    memory: &FF7Memory,
    directory: &NativeSaveDirectory,
) -> bool {
    match menu {
        ScriptedMenu::Save => super::save_browser::open_save(
            commands,
            ui,
            memory.window_corner_colors(),
            directory,
            true,
        ),
        ScriptedMenu::PartySelect { mode } => {
            let state = party_select::PartySelectState::new(memory, Some(mode.clone()));
            let mounted = party_select::spawn(
                &mut MenuContext { art, commands, ui },
                &state,
                memory,
                catalog,
            );
            commands.insert_resource(state);
            commands.insert_resource(mounted);
        }
        ScriptedMenu::NameEntry { target } => {
            let state = name_entry::NameEntryState::new(
                target.clone(),
                &ui.text.game.name_entry,
                &ui.text.language,
            );
            name_entry::spawn_name_entry_ui(commands, ui, &state);
            commands.insert_resource(state);
        }
        ScriptedMenu::Shop { shop_id } => {
            let Some(active_shop) = shop_data.activate(*shop_id, &ui.text, Some(shop_extensions))
            else {
                warn!("Shop request {shop_id} has no embedded definition");
                return false;
            };
            let state = shop::ShopState::new();
            let shop_ui = shop::spawn_shop_screen(
                &mut MenuContext { art, commands, ui },
                &state,
                &active_shop,
                catalog,
                memory,
            );
            commands.insert_resource(shop_ui);
            commands.insert_resource(state);
            commands.insert_resource(active_shop);
            let shop = *shop_id;
            commands.queue(move |world: &mut World| {
                world.write_message(ShopOpened { shop });
            });
        }
    }
    true
}
