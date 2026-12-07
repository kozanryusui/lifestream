//! Continue and New Game+ hand title input and rendering to the save browser
//! without restarting music.
//!
//! A confirmed New Game+ builds fresh memory from the kernel's initial data,
//! copies the selected categories of the chosen save into it, applies Cloud's
//! carried values and starts the first field like `NEW GAME`.

use super::{camera::MainScreenCamera, start::INITIAL_NEW_GAME_FIELD_NAME, TitlePhase};
use crate::save_browser::{self, SaveBrowser, SaveBrowserOutcome};
use lifestream_app::game::{save::NativeSaveDirectory, GameMemory};
use lifestream_app::resource::ItemCatalog;
use lifestream_state::rules::growth;
use lifestream_ui::color::UiColorMaterial;
use lifestream_ui::handles::UiColorRectHandle;
use lifestream_ui::LifestreamUi;

use bevy::prelude::*;
use lifestream_app::scene::{FieldEntry, SceneCamera};
use lifestream_formats::CharacterId;
use lifestream_state::{CarryOverSelection, FF7Memory};
use log::{info, warn};

/// Opens the next title browser in New Game+ mode.
///
/// The `NEW GAME+` selection inserts it; [`open_browser`] removes it.
#[derive(Resource)]
pub(super) struct NewGamePlusBrowsing;

/// Retains the browser overlay until returning title choices are visible.
#[derive(Resource)]
pub(super) struct TitleReveal {
    /// Overlay transferred from the cancelled browser, owned until fade completion.
    overlay: UiColorRectHandle,
    /// Elapsed real seconds after the title camera becomes active.
    seconds: f32,
}

/// Opens the browser on title-state entry and stops drawing the title scene.
///
/// The browser and the title camera both draw only inside the 320 by 240 frame.
/// The inactive title camera lets the browser draw without the title image
/// below it, and a field that loads from the browser renders below the browser
/// without a title clear over it. Cancelling the browser activates the camera
/// again in [`finish_browser`].
pub(super) fn open_browser(
    mut commands: Commands,
    mut ui: LifestreamUi,
    directory: Res<NativeSaveDirectory>,
    new_game_plus: Option<Res<NewGamePlusBrowsing>>,
    mut cameras: Query<&mut SceneCamera, With<MainScreenCamera>>,
) {
    for mut camera in &mut cameras {
        camera.ready = false;
    }
    if new_game_plus.is_some() {
        commands.remove_resource::<NewGamePlusBrowsing>();
        save_browser::open_new_game_plus(&mut commands, &mut ui, &directory);
    } else {
        save_browser::open(&mut commands, &mut ui, &directory);
    }
}

/// Consumes browser completion after its last update and releases its session state.
///
/// A cancelled browser activates the title camera again for the title reveal.
/// A confirmed New Game+ installs its memory and requests the first field.
pub(super) fn finish_browser(
    mut commands: Commands,
    mut results: MessageReader<SaveBrowserOutcome>,
    mut state: ResMut<NextState<TitlePhase>>,
    mut cameras: Query<&mut SceneCamera, With<MainScreenCamera>>,
    mut game: ResMut<GameMemory>,
    catalog: Option<Res<ItemCatalog>>,
    mut field_loads: MessageWriter<FieldEntry>,
) {
    for result in results.read() {
        if matches!(result, SaveBrowserOutcome::SaveClosed) {
            continue;
        }
        commands.remove_resource::<SaveBrowser>();
        state.set(match result {
            SaveBrowserOutcome::Cancelled { overlay } => {
                for mut camera in &mut cameras {
                    camera.ready = true;
                }
                commands.insert_resource(TitleReveal {
                    overlay: overlay.clone(),
                    seconds: 0.0,
                });
                TitlePhase::Ready
            }
            SaveBrowserOutcome::NewGamePlus { source, selection } => {
                start_new_game_plus(&mut game, catalog.as_deref(), source, selection);
                field_loads.write(FieldEntry {
                    name: INITIAL_NEW_GAME_FIELD_NAME.to_string(),
                    spawn: None,
                });
                TitlePhase::Exit
            }
            SaveBrowserOutcome::SaveClosed => continue,
        });
    }
}

/// Reveals title choices during Update and releases input on the following update.
pub(super) fn reveal_title(
    mut commands: Commands,
    time: Res<Time<Real>>,
    mut reveal: ResMut<TitleReveal>,
    mut materials: ResMut<Assets<UiColorMaterial>>,
) {
    reveal.seconds += time.delta_secs();
    let alpha = 1.0 - ((reveal.seconds * 60.0).floor() * 15.0 / 255.0).min(1.0);
    if let Some(mut material) = materials.get_mut(&reveal.overlay.material) {
        material.color = Color::srgba(0.0, 0.0, 0.0, alpha);
    }
    if reveal.seconds >= 18.0 / 60.0 {
        commands.entity(reveal.overlay.entity).despawn();
        commands.remove_resource::<TitleReveal>();
    }
}

/// Installs fresh game memory with the selected categories of `source`.
fn start_new_game_plus(
    game: &mut GameMemory,
    catalog: Option<&ItemCatalog>,
    source: &FF7Memory,
    selection: &CarryOverSelection,
) {
    let mut memory = game.initial_memory.clone();
    let dropped = memory.carry_over_from(source, selection);
    if dropped > 0 {
        warn!("New Game+ dropped {dropped} materia that did not fit into the stock");
    }
    game.replace_memory(memory);
    // Cloud never joins through name entry, so his carried values apply now.
    match catalog {
        Some(catalog) => {
            if let Err(error) =
                growth::apply_carried(&mut game.memory, catalog, &CharacterId::Cloud)
            {
                warn!("Carried values for Cloud were not applied: {error:#}");
            }
        }
        None => warn!("Carried values for Cloud need the item catalog"),
    }
    info!("New Game+ started with {selection:?}");
}
