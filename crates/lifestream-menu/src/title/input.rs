//! Main-screen input handling.
//!
//! This module owns menu navigation and confirmation while the boot main screen
//! is running. It updates the selected menu entry and confirms that entry on
//! player input.

use super::continue_flow::TitleReveal;
use super::menu::{MainScreenMenu, MainScreenMenuEntryMarker};

use lifestream_app::player_input::{InputButton, PlayerInput};
use lifestream_media::audio::{PlaySound, SoundEffect};

use bevy::prelude::*;
use log::info;

/// Selection made on the main screen.
///
/// Produced by [`main_screen_handle_input`] through
/// [`MainScreenSelectionMessage`]. Selection flow systems consume it to leave
/// the boot screen or enter later save-loading screens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MainScreenSelection {
    /// The player selected `NEW GAME`.
    NewGame,
    /// The player selected `Continue`.
    Continue,
    /// The player selected `NEW GAME+`.
    NewGamePlus,
    /// The player selected `Options`.
    Options,
    /// The player selected a `NEW GAME` row variant of a plugin, by its
    /// [`super::NewGameVariant`] id.
    Extension(u16),
}

/// Message emitted when the player confirms a main-screen option.
///
/// Produced by [`main_screen_handle_input`]. Main-screen state systems consume
/// this message to transition from the boot screen into gameplay.
#[derive(Message, Debug, Clone)]
pub struct MainScreenSelectionMessage {
    /// Main-screen option selected by the player.
    pub selection: MainScreenSelection,
}

/// Emits audio and selection messages when the player confirms the selected row.
///
/// Right and Left on the `NEW GAME` row switch between its variants and show
/// the label and arrows of the selected variant.
pub(super) fn main_screen_handle_input(
    input: Res<PlayerInput>,
    mut menu: ResMut<MainScreenMenu>,
    mut variants: Query<(&MainScreenMenuEntryMarker, &mut Visibility)>,
    mut messages: MessageWriter<MainScreenSelectionMessage>,
    mut sounds: MessageWriter<PlaySound>,
    reveal: Option<Res<TitleReveal>>,
) {
    if reveal.is_some() {
        return;
    }

    let previous_selected = menu.selected;
    if input.was_pressed(InputButton::Up) && !menu.entries.is_empty() {
        menu.selected = (menu.selected + menu.entries.len() - 1) % menu.entries.len();
    }
    if input.was_pressed(InputButton::Down) && !menu.entries.is_empty() {
        menu.selected = (menu.selected + 1) % menu.entries.len();
    }
    if menu.selected != previous_selected {
        sounds.write(PlaySound::menu(SoundEffect::Cursor));
    }

    let on_variant_row = menu
        .entries
        .get(menu.selected)
        .is_some_and(|entry| menu.variants.get(menu.variant) == Some(&entry.selection));
    if on_variant_row {
        let variant = if input.was_pressed(InputButton::Right) {
            Some(menu.variant + 1).filter(|next| *next < menu.variants.len())
        } else if input.was_pressed(InputButton::Left) {
            menu.variant.checked_sub(1)
        } else {
            None
        };
        if let Some(variant) = variant {
            sounds.write(PlaySound::menu(SoundEffect::Cursor));
            for (marker, mut visibility) in &mut variants {
                if let MainScreenMenuEntryMarker::Variant(index) = marker {
                    *visibility = if *index == variant {
                        Visibility::Inherited
                    } else {
                        Visibility::Hidden
                    };
                }
            }
            menu.variant = variant;
            let selected = menu.selected;
            if let (Some(selection), Some(entry)) = (
                menu.variants.get(variant).copied(),
                menu.entries.get_mut(selected),
            ) {
                entry.selection = selection;
            }
        }
    }

    if input.was_pressed(InputButton::Ok) {
        let Some(entry) = menu.entries.get(menu.selected) else {
            return;
        };
        if !entry.enabled {
            sounds.write(PlaySound::menu(SoundEffect::Error));
            return;
        }
        sounds.write(PlaySound::menu(SoundEffect::Confirm));
        info!("Main-screen option selected: {:?}", entry.selection);
        messages.write(MainScreenSelectionMessage {
            selection: entry.selection,
        });
    }
}
