//! Options input moves the selection, changes values and closes the screen.

use super::{
    anti_aliasing_levels, closest_resolution, resolutions, shown_anti_aliasing, OptionsMenu,
    OptionsRow,
};
use crate::actions::{OptionsExtraRow, OptionsExtraRowActivated};
use crate::input::MenuInput;
use lifestream_app::player_input::InputButton;
use lifestream_app::preferences::{
    AspectRatio, CopyStreamApiToken, DisplayMode, FrameRate, Preferences, StreamApiAccess,
};
use lifestream_app::vfs::VFS;
use lifestream_media::audio::{PlaySound, SoundEffect};
use lifestream_render::graphics::SupportedAntiAliasing;

use bevy::{
    prelude::*,
    window::{Monitor, PrimaryMonitor},
};
use lifestream_vfs::Language;

/// Handles Options input and marks the content for a redraw after a change.
///
/// Cancel despawns the screen and removes [`OptionsMenu`]; the hosts resume
/// their input in the next update. Value changes write [`Preferences`] only when the value
/// differs, so unchanged input does not trigger the preference consumers.
pub(super) fn input(
    mut commands: Commands,
    input: Res<MenuInput>,
    mut menu: ResMut<OptionsMenu>,
    mut preferences: ResMut<Preferences>,
    supported: Option<Res<SupportedAntiAliasing>>,
    monitors: Query<&Monitor, With<PrimaryMonitor>>,
    mut sounds: MessageWriter<PlaySound>,
    mut tokens: MessageWriter<CopyStreamApiToken>,
    extra: Option<Res<OptionsExtraRow>>,
    mut activations: MessageWriter<OptionsExtraRowActivated>,
    vfs: Res<VFS>,
) {
    if menu.notice {
        if input.was_pressed(InputButton::Ok) || input.was_pressed(InputButton::Cancel) {
            menu.notice = false;
            menu.dirty = true;
            sounds.write(PlaySound::menu(SoundEffect::Back));
        }
        return;
    }
    if input.was_pressed(InputButton::Cancel) {
        sounds.write(PlaySound::menu(SoundEffect::Back));
        commands.entity(menu.screen.root).despawn();
        commands.remove_resource::<OptionsMenu>();
        return;
    }
    if menu.row == OptionsRow::Language && input.was_pressed(InputButton::Ok) {
        let column = menu.language_column(&preferences.language);
        let selected = Language::ALL
            .get(column)
            .filter(|language| vfs.vfs.installed.contains(language))
            .cloned();
        if let Some(language) = selected {
            if language != preferences.language {
                preferences.language = language;
            }
            sounds.write(PlaySound::menu(SoundEffect::Confirm));
        } else {
            menu.notice = true;
            sounds.write(PlaySound::menu(SoundEffect::Error));
        }
        menu.dirty = true;
        return;
    }
    if menu.row == OptionsRow::StreamApi && input.was_pressed(InputButton::Ok) {
        tokens.write(CopyStreamApiToken);
        sounds.write(PlaySound::menu(SoundEffect::Confirm));
        return;
    }
    if menu.row == OptionsRow::Extra && input.was_pressed(InputButton::Ok) {
        activations.write(OptionsExtraRowActivated);
        sounds.write(PlaySound::menu(SoundEffect::Cursor));
        return;
    }
    let vertical = if input.was_pressed_or_repeated(InputButton::Up) {
        -1
    } else if input.was_pressed_or_repeated(InputButton::Down) {
        1
    } else {
        0
    };
    if vertical != 0 {
        menu.row = menu.row.adjacent(vertical, extra.is_some());
        menu.dirty = true;
        sounds.write(PlaySound::menu(SoundEffect::Cursor));
        return;
    }
    let horizontal: i8 = if input.was_pressed_or_repeated(InputButton::Left) {
        -1
    } else if input.was_pressed_or_repeated(InputButton::Right) {
        1
    } else {
        return;
    };
    let monitor = monitors.iter().next();
    let graphics = &preferences.graphics;
    let changed = match menu.row {
        OptionsRow::Display => {
            let display = if horizontal < 0 {
                DisplayMode::Windowed
            } else {
                DisplayMode::Borderless
            };
            (graphics.display != display).then(|| {
                preferences.graphics.display = display;
            })
        }
        OptionsRow::AspectRatio => {
            let ratios = &AspectRatio::ALL;
            let index = ratios
                .iter()
                .position(|ratio| *ratio == graphics.aspect_ratio)
                .unwrap_or(0)
                .saturating_add_signed(isize::from(horizontal))
                .min(ratios.len().saturating_sub(1));
            ratios
                .get(index)
                .filter(|ratio| **ratio != graphics.aspect_ratio)
                .cloned()
                .map(|ratio| {
                    let list = resolutions(&ratio, monitor);
                    let resolution = closest_resolution(&list, &graphics.resolution)
                        .and_then(|index| list.get(index))
                        .cloned()
                        .unwrap_or(graphics.resolution);
                    (ratio, resolution)
                })
                .map(|(ratio, resolution)| {
                    preferences.graphics.aspect_ratio = ratio;
                    preferences.graphics.resolution = resolution;
                })
        }
        OptionsRow::Resolution => {
            if graphics.display == DisplayMode::Borderless {
                sounds.write(PlaySound::menu(SoundEffect::Error));
                return;
            }
            let list = resolutions(&graphics.aspect_ratio, monitor);
            // A resolution outside the list first moves to the closest entry.
            let index = match list.iter().position(|entry| *entry == graphics.resolution) {
                Some(index) => Some(
                    index
                        .saturating_add_signed(isize::from(horizontal))
                        .min(list.len().saturating_sub(1)),
                ),
                None => closest_resolution(&list, &graphics.resolution),
            };
            index
                .and_then(|index| list.get(index))
                .filter(|resolution| **resolution != graphics.resolution)
                .cloned()
                .map(|resolution| {
                    preferences.graphics.resolution = resolution;
                })
        }
        OptionsRow::AntiAliasing => {
            let levels = anti_aliasing_levels(supported.as_deref());
            let shown = shown_anti_aliasing(&levels, &graphics.anti_aliasing);
            let index = shown
                .saturating_add_signed(isize::from(horizontal))
                .min(levels.len().saturating_sub(1));
            levels
                .get(index)
                .filter(|level| **level != graphics.anti_aliasing)
                .cloned()
                .map(|level| {
                    preferences.graphics.anti_aliasing = level;
                })
        }
        OptionsRow::FrameRate => {
            let frame_rate = if horizontal < 0 {
                FrameRate::Unlimited
            } else {
                FrameRate::Original
            };
            (graphics.frame_rate != frame_rate).then(|| {
                preferences.graphics.frame_rate = frame_rate;
            })
        }
        OptionsRow::StreamApi => {
            let values = &StreamApiAccess::ALL;
            let access = preferences.stream_api.access;
            let index = values
                .iter()
                .position(|value| *value == access)
                .unwrap_or(0)
                .saturating_add_signed(isize::from(horizontal))
                .min(values.len().saturating_sub(1));
            values
                .get(index)
                .filter(|value| **value != access)
                .map(|value| {
                    preferences.stream_api.access = *value;
                })
        }
        OptionsRow::Extra => None,
        OptionsRow::Language => {
            let column = menu.language_column(&preferences.language);
            let moved = column
                .saturating_add_signed(isize::from(horizontal))
                .min(Language::ALL.len() - 1);
            (moved != column).then(|| {
                menu.language_column = Some(moved);
            })
        }
    };
    if changed.is_some() {
        menu.dirty = true;
        sounds.write(PlaySound::menu(SoundEffect::Cursor));
    }
}
