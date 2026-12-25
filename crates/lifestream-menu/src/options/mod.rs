//! Options edits the graphics, stream API and language preferences in a screen modeled after Config.
//!
//! The title screen and Config open it through [`open`]. While [`OptionsMenu`]
//! exists, the screen owns menu input; its hosts skip their own input
//! handlers. Cancel removes the screen. Value changes write [`Preferences`] immediately and
//! [`GraphicsPlugin`](lifestream_render::graphics::GraphicsPlugin) applies them.
//!
//! | Row | Values | Left and Right |
//! | --- | --- | --- |
//! | Display | Windowed, Borderless | Select the value |
//! | Aspect ratio | [`AspectRatio::ALL`] | Step the value and select the resolution of the new ratio closest in area |
//! | Resolution | Resolutions of the aspect ratio that fit the primary monitor | Step the value; inactive in borderless mode |
//! | Anti-aliasing | Levels in [`SupportedAntiAliasing`] | Step the value |
//! | Frame rate | [`FrameRate`](lifestream_app::preferences::FrameRate) values Unlimited and Original | Select the value |
//! | Stream API | [`StreamApiAccess::ALL`](lifestream_app::preferences::StreamApiAccess::ALL) | Step the value; OK copies the access token to the clipboard |
//! | [`OptionsExtraRow`](crate::actions::OptionsExtraRow) | State text of a plugin | OK reports [`OptionsExtraRowActivated`] |
//! | Language | [`Language::ALL`] | Move the hand; OK selects, and the next scene change applies it |
//!
//! OK on a language that the game data does not hold plays the error sound and
//! opens a message box with the reason. OK or Cancel closes it.
//!
//! Left and Right clamp values; they do not wrap. For [`AspectRatio::Monitor`]
//! the resolutions are the standard resolutions with the ratio of the primary
//! monitor and the monitor resolution.

mod input;
pub(crate) mod layout;
mod render;

use crate::actions::OptionsExtraRowActivated;
use crate::option_list::{OptionList, OptionListSystems};
use lifestream_app::preferences::{AntiAliasing, AspectRatio, Resolution};
use lifestream_render::graphics::SupportedAntiAliasing;
use lifestream_ui::{
    draw::UiDrawTarget, handles::UiScreenHandle, resources::FontColor,
    text::mutable::ui_update_mutable_text, window::UiWindowId, LifestreamUi, UiPointHighRes,
    WindowMode,
};

use bevy::{camera::visibility::RenderLayers, prelude::*, window::Monitor};
use lifestream_formats::WindowCornerColors;
use lifestream_vfs::Language;

/// Owns the open Options screen until Cancel removes it.
///
/// [`open`] inserts it; [`input::input`] removes it and despawns the screen.
/// Hosts gate their input handlers on its absence.
#[derive(Resource, Debug)]
pub(crate) struct OptionsMenu {
    /// Selected row.
    row: OptionsRow,
    /// Screen root that owns the windows and the content.
    screen: UiScreenHandle,
    /// Root of the help text, rows and hand; [`render::render`] replaces it on every redraw.
    content: Option<Entity>,
    /// Whether the content must be drawn again on the next render.
    dirty: bool,
    /// Column of the hand on the language row in [`Language::ALL`], or `None` before the first move.
    language_column: Option<usize>,
    /// Whether the message box that rejects an unavailable language is open.
    notice: bool,
    /// Render layers of the Options windows.
    layers: RenderLayers,
}

impl OptionsMenu {
    /// Returns the column of the hand on the language row.
    ///
    /// The hand starts on the column of the language preference.
    fn language_column(&self, language: &Language) -> usize {
        self.language_column.unwrap_or_else(|| {
            Language::ALL
                .iter()
                .position(|entry| entry == language)
                .unwrap_or(0)
        })
    }
}

/// Orders Options after the menu input sample and after the hosts' input handlers.
///
/// A Cancel that closes Options cannot reach its host in the same update,
/// because the host ran before and skipped its input. The set runs before
/// [`ui_update_mutable_text`], so text that a redraw spawns gets its glyphs in
/// the same frame.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct OptionsSystems;

/// Identifies the selected Options row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OptionsRow {
    /// Selects windowed or borderless display.
    Display,
    /// Selects the aspect ratio of the game area.
    AspectRatio,
    /// Selects the windowed size.
    Resolution,
    /// Selects the multisample count.
    AntiAliasing,
    /// Selects the limit of the drawn frames per second.
    FrameRate,
    /// Selects the access of stream tools.
    StreamApi,
    /// Opens the screen of the plugin that added [`OptionsExtraRow`](crate::actions::OptionsExtraRow).
    Extra,
    /// Selects the game language.
    Language,
}

impl OptionsRow {
    /// Rows in display order.
    const ALL: [Self; 8] = [
        Self::Display,
        Self::AspectRatio,
        Self::Resolution,
        Self::AntiAliasing,
        Self::FrameRate,
        Self::StreamApi,
        Self::Extra,
        Self::Language,
    ];

    /// Returns the shown rows in display order; `extra` tells whether [`OptionsExtraRow`](crate::actions::OptionsExtraRow) exists.
    fn shown(extra: bool) -> impl Iterator<Item = Self> {
        Self::ALL
            .into_iter()
            .filter(move |row| extra || *row != Self::Extra)
    }

    /// Returns the display position of the row among the shown rows.
    fn index(&self, extra: bool) -> usize {
        Self::shown(extra).position(|row| row == *self).unwrap_or(0)
    }

    /// Returns the shown row `direction` steps away, wrapping at both ends.
    fn adjacent(&self, direction: i8, extra: bool) -> Self {
        let count = Self::shown(extra).count() as isize;
        let index = (self.index(extra) as isize + isize::from(direction)).rem_euclid(count);
        Self::shown(extra)
            .nth(index as usize)
            .unwrap_or(Self::Display)
    }
}

/// Registers the Options systems.
pub(super) fn register(app: &mut App) {
    app.add_message::<OptionsExtraRowActivated>()
        .configure_sets(
            Update,
            OptionsSystems
                .after(crate::input::sample)
                .after(crate::party::PartyMenuSystems::Update)
                .before(OptionListSystems)
                .before(ui_update_mutable_text),
        )
        .add_systems(
            Update,
            (
                input::input.run_if(not(resource_exists::<OptionList>)),
                render::render,
            )
                .chain()
                .in_set(OptionsSystems)
                .run_if(resource_exists::<OptionsMenu>),
        );
}

/// Opens Options above every party-menu window with the given window colors.
pub(crate) fn open(commands: &mut Commands, ui: &mut LifestreamUi, colors: &WindowCornerColors) {
    let screen = ui.spawn_screen(commands, ());
    for rect in [layout::HEADER_WINDOW, layout::SETTINGS_WINDOW] {
        ui.spawn_screen_window_with_colors(
            commands,
            &screen,
            UiWindowId::Options { depth: 0 },
            rect,
            WindowMode::Normal,
            colors,
            (),
        );
    }
    let title = ui.spawn_screen_window_with_colors(
        commands,
        &screen,
        UiWindowId::Options { depth: 1 },
        layout::TITLE_WINDOW,
        WindowMode::Normal,
        colors,
        (),
    );
    ui.label(
        commands,
        &title.surface,
        ui.text.lifestream.options.title,
        FontColor::White,
        UiPointHighRes::new(32, 13),
        5.0,
        1.0,
    );
    commands.insert_resource(OptionsMenu {
        row: OptionsRow::Display,
        screen,
        content: None,
        dirty: true,
        language_column: None,
        notice: false,
        layers: title.surface.render_layers().clone(),
    });
}

/// Returns the windowed resolutions that Options offers for `ratio` in ascending area.
///
/// Only resolutions that fit `monitor` are offered; when none fits, the
/// smallest resolution of the ratio is offered. Without monitor information
/// every resolution of the ratio is offered. [`AspectRatio::Monitor`] offers
/// the standard resolutions with the monitor's ratio and the monitor
/// resolution, or no resolution without monitor information.
fn resolutions(ratio: &AspectRatio, monitor: Option<&Monitor>) -> Vec<Resolution> {
    let mut list: Vec<Resolution> = match ratio.ratio() {
        Some(_) => ratio.resolutions().to_vec(),
        None => {
            let Some(monitor) = monitor else {
                return Vec::new();
            };
            let native = Resolution::new(monitor.physical_width, monitor.physical_height);
            let (width, height) = (u64::from(native.width), u64::from(native.height));
            let mut list: Vec<Resolution> = AspectRatio::ALL
                .iter()
                .flat_map(AspectRatio::resolutions)
                .filter(|resolution| {
                    u64::from(resolution.width) * height == u64::from(resolution.height) * width
                })
                .cloned()
                .collect();
            if !list.contains(&native) {
                list.push(native);
            }
            list
        }
    };
    list.sort_by_key(area);
    let Some(monitor) = monitor else {
        return list;
    };
    let fitting: Vec<Resolution> = list
        .iter()
        .filter(|resolution| {
            resolution.width <= monitor.physical_width
                && resolution.height <= monitor.physical_height
        })
        .cloned()
        .collect();
    if fitting.is_empty() {
        list.truncate(1);
        return list;
    }
    fitting
}

/// Returns the area of `resolution` in physical pixels.
fn area(resolution: &Resolution) -> u64 {
    u64::from(resolution.width) * u64::from(resolution.height)
}

/// Returns the position of the entry in `list` closest in area to `current`.
fn closest_resolution(list: &[Resolution], current: &Resolution) -> Option<usize> {
    list.iter()
        .enumerate()
        .min_by_key(|(_, resolution)| area(resolution).abs_diff(area(current)))
        .map(|(index, _)| index)
}

/// Returns the anti-aliasing levels that Options offers.
///
/// Without [`SupportedAntiAliasing`] only the counts that every GPU supports are offered.
fn anti_aliasing_levels(supported: Option<&SupportedAntiAliasing>) -> Vec<AntiAliasing> {
    supported.map_or_else(
        || vec![AntiAliasing::Off, AntiAliasing::X4],
        |supported| supported.levels.clone(),
    )
}

/// Returns the position in `levels` of the level that the cameras use for `current`.
fn shown_anti_aliasing(levels: &[AntiAliasing], current: &AntiAliasing) -> usize {
    levels
        .iter()
        .position(|level| level == current)
        .or_else(|| levels.iter().position(|level| *level == AntiAliasing::X4))
        .unwrap_or(0)
}
