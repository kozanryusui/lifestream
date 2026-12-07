//! Applies scene requests to the scene phases.
//!
//! Scenes and application adapters write [`SceneRequest`]; [`apply`] turns
//! each request into phase changes of the scenes it leaves and enters. It runs
//! in [`Last`] in [`SceneDirectorSystems`], so a request written earlier in the
//! frame changes the phases at the next state transition, as a direct write did.
//!
//! Scenes with a phase sub-state start it with the scene and end it when they
//! leave the stack: the title, the field and the world map load when they
//! become active and despawn their entities when they leave. A failed field or
//! world load makes the title the active scene.
//!
//! The director also sets the [`SceneStack`] state and logs each change:
//! `Push` suspends the active scene, `Pop` resumes the top of the stack,
//! and `Goto` replaces the active scene and clears the stack. The stack applies
//! at the next state transition; [`Scene`] follows from it.
//!
//! Scenes change their own phases. A camera of a scene draws once the scene
//! marks it ready (see [`lifestream_app::scene::SceneCamera`]).

use bevy::prelude::*;
use lifestream_app::scene::{Scene, SceneDirectorSystems, SceneFailed, SceneRequest, SceneStack};
use log::{info, warn};

/// Registers [`apply`] in [`Last`].
pub(crate) struct SceneDirectorPlugin;

impl Plugin for SceneDirectorPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Last, apply.in_set(SceneDirectorSystems));
    }
}

/// Applies the scene requests and load results of this frame in write order.
///
/// Requests apply before load results.
fn apply(
    mut requests: MessageReader<SceneRequest>,
    mut failed: MessageReader<SceneFailed>,
    stack: Res<State<SceneStack>>,
    mut next_stack: ResMut<NextState<SceneStack>>,
) {
    let mut active = stack.active.clone();
    let mut suspended = stack.suspended.clone();
    for request in requests.read() {
        info!("Scene request {request:?}");
        match request {
            SceneRequest::Goto(target) => {
                active = target.clone();
                suspended.clear();
            }
            SceneRequest::Push(target) => {
                suspended.push(active.clone());
                active = target.clone();
            }
            SceneRequest::Pop => match suspended.pop() {
                Some(resumed) => active = resumed,
                None => warn!("Scene pop from {active:?} has no suspended scene"),
            },
        }
    }
    for SceneFailed(scene) in failed.read() {
        info!("Scene failed {scene:?}");
        match scene {
            Scene::Field => {
                active = Scene::Title;
                suspended.clear();
            }
            Scene::World => {
                active = Scene::Title;
                suspended.clear();
            }
            other => warn!("Scene failure of {other:?} has no director handling"),
        }
    }
    if stack.active != active || stack.suspended != suspended {
        info!("Scene changed to {active:?} over {suspended:?}");
        next_stack.set(SceneStack { active, suspended });
    }
}
