//! Magic drawing regions refresh when their presentation inputs change.
//!
//! Input invalidates memory-derived content after transactions. Navigation and
//! elapsed animation update their affected regions while other entities remain.

use super::{
    details,
    handles::MagicMenuUi,
    list,
    state::{MagicFocus, MagicMenuState},
    targets,
};
use crate::art::MenuContext;
use crate::party::magic::layout;
use crate::{party::layers::PartyLayer, widgets::character_summary};
use lifestream_app::resource::ItemCatalog;
use lifestream_state::FF7Memory;
use lifestream_ui::{
    handles::UiScreenHandle,
    resources::{FontColor, UiPortraitSize},
    window::UiWindowId,
    UiPointHighRes, WindowMode,
};

/// Rebuilds content from current character data while retaining outer windows.
pub(super) fn refresh(
    ctx: &mut MenuContext,
    mounted: &mut MagicMenuUi,
    state: &MagicMenuState,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
) {
    let z = PartyLayer::BodyText.z();
    let Some(character) = state
        .characters
        .get(state.party_slot.index())
        .and_then(Option::as_ref)
    else {
        return;
    };
    if let Some((_, canvas)) = mounted.header.update(
        ctx.commands,
        &mounted.canvas,
        (state.party_slot.index(), mounted.revision),
    ) {
        ctx.ui.portrait(
            ctx.commands,
            &canvas,
            &character.character_id,
            &UiPortraitSize::Summary,
            UiPointHighRes::new(16, 39),
            z,
        );
        character_summary(ctx, &canvas, character, UiPointHighRes::new(103, 39), z);
    }
    let game = ctx.ui.text.game;
    let captions = [game.magic.magic, game.magic.summon, game.magic.enemy_skill];
    let caption = if state.focus == MagicFocus::Categories {
        game.magic.magic
    } else {
        captions
            .get(state.category)
            .copied()
            .unwrap_or(game.magic.magic)
    };
    let title = if state.focus == MagicFocus::Categories {
        0
    } else {
        state.category
    };
    if mounted
        .title
        .as_ref()
        .is_none_or(|(shown, _)| *shown != title)
    {
        if let Some((_, content)) = mounted.title.take() {
            ctx.commands.entity(content.content_root).despawn();
        }
        // The title belongs to the command window so it stays above the transition overlay.
        let content = ctx.ui.spawn_content(ctx.commands, &mounted.command.surface);
        ctx.ui.label(
            ctx.commands,
            &content,
            caption,
            FontColor::White,
            UiPointHighRes::new(32, 13),
            5.0,
            1.0,
        );
        mounted.title = Some((title, content));
    }
    if state.focus == MagicFocus::Categories {
        mounted.rows.clear(ctx.commands);
        mounted.details.clear(ctx.commands);
        mounted.targets.clear(ctx.commands);
        if let Some(cursor) = mounted.list_cursor.take() {
            ctx.commands.entity(cursor.hand).despawn();
        }
        mounted.target_cursor = None;
        if let Some((root, canvas)) = mounted
            .categories
            .update(ctx.commands, &mounted.canvas, true)
        {
            let window = ctx.ui.spawn_screen_window_with_colors(
                ctx.commands,
                &UiScreenHandle { root },
                UiWindowId::Party { depth: 5 },
                layout::CATEGORY_WINDOW,
                WindowMode::Normal,
                memory.window_corner_colors(),
                (),
            );
            let (summon, enemy_skill) = memory.magic_category_unlocks();
            for (index, caption) in captions.iter().enumerate() {
                if index == 1 && !summon || index == 2 && !enemy_skill {
                    continue;
                }
                ctx.ui.label(
                    ctx.commands,
                    &window.surface,
                    caption,
                    FontColor::White,
                    UiPointHighRes::new(32, 13 + index as i16 * 34),
                    5.0,
                    1.0,
                );
            }
            mounted.category_cursor = Some(ctx.ui.hand_cursor(
                ctx.commands,
                &canvas,
                (),
                UiPointHighRes::new(450, 62 + state.category as i16 * 34),
                PartyLayer::CategoryCursor.z(),
            ));
        }
        if let Some(cursor) = &mounted.category_cursor {
            ctx.ui.set_cursor_position(
                ctx.commands,
                &mounted.canvas,
                cursor,
                UiPointHighRes::new(450, 62 + state.category as i16 * 34),
                PartyLayer::CategoryCursor.z(),
            );
        }
        return;
    }
    mounted.categories.clear(ctx.commands);
    mounted.category_cursor = None;
    let cells = list::cells(character, catalog, memory, state.category);
    let first = state.lists.get(state.category).map_or(0, |list| list.first);
    let offset = state.scroll.offset() as i32;
    if let Some((_, canvas)) = mounted.rows.update(
        ctx.commands,
        &mounted.canvas,
        (state.category, first, offset, mounted.revision),
    ) {
        list::draw(
            ctx.commands,
            ctx.ui,
            mounted,
            &canvas,
            state,
            catalog,
            &cells,
            z,
        );
    }
    let selected = state
        .lists
        .get(state.category)
        .map_or(0, |list| list.selected);
    let ability = cells.get(selected).and_then(|cell| *cell);
    let columns = if state.category == 0 { 3 } else { 2 };
    let position = UiPointHighRes::new(
        20 + (selected % columns) as i16 * if columns == 3 { 168 } else { 309 },
        230 + (selected / columns).saturating_sub(first) as i16 * 36,
    );
    if let Some(cursor) = &mounted.list_cursor {
        ctx.ui
            .set_cursor_position(ctx.commands, &mounted.canvas, cursor, position, z + 0.5);
    } else {
        mounted.list_cursor =
            Some(
                ctx.ui
                    .hand_cursor(ctx.commands, &mounted.canvas, (), position, z + 0.5),
            );
    }
    if let Some((root, canvas)) = mounted.details.update(
        ctx.commands,
        &mounted.canvas,
        (state.category, selected, mounted.revision),
    ) {
        details::draw(
            ctx.commands,
            ctx.ui,
            &canvas,
            root,
            ability,
            state,
            memory,
            catalog,
            z,
        );
    }
    if state.focus == MagicFocus::Targets {
        if let Some((root, canvas)) =
            mounted
                .targets
                .update(ctx.commands, &mounted.canvas, mounted.revision)
        {
            mounted.target_cursor = Some(targets::draw(
                ctx, &canvas, root, state, memory, catalog, ability,
            ));
        }
    } else {
        mounted.targets.clear(ctx.commands);
        mounted.target_cursor = None;
    }
    if let Some(seconds) = state.message_seconds {
        let frame = (seconds * 60.0) as u8;
        let phase = if !(2..42).contains(&frame) { frame } else { 2 };
        if let Some((root, _)) = mounted.message.update(ctx.commands, &mounted.canvas, phase) {
            targets::message(ctx.commands, ctx.ui, root, seconds);
        }
    } else {
        mounted.message.clear(ctx.commands);
    }
}
