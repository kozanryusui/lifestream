//! Limit window ownership and content refresh live here.
//!
//! Windows survive selector changes. Replaceable screen-local content draws
//! below the command panel, while confirmation and feedback own higher windows.

use super::{
    confirmation, cursor, header, layout,
    state::{LimitCommand, LimitFocus, LimitMenuState},
};
use crate::art::MenuContext;
use crate::feedback::FeedbackFrame;
use crate::party::equip;
use crate::party::layers::PartyLayer;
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
use lifestream_formats::LimitLevel;
use lifestream_state::FF7Memory;

/// Owns Limit entities until the parent party transition removes the screen.
#[derive(Debug)]
pub(crate) struct LimitMenuUi {
    /// Root of all Limit windows and content.
    pub(crate) screen: UiScreenHandle,
    /// Collapsed command panel used by parent transitions.
    pub(crate) command: UiWindowHandle,
    /// Replaceable content root, absent until the initial refresh.
    content: Option<Entity>,
    /// Confirmation window, present only during confirmation focus.
    confirmation: Option<UiWindowHandle>,
    /// Feedback window retained until its display phase changes.
    pub(super) message: Option<UiWindowHandle>,
    /// Last feedback stage rendered, or no active feedback.
    pub(super) message_frame: Option<FeedbackFrame>,
}

/// Mounts Limit with settled native geometry beneath the parent transition.
pub(crate) fn spawn(
    ctx: &mut MenuContext,
    state: &LimitMenuState,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
) -> LimitMenuUi {
    let screen = ctx.ui.spawn_screen(ctx.commands, ());
    let colors = memory.window_corner_colors();
    for (index, &(x, y, width, height)) in layout::PANELS.iter().enumerate() {
        ctx.ui.spawn_screen_window_with_colors(
            ctx.commands,
            &screen,
            UiWindowId::Party {
                depth: 5 - index as u8,
            },
            UiRectHighRes::new(x, y, width, height),
            WindowMode::Normal,
            colors,
            (),
        );
    }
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
        ctx.ui.text.game.menu.commands.limit,
        FontColor::White,
        UiPointHighRes::new(32, 13),
        5.0,
        1.0,
    );
    let mut mounted = LimitMenuUi {
        screen,
        command,
        content: None,
        confirmation: None,
        message: None,
        message_frame: None,
    };
    refresh(ctx, &mut mounted, state, memory, catalog);
    mounted
}

/// Replaces data-driven content after a selector or persistent-record change.
pub(super) fn refresh(
    ctx: &mut MenuContext,
    mounted: &mut LimitMenuUi,
    state: &LimitMenuState,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
) {
    if let Some(root) = mounted.content.take() {
        ctx.commands.entity(root).despawn();
    }
    if let Some(window) = mounted.confirmation.take() {
        ctx.commands.entity(window.root).despawn();
    }
    let root = ctx
        .commands
        .spawn((Transform::default(), Visibility::Inherited))
        .id();
    ctx.commands.entity(mounted.screen.root).add_child(root);
    mounted.content = Some(root);
    let canvas = UiCanvas::new_child(mounted.command.surface.render_layers().clone(), 240.0, root);
    let z = PartyLayer::Foreground.z();
    header::draw(ctx, &canvas, memory, catalog, &state.party_slot, z);
    if let Ok(record) = CharacterState::party(memory, catalog, &state.party_slot) {
        for level in LimitLevel::ALL {
            let column = (level.index() % 2) as f32;
            let row = (level.index() / 2) as f32;
            let color = if record.has_learned_limit_level(&level) {
                FontColor::White
            } else {
                FontColor::Normal
            };
            ctx.ui.label(
                ctx.commands,
                &canvas,
                ctx.ui
                    .text
                    .game
                    .limit
                    .levels
                    .get(level.index())
                    .copied()
                    .unwrap_or_default(),
                color,
                UiPointHighRes::new(56.0 + 292.0 * column, 193.0 + 137.0 * row),
                z,
                1.0,
            );
            for (slot, attack) in catalog.learned_limit_attacks(&record, &level) {
                ctx.ui.characters(
                    ctx.commands,
                    &canvas,
                    &attack.name,
                    FontColor::White,
                    UiPointHighRes::new(
                        75.0 + 293.0 * column,
                        219.0 + 137.0 * row + 34.0 * slot.index() as f32,
                    ),
                    z,
                    1.0,
                );
            }
        }
        if let LimitFocus::Attacks { selected } = state.focus {
            if let Some((_, attack)) = catalog
                .learned_limit_attacks(&record, &state.level)
                .nth(selected)
            {
                ctx.ui.characters(
                    ctx.commands,
                    &canvas,
                    &attack.description,
                    FontColor::White,
                    UiPointHighRes::new(42, 133),
                    z,
                    1.0,
                );
            }
        }
    }
    if state.focus == LimitFocus::Levels {
        let help = if state.command == LimitCommand::Set {
            ctx.ui.text.game.limit.set_help
        } else {
            ctx.ui.text.game.limit.check_help
        };
        ctx.ui.label(
            ctx.commands,
            &canvas,
            help,
            FontColor::White,
            UiPointHighRes::new(42, 133),
            z,
            1.0,
        );
    }
    cursor::draw(
        ctx.commands,
        ctx.ui,
        &canvas,
        state,
        memory,
        catalog,
        z + 0.1,
    );
    if let LimitFocus::Confirmation { yes } = state.focus {
        mounted.confirmation = Some(confirmation::spawn(
            ctx.commands,
            ctx.ui,
            &mounted.screen,
            memory.window_corner_colors(),
            yes,
        ));
    }
}

impl LimitMenuUi {
    /// Releases screen-owned materials and entities after the host hides this screen.
    pub(crate) fn unmount(&self, commands: &mut Commands, _ui: &mut LifestreamUi) {
        commands.entity(self.screen.root).despawn();
    }
}
