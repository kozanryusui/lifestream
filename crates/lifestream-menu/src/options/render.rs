//! Options content draws in 640-by-480 menu coordinates with the Config layout.
//!
//! Row labels start at `(62, 79 + 40 * row)` and values at x `264`, like the
//! Config rows. The aspect ratio, resolution and stream API
//! rows show the current value only. Anti-aliasing values use the 104-pixel Config stride; the
//! display and frame rate values use 136 pixels, because `Windowed` and
//! `Unlimited` are wider than 104 pixels.
//! Language values fill two lines of two columns with the display stride, so
//! the hand fits between the names. Languages without installed files use
//! [`FontColor::Red`].
//! The selected value uses [`FontColor::White`], the other values
//! [`FontColor::Normal`].

use super::{anti_aliasing_levels, shown_anti_aliasing, OptionsMenu, OptionsRow};
use crate::actions::OptionsExtraRow;
use lifestream_app::preferences::{
    AntiAliasing, AspectRatio, DisplayMode, FrameRate, Preferences, StreamApiAccess,
};
use lifestream_app::vfs::VFS;
use lifestream_render::graphics::SupportedAntiAliasing;
use lifestream_ui::{
    canvas::UiCanvas,
    handles::UiScreenHandle,
    resources::{FontColor, UiArtSet},
    settings::FixedWindowColors,
    window::UiWindowId,
    LifestreamUi, UiPointHighRes, UiRectHighRes, WindowMode,
};

use bevy::prelude::*;
use lifestream_formats::{WindowColor, WindowCornerColors};
use lifestream_vfs::Language;

/// Distance between rows in native menu pixels.
const ROW_STEP: i16 = 40;
/// X of the first language column in native menu pixels, the value column of the rows.
const LANGUAGE_X: i16 = 264;
/// Distance between the language columns in native menu pixels, the Display stride.
const LANGUAGE_STRIDE: i16 = 136;
/// Distance from the hand to the language it points at in native menu pixels.
const LANGUAGE_HAND_GAP: i16 = 40;

/// Returns the offset of a language name from the language row in native menu pixels.
///
/// Languages fill two columns per line, so the hand fits between the names.
fn language_offset(column: usize) -> (i16, i16) {
    let line = (column / 2) as i16;
    let side = (column % 2) as i16;
    (LANGUAGE_X + LANGUAGE_STRIDE * side, ROW_STEP * line)
}

/// Redraws the help text, rows and hand cursor when [`OptionsMenu`] exists and is dirty.
pub(super) fn render(
    mut commands: Commands,
    mut ui: LifestreamUi,
    menu: Option<ResMut<OptionsMenu>>,
    preferences: Res<Preferences>,
    supported: Option<Res<SupportedAntiAliasing>>,
    vfs: Res<VFS>,
    extra: Option<Res<OptionsExtraRow>>,
) {
    // Cancel in the same update removes the menu before this system runs.
    let Some(mut menu) = menu else {
        return;
    };
    if !menu.dirty && !extra.as_ref().is_some_and(|extra| extra.is_changed()) {
        return;
    }
    menu.dirty = false;
    if let Some(content) = menu.content.take() {
        commands.entity(content).despawn();
    }
    let root = commands
        .spawn((Transform::default(), Visibility::Inherited))
        .id();
    commands.entity(menu.screen.root).add_child(root);
    menu.content = Some(root);
    let canvas = UiCanvas::new_child(menu.layers.clone(), 240.0, root);
    // Content draws inside the band of the help and body windows, above their chrome.
    let z = UiWindowId::Options { depth: 0 }.z_position() + 4.0;
    let row = menu.row.index(extra.is_some());
    let text = &ui.text.lifestream.options;
    // The texts of the extra row come from its plugin, not from the UI texts.
    let text_index = |row: &OptionsRow| row.index(false);
    let help = match (&menu.row, &extra) {
        (OptionsRow::Extra, Some(extra)) => Some(extra.help.as_str()),
        (row, _) => text.help.get(text_index(row)).copied(),
    };
    if let Some(help) = help {
        ui.label(
            &mut commands,
            &canvas,
            help,
            FontColor::White,
            UiPointHighRes::new(16, 13),
            z,
            1.0,
        );
    }
    // On the language row the hand points at a language instead of the row label.
    let (hand_x, hand_line) = if menu.row == OptionsRow::Language {
        let (x, line) = language_offset(menu.language_column(&preferences.language));
        (x - LANGUAGE_HAND_GAP, line)
    } else {
        (6, 0)
    };
    ui.hand_cursor(
        &mut commands,
        &canvas,
        (),
        UiPointHighRes::new(hand_x, 83 + ROW_STEP * row as i16 + hand_line),
        z + 0.5,
    );

    let graphics = &preferences.graphics;
    for (index, option) in OptionsRow::shown(extra.is_some()).enumerate() {
        let y = 79 + ROW_STEP * index as i16;
        let label = match (&option, &extra) {
            (OptionsRow::Extra, Some(extra)) => Some(extra.label.as_str()),
            (row, _) => text.rows.get(text_index(row)).copied(),
        };
        if let Some(label) = label {
            ui.label(
                &mut commands,
                &canvas,
                label,
                FontColor::Cyan,
                UiPointHighRes::new(62, y),
                z,
                1.0,
            );
        }
        let (values, selected, stride): (Vec<String>, Option<usize>, i16) = match option {
            OptionsRow::Display => (
                vec![text.windowed.to_string(), text.borderless.to_string()],
                Some(match graphics.display {
                    DisplayMode::Windowed => 0,
                    DisplayMode::Borderless => 1,
                }),
                136,
            ),
            OptionsRow::AspectRatio => {
                let label = match graphics.aspect_ratio {
                    AspectRatio::Standard => "4:3",
                    AspectRatio::Wide16x10 => "16:10",
                    AspectRatio::Wide16x9 => "16:9",
                    AspectRatio::Ultrawide21x9 => "21:9",
                    AspectRatio::Ultrawide32x9 => "32:9",
                    AspectRatio::Monitor => text.monitor,
                };
                (vec![label.to_string()], Some(0), 0)
            }
            OptionsRow::Resolution => {
                let resolution = &graphics.resolution;
                // Borderless mode ignores the size, so no value is highlighted.
                let active = graphics.display == DisplayMode::Windowed;
                (
                    vec![format!("{}x{}", resolution.width, resolution.height)],
                    active.then_some(0),
                    0,
                )
            }
            OptionsRow::AntiAliasing => {
                let levels = anti_aliasing_levels(supported.as_deref());
                let shown = shown_anti_aliasing(&levels, &graphics.anti_aliasing);
                (
                    levels
                        .iter()
                        .map(|level| {
                            match level {
                                AntiAliasing::Off => text.off,
                                AntiAliasing::X2 => "2x",
                                AntiAliasing::X4 => "4x",
                                AntiAliasing::X8 => "8x",
                            }
                            .to_string()
                        })
                        .collect(),
                    Some(shown),
                    104,
                )
            }
            OptionsRow::FrameRate => (
                vec![text.unlimited.to_string(), text.original.to_string()],
                Some(match graphics.frame_rate {
                    FrameRate::Unlimited => 0,
                    FrameRate::Original => 1,
                }),
                136,
            ),
            OptionsRow::StreamApi => {
                let label = match preferences.stream_api.access {
                    StreamApiAccess::Off => text.off,
                    StreamApiAccess::ReadOnly => text.read_only,
                    StreamApiAccess::Actions => text.read_and_actions,
                };
                (vec![label.to_string()], Some(0), 0)
            }
            OptionsRow::Extra => (
                extra.iter().map(|extra| extra.value.clone()).collect(),
                Some(0),
                0,
            ),
            OptionsRow::Language => (
                ui.text
                    .lifestream
                    .options
                    .language_names
                    .iter()
                    .map(|name| name.to_string())
                    .collect(),
                Language::ALL
                    .iter()
                    .position(|language| *language == preferences.language),
                0,
            ),
        };
        for (position, value) in values.iter().enumerate() {
            let point = if option == OptionsRow::Language {
                let (x, line) = language_offset(position);
                UiPointHighRes::new(x, y + line)
            } else {
                UiPointHighRes::new(264 + stride * position as i16, y)
            };
            ui.label(
                &mut commands,
                &canvas,
                value,
                if selected == Some(position) {
                    FontColor::White
                } else if option == OptionsRow::Language
                    && Language::ALL
                        .get(position)
                        .is_none_or(|language| !vfs.vfs.installed.contains(language))
                {
                    FontColor::Red
                } else {
                    FontColor::Normal
                },
                point,
                z,
                1.0,
            );
        }
    }
    if menu.notice {
        spawn_notice(&mut commands, &mut ui, root);
    }
}

/// Spawns the message box that rejects an unavailable language, centered on the screen.
fn spawn_notice(commands: &mut Commands, ui: &mut LifestreamUi, root: Entity) {
    let lines = ui.text.lifestream.options.language_unavailable;
    // Glyph advances use logical pixels, half the native window dimensions.
    let width = lines
        .iter()
        .map(|line| ui.label_advance(line, &UiArtSet::High) * 2.0)
        .fold(0.0_f32, f32::max)
        + 27.0;
    let height = 77.0;
    let colors = WindowCornerColors {
        upper_left: WindowColor::new(0x70, 0, 0xb0),
        upper_right: WindowColor::new(0x70, 0, 0x50),
        lower_left: WindowColor::new(0x70, 0, 0x80),
        lower_right: WindowColor::new(0x70, 0, 0x20),
    };
    let window = ui.spawn_screen_window_with_colors(
        commands,
        &UiScreenHandle { root },
        UiWindowId::Options { depth: 2 },
        UiRectHighRes::new(
            (320.0 - width / 2.0) as i16,
            (240.0 - height / 2.0) as i16,
            width as u16,
            height as u16,
        ),
        WindowMode::Normal,
        &colors,
        FixedWindowColors,
    );
    for (row, line) in lines.iter().enumerate() {
        ui.label(
            commands,
            &window.surface,
            line,
            FontColor::White,
            UiPointHighRes::new(13, 13 + 26 * row as i16),
            5.0,
            1.0,
        );
    }
}
