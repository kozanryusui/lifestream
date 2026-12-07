//! Turns field credits requests and the startup option into the credits scene.
//!
//! The field writes [`FieldCreditsRequest`] for the credits `MENU` request;
//! [`StartupCredits`] starts the credits at boot for development runs. Both
//! become [`SceneRequest::Goto`] for [`Scene::Credits`]; the credits crate
//! runs the scene.

use lifestream_app::state::AppState;
use lifestream_field::ui::FieldCreditsRequest;

use bevy::prelude::*;
use lifestream_app::scene::{Scene, SceneRequest};

/// Starts the credits at boot in place of the title.
#[derive(Resource, Debug)]
pub struct StartupCredits;

/// Registers the request forwarding and the startup request.
pub(super) fn configure(app: &mut App) {
    app.add_systems(Update, forward)
        .add_systems(OnEnter(AppState::Running), start);
}

/// Requests [`Scene::Credits`] once for the field requests of this frame.
fn forward(
    mut fields: MessageReader<FieldCreditsRequest>,
    mut scenes: MessageWriter<SceneRequest>,
) {
    if fields.read().count() > 0 {
        scenes.write(SceneRequest::Goto(Scene::Credits));
    }
}

/// Requests [`Scene::Credits`] at boot when [`StartupCredits`] is present.
fn start(startup: Option<Res<StartupCredits>>, mut scenes: MessageWriter<SceneRequest>) {
    if startup.is_some() {
        scenes.write(SceneRequest::Goto(Scene::Credits));
    }
}
