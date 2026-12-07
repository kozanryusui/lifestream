//! Magic recipient summaries and insufficient-MP feedback live here.

use super::state::MagicMenuState;
use crate::art::MenuContext;
use crate::party::magic::layout;
use crate::party::state::all_members_row;
use crate::{party::layers::PartyLayer, widgets::character_summary};
use lifestream_app::resource::ItemCatalog;
use lifestream_state::character_state::CharacterAbility;
use lifestream_ui::settings::FixedWindowColors;
use lifestream_ui::{
    canvas::UiCanvas,
    handles::{UiCursorHandle, UiScreenHandle},
    resources::{FontColor, UiArtSet, UiPortraitSize},
    text::{layout::layout_plain_text, TextKerning},
    window::UiWindowId,
    LifestreamUi, UiPointHighRes, UiRectHighRes, WindowMode,
};

use bevy::prelude::*;
use lifestream_formats::{WindowColor, WindowCornerColors};
use lifestream_state::FF7Memory;

/// Draws occupied party recipients above the ability list and returns their hand.
pub(super) fn draw(
    ctx: &mut MenuContext,
    canvas: &UiCanvas,
    root: Entity,
    state: &MagicMenuState,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
    ability: Option<&CharacterAbility>,
) -> UiCursorHandle {
    let screen = UiScreenHandle { root };
    let window = ctx.ui.spawn_screen_window_with_colors(
        ctx.commands,
        &screen,
        UiWindowId::Party { depth: 6 },
        layout::TARGETS_WINDOW,
        WindowMode::Normal,
        memory.window_corner_colors(),
        (),
    );
    for (index, character) in state.characters.iter().enumerate() {
        let Some(character) = character else {
            continue;
        };
        ctx.ui.portrait(
            ctx.commands,
            &window.surface,
            &character.character_id,
            &UiPortraitSize::Summary,
            UiPointHighRes::new(35, 11 + index as i16 * 120),
            5.0,
        );
        character_summary(
            ctx,
            &window.surface,
            character,
            UiPointHighRes::new(128, 11 + index as i16 * 120),
            5.0,
        );
    }
    let title = ctx.ui.spawn_screen_window_with_colors(
        ctx.commands,
        &screen,
        UiWindowId::Party { depth: 6 },
        layout::TARGET_ABILITY_WINDOW,
        WindowMode::Normal,
        memory.window_corner_colors(),
        (),
    );
    if let Some(definition) = ability.and_then(|ability| catalog.materia_ability(&ability.id)) {
        let width = layout_plain_text(
            &definition.name,
            &ctx.ui.gui,
            &FontColor::White,
            TextKerning::Normal,
            &UiArtSet::High,
        )
        .iter()
        .map(|glyph| glyph.x + glyph.width)
        .fold(0.0_f32, f32::max);
        // Text metrics use logical pixels; the title origin uses native menu pixels.
        ctx.ui.characters(
            ctx.commands,
            &title.surface,
            &definition.name,
            FontColor::White,
            UiPointHighRes::new(74.0 - width, 13),
            5.0,
            1.0,
        );
    }
    let row = if state.all {
        all_members_row(memory, state.elapsed)
    } else {
        state.target
    };
    ctx.ui.hand_cursor(
        ctx.commands,
        canvas,
        (),
        UiPointHighRes::new(167, 167 + row as i16 * 120),
        PartyLayer::TargetCursor.z(),
    )
}

/// Draws the native two-frame opening, forty-frame dwell, and two-frame close.
pub(super) fn message(commands: &mut Commands, ui: &mut LifestreamUi, root: Entity, seconds: f32) {
    let frame = seconds * 60.0;
    let scale = if frame < 2.0 {
        (frame.floor() + 1.0) / 3.0
    } else if frame < 42.0 {
        1.0
    } else {
        (44.0 - frame).ceil().max(0.0) / 3.0
    };
    // Glyph advances use logical pixels, half the native window dimensions.
    let notice = ui.text.game.magic.not_enough_mp;
    let text_width = ui.label_advance(notice, &UiArtSet::High) * 2.0;
    let width = (text_width + 27.0) * scale;
    let height = 51.0 * scale;
    let colors = WindowCornerColors {
        upper_left: WindowColor::new(0x70, 0, 0xb0),
        upper_right: WindowColor::new(0x70, 0, 0x50),
        lower_left: WindowColor::new(0x70, 0, 0x80),
        lower_right: WindowColor::new(0x70, 0, 0x20),
    };
    let window = ui.spawn_screen_window_with_colors(
        commands,
        &UiScreenHandle { root },
        UiWindowId::Party { depth: 7 },
        UiRectHighRes::new(
            (300.0 - width / 2.0) as i16,
            (229.0 - height / 2.0) as i16,
            width as u16,
            height as u16,
        ),
        WindowMode::Normal,
        &colors,
        FixedWindowColors,
    );
    if (2.0..42.0).contains(&frame) {
        ui.label(
            commands,
            &window.surface,
            notice,
            FontColor::White,
            UiPointHighRes::new(13, 13),
            5.0,
            1.0,
        );
    }
}
