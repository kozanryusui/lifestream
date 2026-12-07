//! Equip replaceable-content refresh policy lives here.
//!
//! Input reports the smallest affected view group. This module preserves
//! chrome, static captions, cursors, and unaffected content roots.

use super::{
    super::{
        layout,
        lifecycle::ROW_SLIDE_TOKEN,
        state::{CandidateRowAnimation, EquipMenuFocus, EquipMenuState},
    },
    cursor, header, panels, EquipMenuUi,
};
use crate::art::{MenuContext, MenuDraw};
use lifestream_app::resource::ItemCatalog;
use lifestream_ui::{animation::UiTranslationAnimation, LifestreamUi};

use bevy::prelude::*;
use lifestream_state::FF7Memory;
use std::time::Duration;

/// Duration of a one-row candidate slide in real time.
const ROW_SLIDE_DURATION: Duration = Duration::from_nanos(66_666_667);

/// Number of stable candidate rows displayed by Equip.
const VISIBLE_ROWS: usize = 8;

/// Identifies the smallest Equip content group invalidated by input.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum EquipViewChange {
    /// Character, equipped names, details, comparisons, and candidates changed.
    All,
    /// Selected description, materia, comparison, and cursor state changed.
    Details,
    /// Detail groups and the candidate rows or scrollbar changed.
    CandidateRows,
}

/// Replaces invalidated Equip content and synchronizes cursors.
pub fn refresh(
    ctx: &mut MenuContext,
    mounted: &mut EquipMenuUi,
    state: &EquipMenuState,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
    change: EquipViewChange,
) {
    if change == EquipViewChange::All {
        ctx.commands
            .entity(mounted.header_content.content_root)
            .despawn();
        mounted.header_content = ctx.ui.spawn_content(ctx.commands, &mounted.header.surface);
        header::draw(ctx, &mounted.header_content, state, memory, catalog);
    }
    replace_details(ctx, mounted, state, memory, catalog);
    if matches!(
        change,
        EquipViewChange::All | EquipViewChange::CandidateRows
    ) {
        ctx.commands
            .entity(mounted.candidate_content.content_root)
            .despawn();
        ctx.commands
            .entity(mounted.candidate_rows.content_root)
            .despawn();
        mounted.candidate_content = ctx
            .ui
            .spawn_content(ctx.commands, &mounted.candidates.surface);
        mounted.candidate_rows = ctx
            .ui
            .spawn_content(ctx.commands, &mounted.candidates.surface);
        draw_candidate_list(ctx.commands, ctx.ui, mounted, state, catalog);
        start_row_animation(ctx.commands, mounted, state);
    }
    cursor::update(ctx.commands, ctx.ui, mounted, state);
}

/// Populates content roots without replacing their entities.
pub(super) fn draw_initial(
    ctx: &mut MenuContext,
    mounted: &EquipMenuUi,
    state: &EquipMenuState,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
) {
    header::draw(ctx, &mounted.header_content, state, memory, catalog);
    panels::draw(ctx, mounted, state, memory, catalog);
    draw_candidate_list(ctx.commands, ctx.ui, mounted, state, catalog);
    cursor::update(ctx.commands, ctx.ui, mounted, state);
}

/// Replaces description, materia, and comparison content roots.
fn replace_details(
    ctx: &mut MenuContext,
    mounted: &mut EquipMenuUi,
    state: &EquipMenuState,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
) {
    for surface in [
        &mounted.description_content,
        &mounted.materia_content,
        &mounted.comparison_content,
    ] {
        ctx.commands.entity(surface.content_root).despawn();
    }
    mounted.description_content = ctx
        .ui
        .spawn_content(ctx.commands, &mounted.description.surface);
    mounted.materia_content = ctx.ui.spawn_content(ctx.commands, &mounted.materia.surface);
    mounted.comparison_content = ctx
        .ui
        .spawn_content(ctx.commands, &mounted.comparison.surface);
    panels::draw(ctx, mounted, state, memory, catalog);
}

/// Draws visible candidate names and the proportional vertical scrollbar.
fn draw_candidate_list(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    mounted: &EquipMenuUi,
    state: &EquipMenuState,
    catalog: &ItemCatalog,
) {
    let EquipMenuFocus::Candidates(candidates) = &state.focus else {
        return;
    };
    let row_count = VISIBLE_ROWS + usize::from(candidates.row_animation.is_some());
    for (visible_row, id) in candidates
        .entries
        .iter()
        .skip(candidates.first_visible)
        .take(row_count)
        .enumerate()
    {
        let Some(definition) = catalog.equipment(id) else {
            continue;
        };
        ui.clipped_characters(
            commands,
            &mounted.candidate_rows,
            &definition.name,
            &mounted.candidate_text,
            layout::candidate_name(visible_row),
            5.0,
            1.0,
        );
    }
    ui.vertical_scrollbar(
        commands,
        &mounted.candidate_content,
        layout::CANDIDATE_SCROLLBAR_RECT,
        VISIBLE_ROWS,
        candidates.entries.len(),
        candidates.first_visible,
        5.0,
    );
}

/// Attaches elapsed-time motion when candidate state owns a row transition.
fn start_row_animation(commands: &mut Commands, mounted: &EquipMenuUi, state: &EquipMenuState) {
    let EquipMenuFocus::Candidates(candidates) = &state.focus else {
        return;
    };
    let Some(animation) = &candidates.row_animation else {
        return;
    };
    let (from, to) = match animation {
        CandidateRowAnimation::Forward => (Vec3::ZERO, Vec3::new(0.0, 18.0, 0.0)),
        CandidateRowAnimation::Backward => (Vec3::new(0.0, 18.0, 0.0), Vec3::ZERO),
    };
    // The rebuilt root starts at the slide's first position, so the frame before
    // the animation first runs does not show the rows one step ahead.
    commands
        .entity(mounted.candidate_rows.content_root)
        .insert((
            Transform::from_translation(from),
            UiTranslationAnimation::linear(from, to, ROW_SLIDE_DURATION, ROW_SLIDE_TOKEN),
        ));
}
