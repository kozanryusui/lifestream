//! Materia sale and detail rendering lives here.
//!
//! The materia page owns summary, name, detail, inventory, AP, ability, and
//! equipment-effect presentation for the selected typed materia instance.

use super::*;

/// Draws materia inventory, current definition, and AP sale detail.
pub(super) fn materia_sell(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    screen: &UiScreenHandle,
    state: &ShopState,
    data: &ActiveShop,
    catalog: &ItemCatalog,
    memory: &FF7Memory,
) -> MateriaSellPageEntities {
    let description = ui
        .spawn_screen_window(
            commands,
            screen,
            UiWindowId::Shop {
                depth: ShopWindowDepth::Middle.band(),
            },
            UiRectHighRes {
                x: 0,
                y: 51,
                width: 640,
                height: 94,
            },
            WindowMode::Normal,
            (),
        )
        .surface;
    let name = ui
        .spawn_screen_window(
            commands,
            screen,
            UiWindowId::Shop {
                depth: ShopWindowDepth::Middle.band(),
            },
            UiRectHighRes {
                x: 0,
                y: 145,
                width: 640,
                height: 51,
            },
            WindowMode::Normal,
            (),
        )
        .surface;
    let detail = ui
        .spawn_screen_window(
            commands,
            screen,
            UiWindowId::Shop {
                depth: ShopWindowDepth::Back.band(),
            },
            UiRectHighRes {
                x: 0,
                y: 189,
                width: 387,
                height: 291,
            },
            WindowMode::Normal,
            (),
        )
        .surface;
    let inventory = ui
        .spawn_screen_window(
            commands,
            screen,
            UiWindowId::Shop {
                depth: ShopWindowDepth::Rear.band(),
            },
            UiRectHighRes {
                x: 380,
                y: 189,
                width: 260,
                height: 291,
            },
            WindowMode::Normal,
            (),
        )
        .surface;
    let (description_content, name_content, detail_content) = spawn_materia_selection_content(
        commands,
        ui,
        &MateriaSelection {
            state,
            data,
            catalog,
            memory,
            description: &description,
            name: &name,
            detail: &detail,
        },
    );
    let start = state.materia_sell.first;
    let rows = spawn_materia_rows_content(commands, ui, &inventory, catalog, memory, start);
    let cursor = spawn_materia_cursor_content(commands, ui, &inventory, state, start);
    MateriaSellPageEntities {
        description_surface: description,
        name_surface: name,
        detail_surface: detail,
        inventory_surface: inventory,
        description: description_content,
        name: name_content,
        detail: detail_content,
        rows,
        cursor,
    }
}
