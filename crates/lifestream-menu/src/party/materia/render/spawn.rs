//! Materia screen window and cursor construction lives here.

use super::{effects::ENEMY_SKILL_CLIP, handles::MateriaMenuUi, refresh};
use crate::art::MenuContext;
use crate::party::layers::PartyLayer;
use crate::party::materia::{layout, state::MateriaMenuState};
use lifestream_app::resource::ItemCatalog;
use lifestream_ui::{
    canvas::UiCanvas,
    draw::UiDrawTarget,
    handles::{UiScreenHandle, UiWindowHandle},
    resources::FontColor,
    window::UiWindowId,
    LifestreamUi, UiPointHighRes, WindowMode,
};

use bevy::prelude::*;
use lifestream_formats::WindowCornerColors;
use lifestream_state::FF7Memory;

/// Spawns the Materia screen at settled geometry.
pub(crate) fn spawn(
    ctx: &mut MenuContext,
    state: &MateriaMenuState,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
) -> MateriaMenuUi {
    let screen = ctx.ui.spawn_screen(ctx.commands, ());
    let colors = memory.window_corner_colors();
    let header = window(
        ctx.commands,
        ctx.ui,
        &screen,
        5,
        layout::header_rect(),
        colors,
    );
    let description = window(
        ctx.commands,
        ctx.ui,
        &screen,
        4,
        layout::description_rect(),
        colors,
    );
    let detail = window(
        ctx.commands,
        ctx.ui,
        &screen,
        3,
        layout::detail_rect(),
        colors,
    );
    let stock = window(
        ctx.commands,
        ctx.ui,
        &screen,
        2,
        layout::stock_rect(),
        colors,
    );
    let command = window(
        ctx.commands,
        ctx.ui,
        &screen,
        6,
        layout::command_rect(),
        colors,
    );
    let ability_list = window(
        ctx.commands,
        ctx.ui,
        &screen,
        7,
        layout::ability_list_rect(),
        colors,
    );
    let ability_status = window(
        ctx.commands,
        ctx.ui,
        &screen,
        7,
        layout::ability_status_rect(),
        colors,
    );
    let exchange_selected = window(
        ctx.commands,
        ctx.ui,
        &screen,
        5,
        layout::exchange_selected_rect(),
        colors,
    );
    let exchange_description = window(
        ctx.commands,
        ctx.ui,
        &screen,
        4,
        layout::exchange_description_rect(),
        colors,
    );
    let exchange_characters = window(
        ctx.commands,
        ctx.ui,
        &screen,
        3,
        layout::exchange_characters_rect(),
        colors,
    );
    let exchange_stock = window(
        ctx.commands,
        ctx.ui,
        &screen,
        2,
        layout::exchange_stock_rect(),
        colors,
    );
    let arrange_popup = window(
        ctx.commands,
        ctx.ui,
        &screen,
        7,
        layout::arrange_popup_rect(),
        colors,
    );
    let trash_confirmation = window(
        ctx.commands,
        ctx.ui,
        &screen,
        8,
        layout::trash_confirmation_rect(),
        colors,
    );
    ctx.ui.label(
        ctx.commands,
        &command.surface,
        ctx.ui.text.game.menu.commands.materia,
        FontColor::White,
        UiPointHighRes::new(32, 13),
        5.0,
        1.0,
    );
    let cursor_canvas =
        UiCanvas::new_child(command.surface.render_layers().clone(), 240.0, screen.root);
    let mut mounted = MateriaMenuUi {
        header_content: ctx.ui.spawn_content(ctx.commands, &header.surface),
        description_content: ctx.ui.spawn_content(ctx.commands, &description.surface),
        detail_content: ctx.ui.spawn_content(ctx.commands, &detail.surface),
        enemy_skill_text: ctx
            .ui
            .clipped_text_style(FontColor::White, ENEMY_SKILL_CLIP),
        enemy_skills: None,
        stock_content: ctx.ui.spawn_content(ctx.commands, &stock.surface),
        ability_list_content: ctx.ui.spawn_content(ctx.commands, &ability_list.surface),
        ability_status_content: ctx.ui.spawn_content(ctx.commands, &ability_status.surface),
        exchange_selected_content: ctx
            .ui
            .spawn_content(ctx.commands, &exchange_selected.surface),
        exchange_description_content: ctx
            .ui
            .spawn_content(ctx.commands, &exchange_description.surface),
        exchange_characters_content: ctx
            .ui
            .spawn_content(ctx.commands, &exchange_characters.surface),
        exchange_stock_content: ctx.ui.spawn_content(ctx.commands, &exchange_stock.surface),
        arrange_popup_content: ctx.ui.spawn_content(ctx.commands, &arrange_popup.surface),
        trash_confirmation_content: ctx
            .ui
            .spawn_content(ctx.commands, &trash_confirmation.surface),
        cursor: ctx.ui.hand_cursor(
            ctx.commands,
            &cursor_canvas,
            (),
            layout::socket_cursor(0, 0),
            PartyLayer::MateriaCursor.z(),
        ),
        arrange_cursor: ctx.ui.hand_cursor(
            ctx.commands,
            &arrange_popup.surface,
            Visibility::Hidden,
            UiPointHighRes::new(-30, 11),
            5.0,
        ),
        ability_cursor: ctx.ui.hand_cursor(
            ctx.commands,
            &ability_list.surface,
            Visibility::Hidden,
            UiPointHighRes::new(-5, 17),
            5.0,
        ),
        trash_confirmation_cursor: ctx.ui.hand_cursor(
            ctx.commands,
            &trash_confirmation.surface,
            Visibility::Hidden,
            UiPointHighRes::new(53, 51),
            5.0,
        ),
        source_cursor: ctx.ui.hand_cursor(
            ctx.commands,
            &cursor_canvas,
            Visibility::Hidden,
            layout::socket_cursor(0, 0),
            PartyLayer::SourceCursor.z(),
        ),
        cursor_canvas,
        screen,
        header,
        description,
        detail,
        stock,
        command,
        ability_list,
        ability_status,
        exchange_selected,
        exchange_description,
        exchange_characters,
        exchange_stock,
        arrange_popup,
        trash_confirmation,
    };
    refresh::draw(ctx, &mut mounted, state, memory, catalog);
    mounted
}

/// Spawns a Materia window in a party-menu depth band.
fn window<R>(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    screen: &UiScreenHandle,
    depth: u8,
    rect: R,
    colors: &WindowCornerColors,
) -> UiWindowHandle
where
    R: lifestream_ui::geometry::UiRectCoordinates,
{
    ui.spawn_screen_window_with_colors(
        commands,
        screen,
        UiWindowId::Party { depth },
        rect,
        WindowMode::Normal,
        colors,
        (),
    )
}
