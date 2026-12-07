//! Applies the language preference when a scene change happens.
//!
//! Options writes [`Preferences::language`] at once. [`apply_language`] compares
//! it with the language of the [`VFS`] when the scene director has a scene change
//! pending. On a difference it replaces [`VFS`] and [`Localization`] and runs
//! [`LanguageReload`] before the scenes start, so the entered scene reads the new
//! language. Suspended scenes keep what they loaded until they load again, so a
//! resumed field draws its dialogs in the language that it loaded in.
//!
//! # Schedule
//!
//! [`LanguageReload`] uses [`AppLoadSystems::RequiredResources`] and
//! [`AppLoadSystems::DerivedResources`] in the order of startup loading, with a
//! command flush between them. It holds only the loaders of language-dependent
//! session resources. They must not reset game state.

use crate::preferences::Preferences;
use crate::scene::{SceneDirectorSystems, SceneStack};
use crate::state::{AppLoadSystems, AppState};
use crate::vfs::VFS;
use lifestream_localization::Localization;

use bevy::ecs::schedule::ScheduleLabel;
use bevy::prelude::*;
use log::{error, info};
use std::sync::Arc;

/// Reloads language-dependent session resources after a language change.
///
/// Plugins add their loaders with [`log_reload_failure`], because a failed
/// reload must not end the running game.
#[derive(ScheduleLabel, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LanguageReload;

/// Registers [`LanguageReload`] and [`apply_language`].
pub struct LanguagePlugin;

impl Plugin for LanguagePlugin {
    fn build(&self, app: &mut App) {
        app.init_schedule(LanguageReload)
            .configure_sets(
                LanguageReload,
                (
                    AppLoadSystems::RequiredResources,
                    AppLoadSystems::DerivedResources,
                )
                    .chain(),
            )
            .add_systems(
                LanguageReload,
                ApplyDeferred
                    .after(AppLoadSystems::RequiredResources)
                    .before(AppLoadSystems::DerivedResources),
            )
            .add_systems(
                Last,
                apply_language
                    .after(SceneDirectorSystems)
                    .run_if(in_state(AppState::Running)),
            );
    }
}

/// Logs the failure of a loader in [`LanguageReload`].
///
/// The previous resource of the failed loader stays in place.
pub fn log_reload_failure(In(result): In<Result>) {
    if let Err(failure) = result {
        error!("Language reload failed: {failure}");
    }
}

/// Applies a changed language preference when a scene change is pending.
///
/// Runs in [`Last`] after the director, before the state transition that starts
/// the scene. A language that the data root does not hold changes nothing.
fn apply_language(world: &mut World) {
    let changing = !matches!(
        world.get_resource::<NextState<SceneStack>>(),
        None | Some(NextState::Unchanged)
    );
    if !changing {
        return;
    }
    let (Some(preferences), Some(current)) = (
        world.get_resource::<Preferences>(),
        world.get_resource::<VFS>(),
    ) else {
        return;
    };
    let language = preferences.language;
    if current.vfs.language == language {
        return;
    }
    let Some(selected) = current.vfs.with_language(&language) else {
        return;
    };
    info!("Applying language {language:?}");
    world.insert_resource(VFS {
        vfs: Arc::new(selected),
    });
    world.insert_resource(Localization::new(&language));
    world.run_schedule(LanguageReload);
}
