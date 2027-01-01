//! Draws the option list in 640-by-480 menu coordinates with the Config layout.
//!
//! The page name and its number stand at the top of the list window, the
//! rows below it with labels at x `62` and values at x `400`. The selected
//! row has a white value, the others [`FontColor::Normal`]; a row with its own
//! color shows it in both columns. Hidden rows do
//! not show; indented rows move their label and the hand right by
//! [`INDENT_STEP`] per step. Pages with more
//! rows than [`VISIBLE_ROWS`] scroll with the selection; blinking arrows
//! above the first and below the last visible row show that more rows follow
//! in that direction. Texts wider than
//! their column narrow to fit it, so plugin texts of any length stay inside
//! their window.

use super::{
    dialog_window, OptionList, OptionListLayout, OptionListScreen, OptionListValue, DIALOG_HEAD,
    DIALOG_ROW,
};
use crate::widgets::{spawn_arrow, ArrowDirection};
use lifestream_ui::{
    animation::UiVisibilityAnimation, canvas::UiCanvas, resources::FontColor,
    text::mutable::UiTextFit, window::UiWindowId, LifestreamUi, UiPointHighRes,
};

use bevy::prelude::*;
use std::time::Duration;

/// Y of the page line in native menu pixels.
const PAGE_Y: i16 = 66;
/// Y of the first row in native menu pixels.
const FIRST_ROW_Y: i16 = 106;
/// Distance between rows in native menu pixels.
const ROW_STEP: i16 = 36;
/// Indent of a row label per indent step, in native menu pixels.
const INDENT_STEP: i16 = 28;
/// Number of rows that fit below the page line.
pub(super) const VISIBLE_ROWS: usize = 10;
/// X of the values in native menu pixels.
const VALUE_X: i16 = 400;
/// Centers of the scroll arrows in low-resolution logical pixels: the screen
/// center, between the page line and the first row, and below the last row.
const UP_ARROW: Vec2 = Vec2::new(160.0, 46.0);
/// Center of the arrow below the last visible row; see [`UP_ARROW`].
const DOWN_ARROW: Vec2 = Vec2::new(160.0, 233.0);
/// Length of each visible and hidden phase of the scroll arrows, 16 frames at 60 Hz.
const ARROW_BLINK: Duration = Duration::from_millis(267);

/// Width of the help text in native menu pixels, up to the title window.
const HELP_WIDTH: i16 = 448;
/// Width of the labels in native menu pixels, up to the values.
const LABEL_WIDTH: i16 = 326;
/// Width of the values in native menu pixels, up to the window edge.
const VALUE_WIDTH: i16 = 220;

/// Draws the help text, page line, rows and hand again when the list or the screen changed.
pub(super) fn render(
    mut commands: Commands,
    mut ui: LifestreamUi,
    list: Option<Res<OptionList>>,
    screen: Option<ResMut<OptionListScreen>>,
) {
    // Cancel in the same update removes both before this system runs.
    let (Some(list), Some(mut screen)) = (list, screen) else {
        return;
    };
    if !list.is_changed() && !screen.dirty {
        return;
    }
    screen.dirty = false;
    if let Some(content) = screen.content.take() {
        commands.entity(content).despawn();
    }
    let root = commands
        .spawn((Transform::default(), Visibility::Inherited))
        .id();
    commands.entity(screen.screen.root).add_child(root);
    screen.content = Some(root);
    let Some(page) = list.pages.get(list.page) else {
        return;
    };
    // Positions count shown rows; the selection stays inside the visible ones.
    let shown = page.shown_rows();
    let selected_position = shown
        .iter()
        .position(|index| *index == list.row)
        .unwrap_or(0);
    if selected_position < screen.top {
        screen.top = selected_position;
    } else if selected_position >= screen.top + VISIBLE_ROWS {
        screen.top = selected_position + 1 - VISIBLE_ROWS;
    }
    let top = screen.top.min(shown.len().saturating_sub(1));

    let canvas = UiCanvas::new_child(screen.layers.clone(), 240.0, root);
    let z = UiWindowId::Options {
        depth: screen.depth,
    }
    .z_position()
        + 4.0;
    // `width` is the column width in native menu pixels; the fit takes
    // logical pixels, half of them.
    let mut label = |text: &str, color: FontColor, x: i16, y: i16, width: i16| {
        let handle = ui.mutable_label(
            &mut commands,
            &canvas,
            text,
            color,
            UiPointHighRes::new(x, y),
            z,
            1.0,
        );
        commands.entity(handle.root).insert(UiTextFit {
            max_width: f32::from(width) / 2.0,
        });
    };
    if list.layout == OptionListLayout::Dialog {
        let window = dialog_window(shown.len());
        let width = window.width as i16;
        label(
            &page.name,
            FontColor::White,
            window.x + 24,
            window.y + 16,
            width - 48,
        );
        for (position, index) in shown.iter().copied().enumerate().take(10) {
            let Some(row) = page.rows.get(index) else {
                continue;
            };
            let y = window.y + DIALOG_HEAD + DIALOG_ROW * position as i16;
            let color = if index == list.row {
                FontColor::White
            } else {
                FontColor::Normal
            };
            label(&row.label, color, window.x + 72, y, width - 96);
        }
        ui.hand_cursor(
            &mut commands,
            &canvas,
            (),
            UiPointHighRes::new(
                window.x + 16,
                window.y + DIALOG_HEAD + DIALOG_ROW * selected_position as i16 + 4,
            ),
            z + 0.5,
        );
        return;
    }
    if let Some(row) = page.rows.get(list.row) {
        label(&row.help, FontColor::White, 16, 13, HELP_WIDTH);
    }
    let page_line = if list.pages.len() > 1 {
        format!("{} ({}/{})", page.name, list.page + 1, list.pages.len())
    } else {
        page.name.clone()
    };
    label(&page_line, FontColor::Yellow, 62, PAGE_Y, LABEL_WIDTH);
    for (position, index) in shown
        .iter()
        .copied()
        .enumerate()
        .skip(top)
        .take(VISIBLE_ROWS)
    {
        let Some(row) = page.rows.get(index) else {
            continue;
        };
        let y = FIRST_ROW_Y + ROW_STEP * (position - top) as i16;
        let selected = index == list.row;
        let indent = INDENT_STEP * i16::from(row.indent);
        let label_color = match row.value {
            OptionListValue::Action if selected => FontColor::White,
            OptionListValue::Action => FontColor::Normal,
            _ => FontColor::Cyan,
        };
        label(
            &row.label,
            row.color.unwrap_or(label_color),
            62 + indent,
            y,
            LABEL_WIDTH - indent,
        );
        let value = match &row.value {
            OptionListValue::Choice { values, selected } => {
                values.get(*selected).cloned().unwrap_or_default()
            }
            OptionListValue::Range {
                min,
                value,
                min_label: Some(text),
                ..
            } if value == min => text.clone(),
            OptionListValue::Range { value, .. } => value.to_string(),
            OptionListValue::Text { value, .. } if value.is_empty() => "-".to_string(),
            OptionListValue::Text { value, .. } => value.clone(),
            OptionListValue::Detail(value) => value.clone(),
            OptionListValue::Action => continue,
        };
        let color = if selected {
            FontColor::White
        } else {
            FontColor::Normal
        };
        label(&value, row.color.unwrap_or(color), VALUE_X, y, VALUE_WIDTH);
    }
    let hand_y = FIRST_ROW_Y + ROW_STEP * selected_position.saturating_sub(top) as i16 + 4;
    let hand_x = 6 + INDENT_STEP
        * page
            .rows
            .get(list.row)
            .map_or(0, |row| i16::from(row.indent));
    ui.hand_cursor(
        &mut commands,
        &canvas,
        (),
        UiPointHighRes::new(hand_x, hand_y),
        z + 0.5,
    );
    let more_above = top > 0;
    let more_below = top + VISIBLE_ROWS < shown.len();
    for (shown, center, direction) in [
        (more_above, UP_ARROW, ArrowDirection::Up),
        (more_below, DOWN_ARROW, ArrowDirection::Down),
    ] {
        if shown {
            let arrow = spawn_arrow(&mut commands, &mut ui, &canvas, center, direction, z);
            commands
                .entity(arrow)
                .insert(UiVisibilityAnimation::blinking(ARROW_BLINK));
        }
    }
}
