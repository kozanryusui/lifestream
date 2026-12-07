//! Sets display-space composition and removes unused camera passes.
//!
//! Every window camera draws into the shared display texture of
//! [`display_compositing`](crate::layer::display_compositing). Bevy copies that
//! texture to the window once per camera that writes its output, and runs light
//! clustering once per 3D camera. The camera policy controls these passes:
//!
//! | Pass | Rule |
//! | --- | --- |
//! | Upscaling | Only the highest-order camera of a window writes the shared texture to the window; the other cameras that share its main texture skip their output |
//! | Light clustering | Clustering runs on the CPU and 3D cameras use [`ClusterConfig::None`]; the model, background and terrain shaders light geometry themselves and no Bevy light exists. GPU clustering ignores [`ClusterConfig::None`] and runs a compute pass per 3D camera |
//! | Backdrop | The backdrop camera runs only while the lowest-order active window camera with a computed target does not clear the whole shared texture: it keeps the previous image, clears only its viewport or cannot draw yet |
//! | Window viewports | Extracted viewports of window cameras are clamped to the extracted window size, because the upscaling pass uses the viewport as scissor rectangle on the window texture |
//!
//! The writer is selected in the render world after extraction, so it follows
//! the cameras that are active in the extracted frame. The backdrop decision
//! runs in [`CameraFinalize`] after [`Last`], when every system of the frame
//! has switched its cameras.
//!
//! [`DisplayCompositing`] marks cameras whose shaders encode display values.
//! Their requests select unorm main textures during extraction. This module
//! defers their resolved space until after [`ResolveCompositingSpaces`], then
//! sets it before specialization, clear-color conversion and output blits.

use crate::layer::DisplayCompositing;

use bevy::{
    app::MainScheduleOrder,
    camera::{
        CameraMainTextureUsages, CameraOutputMode, CompositingSpace, NormalizedRenderTarget,
        RenderTarget, Viewport,
    },
    ecs::{entity::ContainsEntity, schedule::ScheduleLabel},
    light::cluster::{ClusterConfig, GlobalClusterSettings},
    prelude::*,
    render::{
        camera::{sort_cameras, ExtractedCamera},
        extract_component::ExtractComponentPlugin,
        render_resource::{TextureFormat, TextureUsages},
        sync_world::MainEntity,
        view::{
            ExtractedView, ExtractedWindow, ResolveCompositingSpaces, ResolvedCompositingSpace,
        },
        Render, RenderApp, RenderSystems,
    },
    sprite_render::check_views_need_specialization,
    window::WindowRef,
};
use log::error;

/// Marks the camera that clears the shared window texture.
///
/// The UI crate spawns it; [`CameraPassPlugin`] owns its [`Camera::is_active`] flag.
#[derive(Component, Debug)]
pub struct BackdropCamera;

/// Runs after [`Last`] in the main schedule order.
///
/// Systems in [`Last`] still switch cameras, for example scene suspension, so
/// decisions about the set of active cameras run here.
#[derive(ScheduleLabel, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CameraFinalize;

/// Orders the backdrop decision in [`CameraFinalize`].
///
/// Systems that read the final camera activity of a frame run after it.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BackdropSystems;

/// Registers display-space composition, window writer selection and clustering removal.
///
/// The render app extracts [`DisplayCompositing`], selects the writer before
/// cameras are sorted and applies display encoding after [`ResolveCompositingSpaces`].
/// The main app replaces the clustering setting of new 3D cameras in
/// [`PostUpdate`], so a camera clusters for at most its first frame, and
/// inserts [`CameraFinalize`] after [`Last`] for the backdrop decision.
/// [`Plugin::finish`] selects CPU clustering; the plugin must be added after
/// [`PbrPlugin`](bevy::pbr::PbrPlugin), which creates [`GlobalClusterSettings`]
/// during [`Plugin::finish`].
pub struct CameraPassPlugin;

impl Plugin for CameraPassPlugin {
    /// Installs camera policy systems in the main and render schedules.
    fn build(&self, app: &mut App) {
        app.add_plugins(ExtractComponentPlugin::<DisplayCompositing>::default())
            .init_schedule(CameraFinalize)
            .add_systems(PostUpdate, disable_clustering)
            .add_systems(CameraFinalize, backdrop_when_needed.in_set(BackdropSystems));
        match app.world_mut().get_resource_mut::<MainScheduleOrder>() {
            Some(mut order) => order.insert_after(Last, CameraFinalize),
            None => error!("Camera passes need the main schedule order"),
        }
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            error!("Camera passes need the render app");
            return;
        };
        render_app.add_systems(
            Render,
            (
                clamp_window_viewports.before(sort_cameras),
                select_window_writers.before(sort_cameras),
                defer_display_compositing
                    .after(sort_cameras)
                    .before(ResolveCompositingSpaces),
                resolve_display_compositing
                    .after(ResolveCompositingSpaces)
                    .before(check_views_need_specialization)
                    .before(RenderSystems::Specialize)
                    .before(RenderSystems::PrepareViews),
            )
                .in_set(RenderSystems::CreateViews),
        );
    }

    /// Disables GPU light clustering after rendering settings exist.
    fn finish(&self, app: &mut App) {
        match app.world_mut().get_resource_mut::<GlobalClusterSettings>() {
            Some(mut settings) => settings.gpu_clustering = None,
            None => error!("Camera passes found no cluster settings to switch to CPU clustering"),
        }
    }
}

/// Defers marked views' color-space resolution until after [`ResolveCompositingSpaces`].
fn defer_display_compositing(
    mut views: Query<&mut ResolvedCompositingSpace, With<DisplayCompositing>>,
) {
    // The built-in resolver assumes 3D shaders write linear values.
    // Marked views receive their shader-owned encoding after it runs.
    for mut space in &mut views {
        space.0 = None;
    }
}

/// Sets marked views' display encoding before 2D view keys and view preparation.
fn resolve_display_compositing(
    mut views: Query<&mut ResolvedCompositingSpace, With<DisplayCompositing>>,
) {
    for mut space in &mut views {
        space.0 = Some(CompositingSpace::Srgb);
    }
}

/// Runs the backdrop camera only while the first active window camera leaves pixels uncleared.
///
/// The lowest-order active window camera above the backdrop clears the whole
/// shared texture when its clear color is not [`ClearColorConfig::None`] and
/// it has no viewport; a camera with a viewport clears only that viewport.
/// Only cameras with a computed target count: a camera spawned late in the
/// frame has none yet and draws nothing in that frame, so it cannot clear.
fn backdrop_when_needed(
    mut backdrops: Query<&mut Camera, With<BackdropCamera>>,
    cameras: Query<(&Camera, &RenderTarget), Without<BackdropCamera>>,
) {
    let first_clears = cameras
        .iter()
        .filter(|(camera, target)| {
            camera.is_active
                && camera.physical_target_size().is_some()
                && matches!(target, RenderTarget::Window(WindowRef::Primary))
        })
        .min_by_key(|(camera, _)| camera.order)
        .is_some_and(|(camera, _)| {
            camera.viewport.is_none() && !matches!(camera.clear_color, ClearColorConfig::None)
        });
    for mut backdrop in &mut backdrops {
        if backdrop.is_active == first_clears {
            backdrop.is_active = !first_clears;
        }
    }
}

/// Turns light clustering off for new 3D cameras.
fn disable_clustering(mut cameras: Query<&mut ClusterConfig, Added<Camera3d>>) {
    for mut config in &mut cameras {
        *config = ClusterConfig::None;
    }
}

/// Clamps the extracted viewport of every window camera to the extracted window size.
///
/// The window surface takes the size of [`Window::resolution`] in the frame
/// that changes it. Bevy fits the camera viewports only after the window
/// reports the resize, so a smaller window can get a viewport of the previous
/// size for some frames. The upscaling pass uses the viewport as scissor
/// rectangle on the window texture, and a scissor rectangle outside the
/// texture is a GPU validation error.
fn clamp_window_viewports(
    mut cameras: Query<&mut ExtractedCamera>,
    windows: Query<(MainEntity, &ExtractedWindow)>,
) {
    for mut camera in &mut cameras {
        let Some(NormalizedRenderTarget::Window(window_ref)) = &camera.target else {
            continue;
        };
        let Some(size) = windows
            .iter()
            .find(|(entity, _)| *entity == window_ref.entity())
            .map(|(_, window)| UVec2::new(window.physical_width, window.physical_height))
        else {
            continue;
        };
        if let Some(viewport) = &mut camera.viewport {
            viewport.clamp_to_size(size);
        }
    }
}

/// Lets only the highest-order camera of each window write its output.
///
/// Cameras that share the writer's texture format, texture usage, MSAA and HDR
/// settings skip their output: the writer's upscaling pass copies
/// their content with its own. A camera with another key keeps writing,
/// because its main texture holds content that the writer does not copy. A
/// writer with a viewport copies only its viewport, so a camera keeps writing
/// unless its viewport lies inside the writer's viewport.
fn select_window_writers(
    mut cameras: Query<(
        &mut ExtractedCamera,
        &ExtractedView,
        &CameraMainTextureUsages,
        Option<&Msaa>,
    )>,
) {
    let mut writers: Vec<(NormalizedRenderTarget, isize, MainTextureKey, Option<URect>)> =
        Vec::new();
    for (camera, view, usage, msaa) in &cameras {
        let Some(target @ NormalizedRenderTarget::Window(_)) = &camera.target else {
            continue;
        };
        let key = MainTextureKey::of(camera, view, usage, msaa);
        let copied = camera.viewport.as_ref().map(viewport_rect);
        match writers.iter_mut().find(|(other, ..)| other == target) {
            Some(writer) if writer.1 < camera.order => {
                *writer = (target.clone(), camera.order, key, copied)
            }
            Some(_) => {}
            None => writers.push((target.clone(), camera.order, key, copied)),
        }
    }
    for (mut camera, view, usage, msaa) in &mut cameras {
        let key = MainTextureKey::of(&camera, view, usage, msaa);
        let Some(target) = &camera.target else {
            continue;
        };
        let drawn = camera.viewport.as_ref().map(viewport_rect);
        let skips = writers.iter().any(|(writer, order, writer_key, copied)| {
            let covered = match (copied, &drawn) {
                (None, _) => true,
                (Some(copied), Some(drawn)) => copied.union(*drawn) == *copied,
                (Some(_), None) => false,
            };
            covered && writer == target && *order != camera.order && *writer_key == key
        });
        // Only default writes skip; a camera with its own blend or clear keeps it.
        let default_write = matches!(
            camera.output_mode,
            CameraOutputMode::Write {
                blend_state: None,
                clear_color: ClearColorConfig::Default,
            }
        );
        if skips && default_write {
            camera.output_mode = CameraOutputMode::Skip;
        }
    }
}

/// Returns the physical rectangle of `viewport` in its target.
fn viewport_rect(viewport: &Viewport) -> URect {
    URect::from_corners(
        viewport.physical_position,
        viewport.physical_position + viewport.physical_size,
    )
}

/// Settings that select the main texture of a camera.
#[derive(PartialEq)]
struct MainTextureKey {
    /// Multisample count; one without MSAA.
    samples: u32,
    /// Whether the camera renders to an HDR texture.
    hdr: bool,
    /// Color format of the camera's main texture.
    format: TextureFormat,
    /// Operations allowed on the camera's main texture.
    usage: TextureUsages,
}

impl MainTextureKey {
    /// Returns the main-texture settings of an extracted camera view.
    fn of(
        camera: &ExtractedCamera,
        view: &ExtractedView,
        usage: &CameraMainTextureUsages,
        msaa: Option<&Msaa>,
    ) -> Self {
        Self {
            samples: msaa.map_or(1, Msaa::samples),
            hdr: camera.hdr,
            format: view.target_format,
            usage: usage.0,
        }
    }
}
