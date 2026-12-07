//! Main-screen menu entry construction.
//!
//! This module owns the static boot-menu entry list, the loading system that
//! starts menu construction, and the helper that spawns menu text plus the hand
//! cursor. The runtime [`MainScreenMenu`] resource tracks selection state while
//! each spawned entry root carries a marker used by later systems to find a
//! specific row.

use super::{camera::MAIN_SCREEN_HEIGHT, MainScreenEntity, MainScreenSelection};

use crate::save_browser::new_game_plus_availability;
use crate::widgets::{spawn_arrow, ArrowDirection};
use lifestream_app::game::save::{NativeFileStatus, NativeSaveDirectory};
use lifestream_localization::Localization;
use lifestream_render::layer::UiPlane;
use lifestream_ui::{canvas::UiCanvas, resources::FontColor, LifestreamUi, UiPointLowRes};

use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;
use std::iter;

/// Defines a boot-menu row as label selector, selection event, entry marker, and enabled flag.
type MainScreenMenuEntryDefinition = (
    fn(&Localization) -> &'static str,
    MainScreenSelection,
    MainScreenMenuEntryMarker,
    bool,
);

/// Main-screen menu rows in display order.
///
/// Right and Left switch the `NEW GAME` row between its variants: `NEW GAME`,
/// `NEW GAME+` when a save qualifies, and the [`NewGameVariants`] of plugins.
const MAIN_SCREEN_MENU_ENTRIES: [MainScreenMenuEntryDefinition; 3] = [
    (
        |text| text.game.title.new_game,
        MainScreenSelection::NewGame,
        MainScreenMenuEntryMarker::Variant(0),
        true,
    ),
    (
        |text| text.game.title.continue_game,
        MainScreenSelection::Continue,
        MainScreenMenuEntryMarker::Continue,
        false,
    ),
    (
        |text| text.lifestream.title.options,
        MainScreenSelection::Options,
        MainScreenMenuEntryMarker::Options,
        true,
    ),
];

/// Distance from the `NEW GAME` label end to the center of the right arrow in logical screen pixels.
///
/// The label width includes the advance after the last letter, so the right
/// side needs a smaller distance than the left for the same visible space.
const RIGHT_ARROW_GAP: f32 = 2.5;

/// Distance from the label start to the center of the left arrow in logical screen pixels.
const LEFT_ARROW_GAP: f32 = 4.0;

/// Vertical offset from the label top to the center of its switch arrow in logical screen pixels.
///
/// Capital letters span about rows 1 to 9 below the label top, so their center is 5 pixels down.
const ARROW_Y_OFFSET: f32 = 5.0;

/// X coordinate for boot-menu labels in logical screen pixels.
///
/// Source: boot-menu low-resolution text position constant.
const MENU_TEXT_X: f32 = 133.0;

/// Y coordinate for the first boot-menu label in logical screen pixels.
///
/// Source: boot-menu low-resolution text position constant for `NEW GAME`.
const MENU_TEXT_START_Y: f32 = 96.0;

/// Vertical spacing between boot-menu labels in logical screen pixels.
///
/// Source: the difference between the `NEW GAME` and `Continue` text position
/// constants, `109 - 96`.
const MENU_TEXT_LINE_HEIGHT: f32 = 13.0;

/// Horizontal offset from label X to cursor X in logical screen pixels.
const CURSOR_X_OFFSET_FROM_TEXT: f32 = 26.0;

/// X coordinate for the hand cursor in logical screen pixels.
const CURSOR_X: f32 = MENU_TEXT_X - CURSOR_X_OFFSET_FROM_TEXT;

/// Describes a variant that a plugin adds to the `NEW GAME` row.
#[derive(Debug, Clone)]
pub struct NewGameVariant {
    /// Label of the row while the variant is selected.
    pub label: String,
    /// Id that [`MainScreenSelection::Extension`] carries when the player confirms the variant.
    pub id: u16,
}

/// Lists the variants that plugins add to the `NEW GAME` row, after
/// `NEW GAME+`, in display order.
///
/// Plugins fill it at startup; the main screen reads it when it spawns its
/// menu. A confirmed variant emits [`MainScreenSelection::Extension`] with its
/// id, and its plugin starts the game, for example with
/// [`super::StartNewGame`]. The vanilla game registers none.
#[derive(Resource, Debug, Clone, Default)]
pub struct NewGameVariants(pub Vec<NewGameVariant>);

/// Runtime state for the main-screen menu.
///
/// Produced by [`main_screen_spawn_scene`], consumed by
/// [`super::input::main_screen_handle_input`], and removed by
/// [`main_screen_clear_menu`] when the main screen unloads.
#[derive(Resource, Debug)]
pub(crate) struct MainScreenMenu {
    /// Entries in display order, with cursor coordinates in Bevy world units.
    pub(crate) entries: Vec<MainScreenMenuResourceEntry>,
    /// Selected entry index into [`MainScreenMenu::entries`].
    ///
    /// Stays valid while [`MainScreenMenu::entries`] is not empty.
    pub(crate) selected: usize,
    /// Selections of the `NEW GAME` row variants in switch order; the first is
    /// [`MainScreenSelection::NewGame`].
    pub(crate) variants: Vec<MainScreenSelection>,
    /// Index of the shown variant into [`MainScreenMenu::variants`].
    pub(crate) variant: usize,
}

/// Stores runtime data needed to confirm or navigate to a menu entry.
#[derive(Debug, Clone)]
pub(crate) struct MainScreenMenuResourceEntry {
    /// Cursor hand X translation in Bevy world units.
    pub(crate) cursor_x: f32,
    /// Cursor hand Y translation in Bevy world units.
    pub(crate) cursor_y: f32,
    /// Whether the row can emit [`MainScreenSelection`] on confirm.
    pub(crate) enabled: bool,
    /// Selection message payload emitted when this row is confirmed.
    ///
    /// The `NEW GAME` row holds the selection of its shown variant.
    pub(crate) selection: MainScreenSelection,
}

/// Marker component for a main-screen menu row.
///
/// Stored on spawned text roots and switch arrows so Bevy queries can find a
/// row without depending on its display text or row index. Entities marked
/// [`Self::Variant`] are visible only while the `NEW GAME` row shows that
/// variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Component)]
pub(crate) enum MainScreenMenuEntryMarker {
    /// Identifies the label and the switch arrows of a `NEW GAME` row variant,
    /// by index into [`MainScreenMenu::variants`].
    Variant(usize),
    /// Identifies the `Continue` row.
    Continue,
    /// Identifies the `Options` row.
    Options,
}

/// Marker component for the main-screen hand cursor sprite.
///
/// Spawned by [`spawn_main_screen_menu`]. It stays present while the main
/// screen is visible and does not latch gameplay selection state.
#[derive(Component, Debug, Clone)]
pub(crate) struct MainScreenCursorHand;

/// Spawns main-screen text and cursor entities.
///
/// Runs during [`super::TitlePhase::Ready`] entry after
/// [`lifestream_app::state::AppState::Running`] has made [`GuiResources`] available.
pub(crate) fn main_screen_spawn_scene(
    mut commands: Commands,
    mut ui: LifestreamUi,
    directory: Res<NativeSaveDirectory>,
    variants: Option<Res<NewGameVariants>>,
    previous: Query<Entity, Or<(With<MainScreenMenuEntryMarker>, With<MainScreenCursorHand>)>>,
) {
    for entity in &previous {
        commands.entity(entity).try_despawn();
    }
    spawn_main_screen_menu(
        &mut commands,
        &mut ui,
        directory
            .availability()
            .contains(&NativeFileStatus::Readable),
        new_game_plus_availability(&directory).contains(&NativeFileStatus::Readable),
        variants.as_deref(),
    );
}

/// Removes runtime main-screen menu state.
///
/// Runs when [`super::TitlePhase::Exit`] starts and when the title scene ends.
pub(crate) fn main_screen_clear_menu(mut commands: Commands) {
    commands.remove_resource::<MainScreenMenu>();
}

/// Positions the main-screen cursor on the selected menu entry.
///
/// Runs after [`super::input::main_screen_handle_input`] during
/// [`super::TitlePhase::Ready`] so the cursor follows selection changes
/// in the same frame.
pub(crate) fn main_screen_position_cursor(
    menu: Res<MainScreenMenu>,
    mut cursors: Query<&mut Transform, With<MainScreenCursorHand>>,
) {
    let Some(entry) = menu.entries.get(menu.selected) else {
        return;
    };

    for mut transform in &mut cursors {
        transform.translation.x = entry.cursor_x;
        transform.translation.y = entry.cursor_y;
    }
}

/// Spawns the configured main-screen menu entries and selection cursor.
///
/// Text roots use top-left logical screen coordinates converted to the
/// main-screen camera's bottom-left Bevy viewport. The cursor is positioned by
/// [`main_screen_position_cursor`] after the menu enters the running phase.
/// The `NEW GAME` row gets a hidden label for each further variant
/// (`NEW GAME+` when `new_game_plus_available` is set, then the plugin
/// `variants`) and the switch arrows: the field helper arrow in the white hand
/// palette at 70 % size, rotated from pointing down to pointing right or left.
pub(crate) fn spawn_main_screen_menu(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    continue_available: bool,
    new_game_plus_available: bool,
    variants: Option<&NewGameVariants>,
) {
    let layer = RenderLayers::layer(UiPlane::Title.id());
    let canvas = UiCanvas::new(layer, MAIN_SCREEN_HEIGHT);
    let mut resource_entries = Vec::new();

    for (index, (label, selection, marker, enabled)) in MAIN_SCREEN_MENU_ENTRIES.iter().enumerate()
    {
        let enabled =
            *enabled || (*selection == MainScreenSelection::Continue && continue_available);
        let y = MENU_TEXT_START_Y + MENU_TEXT_LINE_HEIGHT * index as f32;
        let text = label(&ui.text);
        let text_root = ui.label(
            commands,
            &canvas,
            text,
            if enabled {
                FontColor::White
            } else {
                FontColor::Normal
            },
            UiPointLowRes::new(MENU_TEXT_X, y),
            3.0,
            1.0,
        );
        commands
            .entity(text_root.root)
            .insert((MainScreenEntity::new(), *marker));
        let cursor_translation = canvas.cursor_hand_position(UiPointLowRes::new(CURSOR_X, y), 4.0);
        resource_entries.push(MainScreenMenuResourceEntry {
            cursor_x: cursor_translation.x,
            cursor_y: cursor_translation.y,
            enabled,
            selection: *selection,
        });
    }

    // Labels of the variants after `NEW GAME`, with their selections.
    let mut labels = Vec::new();
    if new_game_plus_available {
        labels.push((
            format!(
                "{}{}",
                ui.text.game.title.new_game, ui.text.lifestream.title.new_game_plus_suffix
            ),
            MainScreenSelection::NewGamePlus,
        ));
    }
    for variant in variants.iter().flat_map(|variants| &variants.0) {
        labels.push((
            variant.label.clone(),
            MainScreenSelection::Extension(variant.id),
        ));
    }
    let variant_selections: Vec<MainScreenSelection> = iter::once(MainScreenSelection::NewGame)
        .chain(labels.iter().map(|(_, selection)| *selection))
        .collect();
    spawn_variant_switch(commands, ui, &canvas, &labels);

    // The cursor starts on `Continue`, so a confirm opens the save browser
    // and an Up press moves to `NEW GAME`. It starts there also when no
    // save is readable; confirming the disabled row plays the error sound.
    let selected = resource_entries
        .iter()
        .position(|entry| entry.selection == MainScreenSelection::Continue)
        .unwrap_or(0);
    let menu = MainScreenMenu {
        entries: resource_entries,
        selected,
        variants: variant_selections,
        variant: 0,
    };
    ui.hand_cursor(
        commands,
        &canvas,
        (MainScreenEntity::new(), MainScreenCursorHand),
        UiPointLowRes::new(0.0, 0.0),
        4.0,
    );
    commands.insert_resource(menu);
}

/// Spawns the hidden labels of the `NEW GAME` row variants after the first and
/// the switch arrows of every variant.
///
/// A variant shows a right arrow when a later variant exists and a left arrow
/// when an earlier one exists. Only the arrows of the first variant start
/// visible.
fn spawn_variant_switch(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    canvas: &UiCanvas,
    labels: &[(String, MainScreenSelection)],
) {
    let mut widths = vec![ui.label_width(canvas, ui.text.game.title.new_game)];
    for (index, (text, _)) in labels.iter().enumerate() {
        let label = ui.label(
            commands,
            canvas,
            text,
            FontColor::White,
            UiPointLowRes::new(MENU_TEXT_X, MENU_TEXT_START_Y),
            3.0,
            1.0,
        );
        commands.entity(label.root).insert((
            MainScreenEntity::new(),
            MainScreenMenuEntryMarker::Variant(index + 1),
            Visibility::Hidden,
        ));
        widths.push(ui.label_width(canvas, text));
    }

    let arrow_y = MENU_TEXT_START_Y + ARROW_Y_OFFSET;
    let last = widths.len() - 1;
    let mut arrows = Vec::new();
    for (index, width) in widths.iter().enumerate() {
        let visibility = if index == 0 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if index < last {
            arrows.push((
                MENU_TEXT_X + width + RIGHT_ARROW_GAP,
                ArrowDirection::Right,
                index,
                visibility,
            ));
        }
        if index > 0 {
            arrows.push((
                MENU_TEXT_X - LEFT_ARROW_GAP,
                ArrowDirection::Left,
                index,
                visibility,
            ));
        }
    }
    for (center_x, direction, index, visibility) in arrows {
        let arrow = spawn_arrow(
            commands,
            ui,
            canvas,
            Vec2::new(center_x, arrow_y),
            direction,
            3.0,
        );
        commands.entity(arrow).insert((
            MainScreenEntity::new(),
            MainScreenMenuEntryMarker::Variant(index),
            visibility,
        ));
    }
}
