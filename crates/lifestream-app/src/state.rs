//! Top-level application state controls boot resource loading.
//!
//! The app state orders startup work that must happen before gameplay systems
//! can assume resources exist. Domain states such as field loading and the main
//! screen still own their local runtime phases after [`AppState::Running`].

use bevy::prelude::*;

/// Top-level application boot and runtime phase.
#[derive(Debug, Clone, Copy, Default, Eq, PartialEq, Hash, States)]
pub enum AppState {
    /// Loads the virtual file system from the configured game data path.
    #[default]
    LoadVfs,
    /// Loads VFS-backed resources required by gameplay and menus.
    LoadRequiredResources,
    /// Applies optional startup inputs such as saves and command-line fields.
    LoadOptionalResources,
    /// Runs interactive screens and gameplay after required resources exist.
    Running,
}

/// Ordered startup system sets for [`AppState`] transitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, SystemSet)]
pub enum AppLoadSystems {
    /// Loads required VFS-backed resources.
    RequiredResources,
    /// Builds required resources from resources that [`AppLoadSystems::RequiredResources`] inserted.
    ///
    /// Deferred insertions of the previous set are visible here.
    DerivedResources,
    /// Advances from required loading after deferred insertions are visible.
    FinishRequiredResources,
    /// Applies optional startup resources and requested startup targets.
    OptionalResources,
    /// Enters [`AppState::Running`] after optional startup work has applied.
    FinishOptionalResources,
}

/// Plugin that registers app-level loading state and transitions.
pub struct AppStatePlugin;

impl Plugin for AppStatePlugin {
    /// Registers [`AppState`] and startup set ordering.
    fn build(&self, app: &mut App) {
        app.init_state::<AppState>()
            .configure_sets(
                OnEnter(AppState::LoadRequiredResources),
                (
                    AppLoadSystems::RequiredResources,
                    AppLoadSystems::DerivedResources,
                    AppLoadSystems::FinishRequiredResources,
                )
                    .chain(),
            )
            .configure_sets(
                OnEnter(AppState::LoadOptionalResources),
                (
                    AppLoadSystems::OptionalResources,
                    AppLoadSystems::FinishOptionalResources,
                )
                    .chain(),
            )
            .add_systems(
                OnEnter(AppState::LoadRequiredResources),
                ApplyDeferred
                    .after(AppLoadSystems::RequiredResources)
                    .before(AppLoadSystems::DerivedResources),
            )
            .add_systems(
                OnEnter(AppState::LoadRequiredResources),
                (ApplyDeferred, app_finish_required_resources)
                    .chain()
                    .in_set(AppLoadSystems::FinishRequiredResources),
            )
            .add_systems(
                OnEnter(AppState::LoadOptionalResources),
                (ApplyDeferred, app_finish_optional_resources)
                    .chain()
                    .in_set(AppLoadSystems::FinishOptionalResources),
            );
    }
}

/// Enters optional startup loading after required-resource systems run.
///
/// Runs after [`AppLoadSystems::DerivedResources`] and a deferred-command
/// flush. Required-resource systems return errors for load failures.
fn app_finish_required_resources(mut next_state: ResMut<NextState<AppState>>) {
    next_state.set(AppState::LoadOptionalResources);
}

/// Enters the running phase after optional startup work has applied.
fn app_finish_optional_resources(mut next_state: ResMut<NextState<AppState>>) {
    next_state.set(AppState::Running);
}
