//! Materia replaceable-content refresh and mode visibility live here.

use super::{
    ability_list, change::MateriaViewChange, cursor, detail, exchange, handles::MateriaMenuUi,
    header, inventory,
};
use crate::art::MenuContext;
use crate::party::materia::state::{MateriaMenuFocus, MateriaMenuState};
use lifestream_app::resource::ItemCatalog;

use bevy::prelude::*;
use lifestream_state::FF7Memory;

/// Replaces content affected by [`MateriaViewChange`] and synchronizes visibility.
pub fn refresh(
    ctx: &mut MenuContext,
    mounted: &mut MateriaMenuUi,
    state: &MateriaMenuState,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
    change: MateriaViewChange,
) {
    if matches!(
        change,
        MateriaViewChange::Normal | MateriaViewChange::NormalOverlay
    ) {
        ctx.commands
            .entity(mounted.header_content.content_root)
            .despawn();
        mounted.header_content = ctx.ui.spawn_content(ctx.commands, &mounted.header.surface);
        header::draw(ctx, mounted, state, memory, catalog);
    }
    if matches!(
        change,
        MateriaViewChange::Normal
            | MateriaViewChange::NormalOverlay
            | MateriaViewChange::Stock
            | MateriaViewChange::Overlay
            | MateriaViewChange::Check
    ) {
        ctx.commands
            .entity(mounted.description_content.content_root)
            .despawn();
        ctx.commands
            .entity(mounted.detail_content.content_root)
            .despawn();
        mounted.description_content = ctx
            .ui
            .spawn_content(ctx.commands, &mounted.description.surface);
        mounted.detail_content = ctx.ui.spawn_content(ctx.commands, &mounted.detail.surface);
        mounted.enemy_skills = None;
    }
    if matches!(
        change,
        MateriaViewChange::Normal | MateriaViewChange::NormalOverlay | MateriaViewChange::Stock
    ) {
        ctx.commands
            .entity(mounted.stock_content.content_root)
            .despawn();
        mounted.stock_content = ctx.ui.spawn_content(ctx.commands, &mounted.stock.surface);
        inventory::draw(ctx.commands, ctx.ui, mounted, state, memory, catalog);
    }
    if matches!(
        change,
        MateriaViewChange::NormalOverlay | MateriaViewChange::Overlay
    ) {
        ctx.commands
            .entity(mounted.arrange_popup_content.content_root)
            .despawn();
        ctx.commands
            .entity(mounted.trash_confirmation_content.content_root)
            .despawn();
        mounted.arrange_popup_content = ctx
            .ui
            .spawn_content(ctx.commands, &mounted.arrange_popup.surface);
        mounted.trash_confirmation_content = ctx
            .ui
            .spawn_content(ctx.commands, &mounted.trash_confirmation.surface);
    }
    if matches!(
        change,
        MateriaViewChange::Normal
            | MateriaViewChange::NormalOverlay
            | MateriaViewChange::Stock
            | MateriaViewChange::Overlay
            | MateriaViewChange::Check
    ) {
        detail::draw(ctx.commands, ctx.ui, mounted, state, memory, catalog);
    }
    if matches!(change, MateriaViewChange::Abilities) {
        for content in [
            &mounted.description_content,
            &mounted.ability_list_content,
            &mounted.ability_status_content,
        ] {
            ctx.commands.entity(content.content_root).despawn();
        }
        mounted.description_content = ctx
            .ui
            .spawn_content(ctx.commands, &mounted.description.surface);
        mounted.ability_list_content = ctx
            .ui
            .spawn_content(ctx.commands, &mounted.ability_list.surface);
        mounted.ability_status_content = ctx
            .ui
            .spawn_content(ctx.commands, &mounted.ability_status.surface);
        ability_list::draw(ctx.commands, ctx.ui, mounted, state, memory, catalog);
    }
    if matches!(change, MateriaViewChange::Exchange) {
        for content in [
            &mounted.exchange_selected_content,
            &mounted.exchange_description_content,
            &mounted.exchange_characters_content,
            &mounted.exchange_stock_content,
        ] {
            ctx.commands.entity(content.content_root).despawn();
        }
        mounted.exchange_selected_content = ctx
            .ui
            .spawn_content(ctx.commands, &mounted.exchange_selected.surface);
        mounted.exchange_description_content = ctx
            .ui
            .spawn_content(ctx.commands, &mounted.exchange_description.surface);
        mounted.exchange_characters_content = ctx
            .ui
            .spawn_content(ctx.commands, &mounted.exchange_characters.surface);
        mounted.exchange_stock_content = ctx
            .ui
            .spawn_content(ctx.commands, &mounted.exchange_stock.surface);
        exchange::draw(ctx, mounted, state, memory, catalog);
    }
    cursor::update(ctx.commands, ctx.ui, mounted, state, memory);
    set_visibility(ctx.commands, mounted, state);
}

/// Draws current content and applies focus-owned window visibility.
pub(super) fn draw(
    ctx: &mut MenuContext,
    mounted: &mut MateriaMenuUi,
    state: &MateriaMenuState,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
) {
    header::draw(ctx, mounted, state, memory, catalog);
    detail::draw(ctx.commands, ctx.ui, mounted, state, memory, catalog);
    inventory::draw(ctx.commands, ctx.ui, mounted, state, memory, catalog);
    ability_list::draw(ctx.commands, ctx.ui, mounted, state, memory, catalog);
    exchange::draw(ctx, mounted, state, memory, catalog);
    cursor::update(ctx.commands, ctx.ui, mounted, state, memory);
    set_visibility(ctx.commands, mounted, state);
}

/// Applies visibility for nested and Exchange windows.
fn set_visibility(commands: &mut Commands, mounted: &MateriaMenuUi, state: &MateriaMenuState) {
    let abilities = matches!(&state.focus, MateriaMenuFocus::Abilities { .. });
    for window in [&mounted.ability_list, &mounted.ability_status] {
        commands.entity(window.root).insert(visibility(abilities));
    }
    let exchange = matches!(&state.focus, MateriaMenuFocus::Exchange(_));
    for window in [
        &mounted.exchange_selected,
        &mounted.exchange_description,
        &mounted.exchange_characters,
        &mounted.exchange_stock,
    ] {
        commands.entity(window.root).insert(visibility(exchange));
    }
    for window in [
        &mounted.header,
        &mounted.description,
        &mounted.detail,
        &mounted.stock,
    ] {
        commands.entity(window.root).insert(visibility(!exchange));
    }
    commands
        .entity(mounted.arrange_popup.root)
        .insert(visibility(matches!(
            &state.focus,
            MateriaMenuFocus::Arrange { .. }
        )));
    commands
        .entity(mounted.trash_confirmation.root)
        .insert(visibility(matches!(
            &state.focus,
            MateriaMenuFocus::TrashConfirm { .. }
        )));
}

/// Maps a mode predicate to inherited or hidden visibility.
fn visibility(visible: bool) -> Visibility {
    if visible {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    }
}
