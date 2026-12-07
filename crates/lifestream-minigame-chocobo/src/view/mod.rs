//! Presents the chocobo race with Bevy entities.
//!
//! The view spawns the scene camera, the course polygons and billboards,
//! the model instances and the screen cameras. After each simulation frame
//! the present systems copy the simulation state into these entities, draw
//! the screen quads and text of the phase and send the sound requests.
//!
//! # Coordinate space
//!
//! Course units on Y-up axes map to Bevy world axes unchanged. The race
//! camera builds a look-at matrix and rolls it by 180 degrees; for Y-up
//! course data that equals a plain Bevy look-at from the eye to the look
//! point. The projection uses the race focal length `270` on the 240-pixel
//! frame height: a vertical field of view of `2 * atan(120 / 270)`.
//!
//! The ticket screen camera turns 180 degrees about the view axis and moves
//! the course origin to `(320, 240, 900)` in camera space. In Bevy axes the
//! camera stands at `(320, 240, -900)` and looks along +Z.
//!
//! | Camera | Layer | Content |
//! | --- | --- | --- |
//! | Backdrop | [`SceneLayer::MinigameBackdrop`] | Screen quads behind the models |
//! | Scene | [`SceneLayer::Minigame`] | Course, billboards, models |
//! | Overlay | [`UiPlane::Minigame`] | HUD, screen quads, text, light and fade |

pub(crate) mod audio;
mod course;
mod hud;
mod models;
mod screen;
mod tickets;

use crate::{
    assets::ChocoboAssets,
    scene::{chocobo_scene, ChocoboRun},
    sim::Phase,
};
use audio::AudioWriters;
use course::CourseView;
use hud::HudState;
use lifestream_render::{
    layer::{display_compositing, SceneLayer, UiPlane},
    model::ModelMaterial,
};
use lifestream_ui::{
    camera::{frame_camera, GameArea, UiFrame, UI_HEIGHT},
    canvas::UiCanvas,
    resources::FontColor,
    LifestreamUi, UiPointHighRes,
};
use models::{ModelAccess, ModelViews, PageState};
use screen::{ScreenDraws, ScreenQuadMarker, ScreenView};
use tickets::TextLine;

use bevy::{camera::visibility::RenderLayers, core_pipeline::tonemapping::Tonemapping, prelude::*};
use lifestream_app::scene::{Scene, SceneCamera};
use std::mem;

/// Focal length of the race projection in frame pixels.
const FOCAL_LENGTH: f32 = 270.0;
/// Near plane of the scene camera in course units.
const NEAR: f32 = 10.0;
/// Far plane of the scene camera in course units.
const FAR: f32 = 60_000.0;
/// Ticket screen camera position in Bevy axes.
const PAGE_EYE: Vec3 = Vec3::new(320.0, 240.0, -900.0);
/// Text depth: `0x3ee147ae`, on the overlay camera's z scale.
const TEXT_Z: f32 = (1.0 - 0.44) * 10.0;

/// Marks the scene camera.
#[derive(Component)]
pub(crate) struct ChocoboCamera;

/// Holds the text lines on screen and their root entities.
#[derive(Resource, Default)]
pub(crate) struct TextView {
    /// Lines of the last frame.
    lines: Vec<TextLine>,
    /// Text root entities.
    roots: Vec<Entity>,
}

/// Returns the components that end with the chocobo scene.
pub(crate) fn scene_entity() -> impl Bundle {
    DespawnOnExit(chocobo_scene())
}

/// Returns the render layer of the course and the models.
pub(crate) fn scene_layer() -> RenderLayers {
    RenderLayers::layer(SceneLayer::Minigame.id())
}

/// Spawns the camera, the course, the models and the overlays of a run.
pub(crate) fn spawn(
    commands: &mut Commands,
    scene: Scene,
    assets: &ChocoboAssets,
    run: &ChocoboRun,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<ModelMaterial>,
) {
    commands.spawn((
        ChocoboCamera,
        Camera3d::default(),
        SceneCamera {
            scene: scene.clone(),
            ready: true,
        },
        Camera {
            order: SceneLayer::Minigame.order(),
            clear_color: ClearColorConfig::None,
            ..default()
        },
        Projection::Perspective(PerspectiveProjection {
            fov: 2.0 * (UI_HEIGHT / 2.0 / FOCAL_LENGTH).atan(),
            near: NEAR,
            far: FAR,
            ..default()
        }),
        Tonemapping::Linear,
        display_compositing(),
        RenderLayers::layer(SceneLayer::Minigame.id()),
        Transform::default(),
        scene_entity(),
    ));
    commands.spawn((
        frame_camera(UiPlane::Minigame),
        SceneCamera {
            scene: scene.clone(),
            ready: true,
        },
        scene_entity(),
    ));
    // The backdrop camera draws the deep screen quads before the scene.
    commands
        .spawn((
            frame_camera(UiPlane::Minigame),
            SceneCamera {
                scene: scene.clone(),
                ready: true,
            },
            scene_entity(),
        ))
        .insert((
            Camera {
                order: SceneLayer::MinigameBackdrop.order(),
                clear_color: ClearColorConfig::None,
                ..default()
            },
            RenderLayers::layer(SceneLayer::MinigameBackdrop.id()),
        ));
    let course = course::spawn(commands, assets, &run.sim.course_id, meshes);
    commands.insert_resource(course);
    let models = models::spawn(commands, assets, &run.sim, materials);
    commands.insert_resource(models);
    commands.insert_resource(ScreenView::default());
    commands.insert_resource(HudState::default());
    commands.insert_resource(PageState::default());
    commands.insert_resource(TextView::default());
}

/// Places the scene camera at the race eye, or at the runner page view on
/// the ticket screen.
pub(crate) fn present_camera(
    If(run): If<Res<ChocoboRun>>,
    mut cameras: Query<&mut Transform, With<ChocoboCamera>>,
) {
    let target = if run.sim.phase == Phase::Tickets {
        Transform::from_translation(PAGE_EYE).looking_to(Vec3::Z, Vec3::Y)
    } else {
        let camera = &run.sim.camera;
        Transform::from_translation(camera.eye.as_vec3()).looking_at(camera.look.as_vec3(), Vec3::Y)
    };
    for mut transform in &mut cameras {
        *transform = target;
    }
}

/// Shows the course groups of the camera window and turns the billboards.
pub(crate) fn present_course(
    If(run): If<Res<ChocoboRun>>,
    If(mut view): If<ResMut<CourseView>>,
    cameras: Query<&Transform, With<ChocoboCamera>>,
    mut visibilities: Query<&mut Visibility>,
    mut transforms: Query<&mut Transform, Without<ChocoboCamera>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let Ok(camera) = cameras.single() else {
        return;
    };
    course::sync(
        &mut view,
        &run.sim,
        camera,
        &mut visibilities,
        &mut transforms,
        &mut meshes,
    );
}

/// Places the models and selects their animation frames.
pub(crate) fn present_models(
    If(run): If<Res<ChocoboRun>>,
    If(assets): If<Res<ChocoboAssets>>,
    If(mut views): If<ResMut<ModelViews>>,
    If(mut page): If<ResMut<PageState>>,
    mut access: ModelAccess,
) {
    match run.sim.phase {
        Phase::Tickets => models::sync_page(&mut views, &run.sim, &assets, &mut page, &mut access),
        Phase::Race => models::sync(&mut views, &run.sim, &assets, &mut access),
        Phase::Results | Phase::Done => models::hide(&mut views, &mut access),
    }
}

/// Draws the screen quads and the text of the phase: the ticket screen, the
/// race HUD or the result screen, and the fade.
///
/// The ticket and result screens keep the 320 by 240 frame centered in the
/// window. The race HUD and the fade use the columns beside the frame in
/// wider windows.
#[allow(clippy::too_many_arguments)]
pub(crate) fn present_screen(
    mut commands: Commands,
    If(run): If<Res<ChocoboRun>>,
    If(assets): If<Res<ChocoboAssets>>,
    If(mut view): If<ResMut<ScreenView>>,
    If(mut hud_state): If<ResMut<HudState>>,
    If(mut text_view): If<ResMut<TextView>>,
    mut ui: LifestreamUi,
    mut quads: Query<(&mut Visibility, &mut Transform), With<ScreenQuadMarker>>,
    area: Res<GameArea>,
) {
    let sim = &run.sim;
    let margin = UiFrame::new(area.logical_size()).map_or(0.0, |frame| -frame.left());
    let mut draws = ScreenDraws::default();
    let mut lines: Vec<TextLine> = Vec::new();
    match (&sim.phase, &sim.tickets) {
        (Phase::Tickets, Some(tickets)) => {
            tickets::ticket_screen(&mut draws, &mut lines, sim, tickets);
        }
        (Phase::Race, _) => hud::race(&mut draws, &mut hud_state, sim, margin),
        (Phase::Results, Some(tickets)) => {
            tickets::result_screen(&mut draws, &mut lines, sim, tickets);
        }
        _ => {}
    }
    hud::fade(&mut draws, sim, margin);
    screen::sync(
        &mut commands,
        &mut view,
        &draws,
        &assets.screen,
        &mut ui.meshes,
        &mut ui.materials,
        &mut quads,
    );
    if text_view.lines == lines {
        return;
    }
    for root in text_view.roots.drain(..) {
        commands.entity(root).despawn();
    }
    let canvas = UiCanvas::new(RenderLayers::layer(UiPlane::Minigame.id()), UI_HEIGHT);
    for (bytes, position) in &lines {
        // The race draws text at twice the HUD position, 8 rows below the
        // window top in 640 by 480 pixels.
        let point = UiPointHighRes::new(position.x * 2.0, position.y * 2.0 + 8.0);
        if let Some(handle) = ui.encoded_text(
            &mut commands,
            &canvas,
            bytes,
            FontColor::White,
            point,
            TEXT_Z,
        ) {
            commands.entity(handle.root).insert(scene_entity());
            text_view.roots.push(handle.root);
        }
    }
    text_view.lines = lines;
}

/// Sends and drains the sound requests of the last simulation frame.
pub(crate) fn present_audio(If(mut run): If<ResMut<ChocoboRun>>, mut writers: AudioWriters) {
    audio::play(mem::take(&mut run.sim.sounds), &mut writers);
}

/// Drops the view resources when the scene ends.
pub(crate) fn release(mut commands: Commands) {
    commands.remove_resource::<CourseView>();
    commands.remove_resource::<ModelViews>();
    commands.remove_resource::<ScreenView>();
    commands.remove_resource::<HudState>();
    commands.remove_resource::<PageState>();
    commands.remove_resource::<TextView>();
}
