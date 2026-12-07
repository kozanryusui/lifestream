//! Registers the scene director and the field fade visibility.
//!
//! The battle and menu adapters push and pop their scenes with
//! [`SceneRequest`]. The source scene stops while the battle scene is on the
//! stack. [`show_field_fades`] hides the field fade overlays while another
//! scene owns the window, and the script fade overlay while a field movie
//! draws without the field scene.

use super::credits::StartupCredits;
use crate::director::SceneDirectorPlugin;
use crate::save::{LoadSavePath, StartupFieldLoad, StartupNativeLoad};
use crate::ui::fade::{fade_overlay_sync_materials, FadeLayer, FadeOverlay};
use lifestream_app::state::AppState;
use lifestream_battle::BattleLifecycleSystems;
use lifestream_credits::SkipIntro;
use lifestream_field::movie::FieldMovieOnly;
use lifestream_field::FieldUpdateSystems;
use lifestream_worldmap::WorldAcceptSystems;

use bevy::prelude::*;
use lifestream_app::scene::{Scene, SceneDirectorSystems, ScenePlugin, SceneRequest};

/// Registers the scene state, the director and the field fade visibility.
///
/// The director runs after the battle lifecycle and the world arrival
/// acceptance, so it applies their requests of the same frame.
pub(super) fn configure(app: &mut App) {
    app.add_plugins((ScenePlugin, SceneDirectorPlugin))
        .configure_sets(
            Last,
            SceneDirectorSystems
                .after(BattleLifecycleSystems::Cleanup)
                .after(WorldAcceptSystems),
        )
        .add_systems(
            Last,
            (show_field_fades, fade_overlay_sync_materials)
                .chain()
                .after(BattleLifecycleSystems::Finish)
                .before(BattleLifecycleSystems::Cleanup),
        )
        .add_systems(
            Update,
            show_field_fades
                .after(FieldUpdateSystems)
                .before(fade_overlay_sync_materials),
        )
        .add_systems(OnEnter(AppState::Running), boot_title);
}

/// Hides the field script fade while the field shows only its movie.
///
/// Field fades draw with the field UI camera, which draws only while the field
/// scene draws. The script fade hides while [`FieldMovieOnly`] is set: its
/// instant black then stands for the hidden field scene, and the movie shows.
/// Runs right before each [`fade_overlay_sync_materials`] run in [`Update`]
/// and [`Last`]. The [`Update`] run follows [`FieldUpdateSystems`], so the
/// frame that ends or starts a movie already shows or hides the script fade.
/// Otherwise the field shows for a frame between the movie end and an instant
/// black (field `rcktin5` after movie `rcketoff`).
fn show_field_fades(
    movie_only: Option<Res<FieldMovieOnly>>,
    mut overlays: Query<&mut FadeOverlay>,
) {
    let movie_only = movie_only.is_some_and(|movie_only| movie_only.active);
    for mut overlay in &mut overlays {
        let shown = match overlay.layer {
            FadeLayer::FieldVm => !movie_only,
            FadeLayer::FieldOverlay => true,
            _ => continue,
        };
        if overlay.shown != shown {
            overlay.shown = shown;
        }
    }
}

/// Requests attract or title choices on normal boot without a startup load.
///
/// Startup loads from [`LoadSavePath`], [`StartupFieldLoad`] or
/// [`StartupNativeLoad`] and [`StartupCredits`] own the first scene, so the
/// title stays unloaded. [`SkipIntro`] selects the choices instead of attract.
fn boot_title(
    load_save: Option<Res<LoadSavePath>>,
    startup_field: Option<Res<StartupFieldLoad>>,
    native: Option<Res<StartupNativeLoad>>,
    credits: Option<Res<StartupCredits>>,
    skip: Option<Res<SkipIntro>>,
    mut scenes: MessageWriter<SceneRequest>,
) {
    if load_save.is_none() && startup_field.is_none() && native.is_none() && credits.is_none() {
        scenes.write(SceneRequest::Goto(if skip.is_some() {
            Scene::Title
        } else {
            Scene::Attract
        }));
    }
}
