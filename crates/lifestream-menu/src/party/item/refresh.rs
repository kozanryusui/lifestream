//! Item drawing regions refresh when their presentation inputs change.
//!
//! Input invalidates memory-derived content after transactions. Navigation and
//! elapsed animation update their affected regions while other entities remain.

use super::{
    handles::{ItemMenuUi, SelectionKey},
    list,
    state::{ItemFocus, ItemMenuState},
};
use crate::art::MenuContext;
use crate::party::item::layout;
use crate::party::state::all_members_row;
use crate::{party::layers::PartyLayer, widgets::character_summary};
use lifestream_app::resource::ItemCatalog;
use lifestream_state::FF7Memory;
use lifestream_ui::{
    handles::UiScreenHandle, resources::UiPortraitSize, window::UiWindowId, UiPointHighRes,
    WindowMode,
};
use std::mem::discriminant;

/// Rebuilds replaceable content from memory without changing character records.
pub(super) fn refresh(
    ctx: &mut MenuContext,
    mounted: &mut ItemMenuUi,
    state: &ItemMenuState,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
) {
    let z = PartyLayer::PanelText.z();
    if let Some((_, canvas)) = mounted
        .tabs
        .update(ctx.commands, &mounted.canvas, state.tab)
    {
        mounted.tab_cursor = Some(super::panels::tabs(
            ctx.commands,
            ctx.ui,
            &canvas,
            state.tab,
            z,
        ));
    }
    if let Some((root, _)) = mounted.party.update(
        ctx.commands,
        &mounted.canvas,
        (state.tab != 2, mounted.party_revision),
    ) {
        if state.tab != 2 {
            let window = ctx.ui.spawn_screen_window_with_colors(
                ctx.commands,
                &UiScreenHandle { root },
                UiWindowId::Party { depth: 5 },
                layout::TARGETS_WINDOW,
                WindowMode::Normal,
                memory.window_corner_colors(),
                (),
            );
            for (row, character) in state.characters.iter().enumerate() {
                let Some(character) = character else {
                    continue;
                };
                ctx.ui.portrait(
                    ctx.commands,
                    &window.surface,
                    &character.character_id,
                    &UiPortraitSize::Summary,
                    UiPointHighRes::new(37, 20 + row * 120),
                    5.0,
                );
                character_summary(
                    ctx,
                    &window.surface,
                    character,
                    UiPointHighRes::new(133, 30 + row * 120),
                    5.0,
                );
            }
        }
    }
    let (selected, first) = if state.tab == 2 {
        (state.keys.selected, state.keys.first)
    } else if matches!(state.focus, ItemFocus::Customize) {
        (state.customize.selected, state.customize.first)
    } else {
        (state.inventory.selected, state.inventory.first)
    };
    let offset = state.scroll.offset() as i32;
    if let Some((_, canvas)) = mounted.rows.update(
        ctx.commands,
        &mounted.canvas,
        (state.tab, first, offset, mounted.revision),
    ) {
        list::draw(
            ctx.commands,
            ctx.ui,
            mounted,
            &canvas,
            state,
            memory,
            catalog,
            z,
        );
    }
    if let Some((root, canvas)) = mounted.selection.update(
        ctx.commands,
        &mounted.canvas,
        SelectionKey {
            focus: discriminant(&state.focus),
            selected,
            first,
            target: state.target,
            arrange: state.arrange.clone(),
            swap_source: state.swap_source,
            offset,
            revision: mounted.revision,
        },
    ) {
        mounted.list_cursor = None;
        mounted.target_cursor = None;
        mounted.swap_cursor = None;
        list::selection(
            ctx.commands,
            ctx.ui,
            mounted,
            &canvas,
            state,
            memory,
            catalog,
            z,
        );
        if matches!(state.focus, ItemFocus::Targets { .. }) {
            let row = if matches!(state.focus, ItemFocus::Targets { all: true, .. }) {
                all_members_row(memory, state.elapsed)
            } else {
                state.target
            };
            mounted.target_cursor = Some(ctx.ui.hand_cursor(
                ctx.commands,
                &canvas,
                (),
                UiPointHighRes::new(0, 161 + row * 120),
                PartyLayer::PanelCursor.z(),
            ));
        }
        if matches!(state.focus, ItemFocus::Arrange) {
            super::panels::arrange(
                ctx.commands,
                ctx.ui,
                &canvas,
                root,
                state.arrange.index(),
                memory,
            );
        }
    }
    if let Some((message, seconds)) = state.message {
        let frame = (seconds * 60.0) as u8;
        let phase = if !(2..42).contains(&frame) { frame } else { 2 };
        if let Some((root, _)) =
            mounted
                .message
                .update(ctx.commands, &mounted.canvas, (message, phase))
        {
            super::feedback::draw(ctx.commands, ctx.ui, root, message, seconds);
        }
    } else {
        mounted.message.clear(ctx.commands);
    }
}
