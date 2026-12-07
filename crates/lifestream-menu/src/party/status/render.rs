//! Status window ownership and content replacement live here.

use super::{affinities, header, overview, StatusMenuState, StatusPage};
use crate::art::MenuContext;
use crate::party::equip;
use crate::party::layers::PartyLayer;
use crate::party::layout;
use lifestream_app::resource::ItemCatalog;
use lifestream_state::character_state::CharacterState;
use lifestream_ui::{
    canvas::UiCanvas,
    draw::UiDrawTarget,
    handles::{UiScreenHandle, UiWindowHandle},
    resources::FontColor,
    window::UiWindowId,
    LifestreamUi, UiPointHighRes, UiRectHighRes, WindowMode,
};

use bevy::prelude::*;
use lifestream_formats::MateriaAbility;
use lifestream_state::FF7Memory;
use log::warn;

/// Owns Status entities until the parent party transition removes them.
#[derive(Debug)]
pub(crate) struct StatusMenuUi {
    /// Root of the screen's windows and replaceable content.
    pub(crate) screen: UiScreenHandle,
    /// Collapsed command panel controlled by parent transitions.
    pub(crate) command: UiWindowHandle,
    /// Content root replaced after page or character selection.
    content: Option<Entity>,
}

/// Creates Status beneath the parent transition overlay.
pub(crate) fn spawn(
    ctx: &mut MenuContext,
    state: &StatusMenuState,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
) -> StatusMenuUi {
    let screen = ctx.ui.spawn_screen(ctx.commands, ());
    let colors = memory.window_corner_colors();
    ctx.ui.spawn_screen_window_with_colors(
        ctx.commands,
        &screen,
        UiWindowId::Party { depth: 4 },
        layout::STATUS_WINDOW,
        WindowMode::Normal,
        colors,
        (),
    );
    let command = ctx.ui.spawn_screen_window_with_colors(
        ctx.commands,
        &screen,
        UiWindowId::Party { depth: 6 },
        equip::layout::command_rect(),
        WindowMode::Normal,
        colors,
        (),
    );
    ctx.ui.label(
        ctx.commands,
        &command.surface,
        ctx.ui.text.game.menu.commands.status,
        FontColor::White,
        UiPointHighRes::new(32, 13),
        5.0,
        1.0,
    );
    let mut mounted = StatusMenuUi {
        screen,
        command,
        content: None,
    };
    refresh(ctx, &mut mounted, state, memory, catalog);
    mounted
}

/// Replaces page content with a newly resolved character state.
pub(super) fn refresh(
    ctx: &mut MenuContext,
    mounted: &mut StatusMenuUi,
    state: &StatusMenuState,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
) {
    if let Some(root) = mounted.content.take() {
        ctx.commands.entity(root).despawn();
    }
    let root = ctx
        .commands
        .spawn((Transform::default(), Visibility::Inherited))
        .id();
    ctx.commands.entity(mounted.screen.root).add_child(root);
    mounted.content = Some(root);
    let canvas = UiCanvas::new_child(mounted.command.surface.render_layers().clone(), 240.0, root);
    let z = PartyLayer::Foreground.z();
    let character = match CharacterState::party(memory, catalog, &state.party_slot) {
        Ok(character) => character,
        Err(error) => {
            warn!("Cannot resolve Status character: {error:#}");
            return;
        }
    };
    header::header(ctx, &canvas, &character, catalog, z);
    if state.page == StatusPage::Statistics {
        let columns = character.commands.len() / 4;
        let width = match columns {
            1 => 100,
            2 => 173,
            3 => 253,
            _ => 320,
        };
        let window = ctx.ui.spawn_screen_window_with_colors(
            ctx.commands,
            &UiScreenHandle { root },
            UiWindowId::Party { depth: 5 },
            UiRectHighRes::new(297, 137, width, 120),
            WindowMode::Normal,
            memory.window_corner_colors(),
            (),
        );
        for (index, command) in character.commands.iter().enumerate() {
            let Some(name) = command.as_ref().and_then(|command| {
                catalog.materia_ability_name(&MateriaAbility::Command(*command))
            }) else {
                continue;
            };
            let column = index / 4;
            // Columns start 81 native pixels apart after the first and 73 after the others.
            // A 4 pixel gap keeps neighboring names apart.
            ctx.ui.narrowed_characters(
                ctx.commands,
                &window.surface,
                name,
                FontColor::White,
                UiPointHighRes::new(
                    10 + column as i16 * 73 + if column > 0 { 8 } else { 0 },
                    11 + (index % 4) as i16 * 26,
                ),
                if column == 0 { 77.0 } else { 69.0 },
                5.0,
                1.0,
            );
        }
    }
    match state.page {
        StatusPage::Statistics => overview::draw(ctx, &canvas, &character, catalog, z),
        StatusPage::Elements => affinities::elements(ctx.commands, ctx.ui, &canvas, &character, z),
        StatusPage::Statuses => affinities::statuses(ctx.commands, ctx.ui, &canvas, &character, z),
    }
}

impl StatusMenuUi {
    /// Releases screen-owned materials and entities after the host hides this screen.
    pub(crate) fn unmount(&self, commands: &mut Commands, _ui: &mut LifestreamUi) {
        commands.entity(self.screen.root).despawn();
    }
}
