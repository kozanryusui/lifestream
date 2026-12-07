//! Saved slot previews draw retained presentation with per-slot window colors.

use super::{
    render::{label_width, window},
    row::populated,
    state::{BrowserMode, Preview, Scroll, SlotList},
};
use crate::save_browser::layout;
use lifestream_render::layer::UiPlane;
use lifestream_ui::{
    canvas::UiCanvas,
    handles::UiScreenHandle,
    resources::{FontColor, NumberColor},
    LifestreamUi, NumberFormat, UiPointHighRes, UiRectHighRes,
};

use bevy::{camera::visibility::RenderLayers, prelude::*};

/// Draws list headers and three rows, or four rows during a clipped scroll.
pub(super) fn slots(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    screen: &UiScreenHandle,
    canvas: &UiCanvas,
    list: &SlotList,
    mode: &BrowserMode,
    hand_visible: bool,
) {
    let colors = mode.colors();
    window(commands, ui, screen, layout::SLOT_NUMBER_WINDOW, 6, &colors);
    ui.fitted_label(
        commands,
        canvas,
        ui.text.game.save.select_game,
        FontColor::White,
        UiPointHighRes::new(10, 13),
        // The help window ends at the slot window at x=333.
        318.0,
        410.0,
    );
    ui.label(
        commands,
        canvas,
        ui.text.game.save.game,
        FontColor::Yellow,
        UiPointHighRes::new(343, 13),
        410.0,
        1.0,
    );
    ui.number(
        commands,
        canvas,
        // New Game+ rows show the number of the container slot they list.
        list.slots
            .get(usize::from(list.first + list.row))
            .map_or(u32::from(list.first + list.row), |slot| *slot as u32)
            + 1,
        NumberFormat::zero_padded(2),
        NumberColor::Normal,
        UiPointHighRes::new(
            (if mode.is_save() { 347 } else { 346 })
                + label_width(ui, ui.text.game.save.game) as i16,
            17,
        ),
        410.0,
    );
    let rows = ui.spawn_screen(commands, ());
    commands.entity(screen.root).add_child(rows.root);
    let row_canvas = UiCanvas::new_child(RenderLayers::layer(UiPlane::Menu.id()), 240.0, rows.root);
    let count = if matches!(list.scroll, Scroll::Idle) {
        3
    } else {
        4
    };
    for row in 0..count {
        let y = 51 + 137 * row as i16 + 17 * list.scroll.step();
        match list.previews.get(usize::from(list.first) + row) {
            Some(Preview::Saved(preview)) => {
                populated(commands, ui, &rows, &row_canvas, preview, y)
            }
            preview => {
                window(
                    commands,
                    ui,
                    &rows,
                    UiRectHighRes::new(0, y, 640, 137),
                    0,
                    &colors,
                );
                let text = if matches!(preview, Some(Preview::Damaged)) {
                    ui.text.game.save.ruined
                } else {
                    ui.text.game.save.empty
                };
                ui.label(
                    commands,
                    &row_canvas,
                    text,
                    FontColor::Yellow,
                    UiPointHighRes::new(83, y + if mode.is_save() { 55 } else { 62 }),
                    380.0,
                    1.0,
                );
            }
        }
    }
    ui.clip_subtree(commands, rows.root, layout::ROWS_CLIP_RECT);
    if hand_visible {
        ui.hand_cursor(
            commands,
            canvas,
            (),
            UiPointHighRes::new(8, 120 + 137 * i16::from(list.row)),
            if mode.is_save() { 410.0 } else { 460.0 },
        );
    }
}
