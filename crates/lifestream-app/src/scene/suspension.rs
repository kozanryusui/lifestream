//! Decides which scene cameras draw from the scene stack.
//!
//! A scene marks each camera that draws it with [`SceneCamera`]. Every frame,
//! [`apply_scene_cameras`] runs in [`PostUpdate`] before visibility checking
//! and again in [`Last`] after the scene director, and turns
//! a scene camera on only while its scene is the active scene of the
//! [`SceneStack`], at least one complete fixed tick has run since that scene
//! became active ([`SceneTicks`]) and the scene reports the camera ready. The
//! first frame of a scene therefore shows the result of its first tick: its
//! scripts, poses and covers have run. Until then no scene camera draws and
//! the backdrop camera clears the window to black. Suspended scenes and
//! scenes off the stack draw nothing; the active scene's own cover, such as a
//! menu or the battle swirl, hides the frames in between. No other system
//! writes the activity of a scene camera.
//!
//! Two resources adjust the rule:
//!
//! | Resource | Effect |
//! | --- | --- |
//! | [`SceneCameraHold`] | Keeps the cameras of a suspended scene on, so the battle swirl can capture the source scene. |
//! | [`SceneReentry`] | Keeps the old cameras of a scene off after it resumes, because the scene loads again with new cameras. |
//!
//! Scene animations need no suspension: field and world models keep their
//! animation players paused and advance them from fixed-tick clocks that stop
//! with their scene.

use super::{Scene, SceneStack};

use bevy::prelude::*;

/// Marks a camera that draws a scene.
///
/// The scene that spawns the camera inserts it. The scene owns `ready` and
/// clears it while the camera must not draw although the scene is active, for
/// example before the first complete frame or while another view covers it.
/// [`apply_scene_cameras`] owns the camera's active flag.
#[derive(Component, Debug, Clone)]
pub struct SceneCamera {
    /// Scene that the camera draws.
    pub scene: Scene,
    /// Whether the scene lets the camera draw while the scene is active.
    pub ready: bool,
}

/// Keeps the cameras of a scene on while it is suspended.
///
/// The battle swirl inserts it for its source scene when it starts and removes
/// it when the window capture arrives, so the capture shows the source.
#[derive(Resource, Debug, Clone)]
pub struct SceneCameraHold(
    /// Scene whose cameras keep drawing.
    pub Scene,
);

/// Marks a suspended scene that enters again instead of resuming.
///
/// The battle return inserts it before the pop. The cameras of the scene stay
/// off until the scene removes the marker when it reloads, or until the scene
/// leaves the stack.
#[derive(Resource, Debug, Clone)]
pub struct SceneReentry(
    /// Scene that enters again.
    pub Scene,
);

/// Counts the complete fixed ticks since the active scene became active.
///
/// [`track_active_scene`] resets it in [`FixedFirst`] when the applied stack
/// names another active scene, and [`count_scene_tick`] counts in [`FixedLast`].
/// A frame without a fixed tick leaves it unchanged, so a scene that became
/// active in such a frame stays unready.
#[derive(Resource, Debug, Clone, Default)]
pub struct SceneTicks {
    /// Active scene that the count belongs to; `None` before the first tick.
    scene: Option<Scene>,
    /// Complete fixed ticks of that scene.
    ticks: u32,
}

impl SceneTicks {
    /// Reports whether `scene` is active and has completed a fixed tick.
    fn ready(&self, scene: &Scene) -> bool {
        self.scene.as_ref() == Some(scene) && self.ticks > 0
    }
}

/// Restarts the tick count in [`FixedFirst`] when the active scene changes.
pub(super) fn track_active_scene(
    stack: Option<Res<State<SceneStack>>>,
    mut ticks: ResMut<SceneTicks>,
) {
    let Some(stack) = stack else {
        return;
    };
    if ticks.scene.as_ref() != Some(&stack.active) {
        ticks.scene = Some(stack.active.clone());
        ticks.ticks = 0;
    }
}

/// Counts a complete fixed tick of the active scene in [`FixedLast`].
pub(super) fn count_scene_tick(mut ticks: ResMut<SceneTicks>) {
    ticks.ticks = ticks.ticks.saturating_add(1);
}

/// Sets the active flag of every scene camera from the applied scene stack.
///
/// Runs in [`PostUpdate`] before visibility checking, so a camera that turns
/// on after a pop collects and prepares its meshes in that frame; a camera
/// that turned on only after the check drew no prepared mesh until the mesh
/// or material changed, which left the world sky black after the party menu.
/// Runs again in [`Last`] after the scene director, before the backdrop
/// decision and the render of the frame, for readiness changes made later. Applications without a scene stack, such as
/// the battle inspector, leave scene cameras unchanged.
pub(super) fn apply_scene_cameras(
    mut commands: Commands,
    stack: Option<Res<State<SceneStack>>>,
    hold: Option<Res<SceneCameraHold>>,
    reentry: Option<Res<SceneReentry>>,
    ticks: Res<SceneTicks>,
    mut cameras: Query<(&SceneCamera, &mut Camera)>,
) {
    let Some(stack) = stack else {
        return;
    };
    if let Some(reentry) = reentry.as_ref() {
        if stack.activity(&reentry.0).is_none() {
            commands.remove_resource::<SceneReentry>();
        }
    }
    for (scene_camera, mut camera) in &mut cameras {
        let scene = &scene_camera.scene;
        // A held suspended scene keeps drawing; it is not the active scene.
        let held = hold.as_ref().is_some_and(|hold| hold.0 == *scene);
        let shown = scene_camera.ready
            && (held || ticks.ready(scene))
            && reentry.as_ref().is_none_or(|reentry| reentry.0 != *scene)
            && (stack.active == *scene || held);
        if camera.is_active != shown {
            camera.is_active = shown;
        }
    }
}
