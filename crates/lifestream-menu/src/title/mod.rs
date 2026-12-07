//! Title screen with New Game, Continue and Options.
//!
//! The scene director starts the title when [`Scene`](lifestream_app::scene::Scene)
//! `Title` is requested. New Game starts with [`StartProfile::new_game`] and
//! writes a [`FieldEntry`](lifestream_app::scene::FieldEntry) for the first
//! field; Continue loads through the save browser. Plugins add variants to the
//! `NEW GAME` row with [`NewGameVariants`] and start their games with
//! [`StartNewGame`]. The module
//! wires the title state machine and delegates camera, background, menu
//! content, audio, input, and cleanup behavior to focused submodules.

mod audio;
mod background;
mod camera;
mod continue_flow;
mod input;
mod menu;
mod start;
mod state;

use audio::main_screen_start_audio;
use background::main_screen_spawn_background;
use camera::main_screen_spawn_camera;
use input::main_screen_handle_input;
pub use input::{MainScreenSelection, MainScreenSelectionMessage};
use menu::{main_screen_clear_menu, main_screen_position_cursor, main_screen_spawn_scene};
pub use menu::{NewGameVariant, NewGameVariants};
use start::main_screen_start_requested_games;
pub use start::{StartNewGame, StartProfile, StartTransform};
use state::{main_screen_finish_loading, main_screen_handle_selection};

use crate::option_list::{CloseOptionList, OptionList, OptionListSystems};
use crate::options::{OptionsMenu, OptionsSystems};

use bevy::prelude::*;
use lifestream_app::scene::TitleScene;

/// Runtime state for the boot main-screen flow.
///
/// It exists while the title is on the scene stack and starts at
/// [`TitlePhase::Load`] when the title scene starts; the title advances through
/// the other phases itself. It ends when the title leaves the stack.
#[derive(Debug, Clone, Copy, Default, Eq, PartialEq, Hash, SubStates)]
#[source(TitleScene = TitleScene)]
pub enum TitlePhase {
    /// Indicates that main-screen entities are being spawned.
    #[default]
    Load,
    /// Indicates that the player can select a main-screen option.
    Ready,
    /// The native save browser owns input and the common UI camera.
    Browsing,
    /// The title has unloaded its entities and waits for the next scene to replace it.
    Exit,
}

/// Marks an entity as owned by the active main-screen scene.
///
/// Bevy removes entities with this bundle when [`TitlePhase::Exit`] starts or
/// when the title leaves the scene stack, whichever comes first. Child
/// entities are removed through Bevy's linked [`Children`] relationship, so
/// text roots can own glyph cleanup.
#[derive(Bundle)]
pub(crate) struct MainScreenEntity {
    /// Cleanup marker consumed when the title unloads.
    despawn_on_enter: DespawnOnEnter<TitlePhase>,
    /// Cleanup marker consumed when the title scene ends.
    despawn_on_exit: DespawnOnExit<TitleScene>,
}

impl MainScreenEntity {
    /// Builds the main-screen ownership marker.
    pub(crate) fn new() -> Self {
        Self {
            despawn_on_enter: DespawnOnEnter(TitlePhase::Exit),
            despawn_on_exit: DespawnOnExit(TitleScene),
        }
    }
}

/// Plugin that registers main-screen rendering and input systems.
///
/// Registers the title state machine. Loading starts when the title scene
/// starts; the ready phase emits and consumes
/// [`MainScreenSelectionMessage`] values on confirm.
pub struct MainScreenPlugin;

impl Plugin for MainScreenPlugin {
    fn build(&self, app: &mut App) {
        app.add_sub_state::<TitlePhase>()
            .add_message::<MainScreenSelectionMessage>()
            .add_message::<StartNewGame>()
            .add_systems(
                OnEnter(TitlePhase::Load),
                (
                    main_screen_spawn_camera,
                    main_screen_spawn_background,
                    main_screen_start_audio,
                    ApplyDeferred,
                    main_screen_finish_loading,
                )
                    .chain(),
            )
            .add_systems(OnEnter(TitlePhase::Ready), main_screen_spawn_scene)
            .add_systems(OnEnter(TitlePhase::Browsing), continue_flow::open_browser)
            .add_systems(
                Update,
                continue_flow::reveal_title
                    .after(main_screen_handle_selection)
                    .run_if(in_state(TitlePhase::Ready))
                    .run_if(resource_exists::<continue_flow::TitleReveal>),
            )
            .add_systems(
                Update,
                continue_flow::finish_browser
                    .after(crate::save_browser::SaveBrowserSystems)
                    .run_if(in_state(TitlePhase::Browsing)),
            )
            .add_systems(
                Update,
                (
                    // The options screen and option lists own menu input while they are open.
                    main_screen_handle_input
                        .run_if(not(resource_exists::<OptionsMenu>))
                        .run_if(not(resource_exists::<OptionList>)),
                    main_screen_handle_selection,
                    main_screen_start_requested_games,
                    main_screen_position_cursor,
                )
                    .chain()
                    .before(OptionsSystems)
                    .before(OptionListSystems)
                    .run_if(in_state(TitlePhase::Ready)),
            )
            .add_systems(
                OnEnter(TitlePhase::Exit),
                (main_screen_clear_menu, close_option_lists),
            )
            .add_systems(OnExit(TitleScene), main_screen_clear_menu);
    }
}

/// Closes an open option list when the title unloads.
///
/// A list that starts a game stays open until the main screen entities go,
/// so the main screen menu does not show between the list and the game.
fn close_option_lists(list: Option<Res<OptionList>>, mut close: MessageWriter<CloseOptionList>) {
    if list.is_some() {
        close.write(CloseOptionList);
    }
}
