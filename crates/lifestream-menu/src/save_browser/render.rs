//! Browser drawing assembles fixed headers, file choices, and clipped slot rows.

use super::{
    carry_over, confirmation, grid, message, preview,
    state::{Page, Phase, SaveBrowser},
};
use crate::save_browser::layout;
use lifestream_render::layer::UiPlane;
use lifestream_ui::{
    canvas::UiCanvas,
    handles::UiScreenHandle,
    resources::{FontColor, UiArtSet},
    settings::FixedWindowColors,
    text::mutable::UiTextRun,
    text::{layout::layout_plain_text, TextKerning},
    window::UiWindowId,
    LifestreamUi, UiPointHighRes, UiPointLowRes, UiRectHighRes, UiSizeLowRes, WindowMode,
};

use bevy::{camera::visibility::RenderLayers, prelude::*};
use lifestream_formats::{
    common::text::{Field as FieldText, Text},
    WindowColor, WindowCornerColors,
};

/// Returns the Continue panel palette without changing live memory colors.
pub(super) fn palette() -> WindowCornerColors {
    WindowCornerColors {
        upper_left: WindowColor::new(0, 0, 176),
        upper_right: WindowColor::new(0, 0, 80),
        lower_left: WindowColor::new(0, 0, 128),
        lower_right: WindowColor::new(0, 0, 32),
    }
}

/// Draws caller-colored chrome owned exclusively by the browser screen.
pub(super) fn window(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    root: &UiScreenHandle,
    rect: UiRectHighRes,
    depth: u8,
    colors: &WindowCornerColors,
) {
    ui.spawn_screen_window_with_colors(
        commands,
        root,
        UiWindowId::SaveBrowser { depth },
        rect,
        WindowMode::Normal,
        colors,
        FixedWindowColors,
    );
}

/// Measures bitmap label advance in native menu pixels, including trailing spaces.
pub(super) fn label_width(ui: &LifestreamUi, label: &str) -> f32 {
    let text = Text::<FieldText>::from_str_lossy(label);
    layout_plain_text(
        &text.text,
        &ui.gui,
        &FontColor::White,
        TextKerning::Normal,
        &UiArtSet::High,
    )
    .iter()
    .map(|glyph| glyph.x + glyph.width)
    .fold(0.0_f32, f32::max)
        * 2.0
}

/// Rebuilds changed browser geometry after input and animation, retaining the fade.
///
/// Without a pending redraw, it updates the open carry-over window in place.
pub(super) fn render(
    mut commands: Commands,
    mut ui: LifestreamUi,
    mut browser: ResMut<SaveBrowser>,
    mut runs: Query<&mut UiTextRun>,
) {
    if !browser.dirty {
        let browser = &mut *browser;
        if let (Phase::CarryOver(carry), Some(screen)) = (&mut browser.phase, &browser.screen) {
            let canvas =
                UiCanvas::new_child(RenderLayers::layer(UiPlane::Menu.id()), 240.0, screen.root);
            carry_over::sync(&mut commands, &ui, &canvas, carry, &mut runs);
        }
        return;
    }
    if matches!(browser.phase, Phase::Reveal { .. }) {
        return;
    }
    browser.dirty = false;
    if let Some(screen) = browser.screen.take() {
        commands.entity(screen.root).despawn();
    }
    let screen = ui.spawn_screen(&mut commands, ());
    let canvas = UiCanvas::new_child(RenderLayers::layer(UiPlane::Menu.id()), 240.0, screen.root);
    ui.solid_rect_centered(
        &mut commands,
        &canvas,
        UiSizeLowRes::new(320, 240),
        Color::BLACK,
        UiPointLowRes::new(160, 120),
        330.0,
    );
    let colors = browser.mode.colors();
    window(
        &mut commands,
        &mut ui,
        &screen,
        layout::HELP_WINDOW,
        5,
        &colors,
    );
    if browser.mode.draws_title() {
        window(
            &mut commands,
            &mut ui,
            &screen,
            layout::TITLE_WINDOW,
            6,
            &colors,
        );
        ui.label(
            &mut commands,
            &canvas,
            if browser.mode.is_save() {
                ui.text.game.menu.commands.save
            } else {
                ui.text.game.save.load
            },
            FontColor::White,
            UiPointHighRes::new(503, 13),
            410.0,
            1.0,
        );
    }
    let page = match &browser.phase {
        Phase::CarryOver(carry) | Phase::Starting { carry, .. } => {
            preview::slots(
                &mut commands,
                &mut ui,
                &screen,
                &canvas,
                &carry.list,
                &browser.mode,
                false,
            );
            let view = carry_over::draw(&mut commands, &mut ui, &screen, &canvas, carry, &colors);
            if let Phase::CarryOver(carry) | Phase::Starting { carry, .. } = &mut browser.phase {
                carry.view = Some(view);
            }
            browser.screen = Some(screen);
            return;
        }
        Phase::ConfirmSave { list, yes, seconds } => {
            preview::slots(
                &mut commands,
                &mut ui,
                &screen,
                &canvas,
                list,
                &browser.mode,
                ((*seconds * 60.0) as u32) & 2 == 0,
            );
            confirmation::draw(&mut commands, &mut ui, &screen, &canvas, *yes, &colors);
            browser.screen = Some(screen);
            return;
        }
        Phase::Browsing(page) | Phase::Feedback { page, .. } => page,
        Phase::Loading { list, .. } | Phase::Pending(list) | Phase::Writing(list) => {
            preview::slots(
                &mut commands,
                &mut ui,
                &screen,
                &canvas,
                list,
                &browser.mode,
                true,
            );
            browser.screen = Some(screen);
            return;
        }
        _ => &Page::Files,
    };
    match page {
        Page::Files => grid::draw(&mut commands, &mut ui, &screen, &canvas, &browser),
        Page::Slots(list) => preview::slots(
            &mut commands,
            &mut ui,
            &screen,
            &canvas,
            list,
            &browser.mode,
            true,
        ),
    }
    if let Phase::Feedback { text, seconds, .. } = &browser.phase {
        message::draw(
            &mut commands,
            &mut ui,
            &screen,
            &canvas,
            text,
            *seconds,
            &colors,
        );
    }
    browser.screen = Some(screen);
}
