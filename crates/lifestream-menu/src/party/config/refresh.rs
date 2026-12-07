//! Config drawing regions refresh when their presentation inputs change.
//!
//! Input invalidates memory-derived content after transactions. Navigation and
//! elapsed animation update their affected regions while other entities remain.

use super::{
    choices, editors,
    render::{ConfigMenuUi, EditorKey},
    selection::ConfigRow,
    state::{ConfigMenuState, Focus},
};
use crate::art::MenuContext;
use crate::party::layers::PartyLayer;
use bevy::prelude::*;
use lifestream_app::preferences::Preferences;
use lifestream_app::resource::ItemCatalog;
use lifestream_state::FF7Memory;
use lifestream_ui::{
    animation::UiVisibilityAnimation, canvas::UiCanvas, draw::UiDrawTarget, resources::FontColor,
    UiPointHighRes,
};
use std::{array, time::Duration};

/// Rebuilds visible options and the active nested editor from authoritative settings.
pub(super) fn refresh(
    ctx: &mut MenuContext,
    mounted: &mut ConfigMenuUi,
    state: &ConfigMenuState,
    memory: &FF7Memory,
    preferences: &Preferences,
    catalog: &ItemCatalog,
) {
    if let Some(root) = mounted.bindings.take() {
        ctx.commands.entity(root).despawn();
    }
    let z = PartyLayer::Settings.z();
    if matches!(state.focus, Focus::Bindings | Focus::Capture) {
        for row in &mut mounted.rows {
            row.clear(ctx.commands);
        }
        mounted.selection.clear(ctx.commands);
        mounted.editor.clear(ctx.commands);
        let root = ctx
            .commands
            .spawn((Transform::default(), Visibility::Inherited))
            .id();
        ctx.commands.entity(mounted.screen.root).add_child(root);
        mounted.bindings = Some(root);
        let canvas =
            UiCanvas::new_child(mounted.command.surface.render_layers().clone(), 240.0, root);
        super::bindings::draw(ctx.commands, ctx.ui, &canvas, state, preferences, z);
        return;
    }
    for (region, row) in mounted.rows.iter_mut().zip(ConfigRow::ALL.iter()) {
        let selected = choices::selected(&memory.config().settings, row).1;
        let speed = match row {
            ConfigRow::BattleSpeed => memory.config().settings.battle_speed,
            ConfigRow::BattleMessage => memory.config().settings.battle_message_speed,
            ConfigRow::FieldMessage => memory.config().settings.message_speed,
            _ => 0,
        };
        if let Some((_, canvas)) = region.update(ctx.commands, &mounted.canvas, (selected, speed)) {
            super::root::draw(ctx.commands, ctx.ui, &canvas, row, memory, z);
        }
    }
    if let Some((_, canvas)) =
        mounted
            .selection
            .update(ctx.commands, &mounted.canvas, (state.row, state.focus))
    {
        if let Some(help) = catalog.config_help.get(state.row.index()) {
            ctx.ui.characters(
                ctx.commands,
                &canvas,
                help,
                FontColor::White,
                UiPointHighRes::new(16, 13),
                z,
                1.0,
            );
        }
        let hand = ctx.ui.hand_cursor(
            ctx.commands,
            &canvas,
            (),
            UiPointHighRes::new(6, 83 + state.row.index() * 40),
            z + 0.5,
        );
        if state.focus != Focus::Root {
            ctx.commands
                .entity(hand.hand)
                .insert(UiVisibilityAnimation::blinking(Duration::from_secs_f32(
                    2.0 / 60.0,
                )));
        }
    }
    let key = EditorKey {
        focus: state.focus,
        corner: state.corner.index(),
        component: state.component.index(),
        sound: state.sound.index(),
        colors: array::from_fn(|index| {
            let color = state.colors.get(index);
            [color.r, color.g, color.b]
        }),
        volumes: [preferences.music_volume, preferences.effects_volume],
    };
    if let Some((root, canvas)) = mounted.editor.update(ctx.commands, &mounted.canvas, key) {
        editors::draw(ctx, &canvas, root, state, memory, preferences, z + 10.0);
    }
}
