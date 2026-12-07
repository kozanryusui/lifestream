//! Game UI rendering.
//!
//! This crate owns dialog window creation, positioning, display, common UI
//! resources, and fullscreen fade overlays. Field windows, field helpers, VM
//! fade overlays and engine overlay fades render through the field UI camera,
//! a frame camera that keeps the 320 by 240 frame at a uniform scale. Their
//! [`UiPlane`](lifestream_render::layer::UiPlane) z bands keep VM fades
//! below windows and engine overlay fades above windows. Debug windows render
//! through the stretched global UI camera on
//! [`UiPlane::Global`](lifestream_render::layer::UiPlane::Global). Menu screens, battle
//! reward screens and menu fades draw on the menu UI camera, a frame camera
//! that keeps the 320 by 240 frame at a uniform scale. Field gameplay resets
//! dialog window configuration on field load, scopes field-created dialog
//! roots to the active field scene, and writes close notifications to the
//! field adapter from fixed state update.
//!
//! Window backgrounds are drawn as vertex-colored quads through
//! [`gradient::UiGradientMaterial`]. The mesh stores
//! normalized display-space RGB values so the fragment shader can preserve
//! byte-space gradient interpolation before converting to Bevy's linear output
//! path. Border pieces are sprites cut from `btl_win_c_h.tex`.
//! [`window::UiWindow`] owns chrome, animation, and geometry, while
//! [`window::UiWindowContentRoot`] provides an attachment point for dialog
//! text, clocks, menus, and other window content. Window mode messages control
//! whether the background and border are visible and whether the background
//! uses blended alpha.
//! Bitmap font, cursor, and clock glyph resources are also exposed for screens
//! that use menu assets without spawning dialog windows. Common UI assets load
//! during [`AppState::LoadRequiredResources`] and are required before
//! [`AppState::Running`] is entered.
//!
//! Users should use [`LifestreamUi`],
//! [`window::UiWindowSurface`], [`canvas::UiCanvas`], [`UiPointLowRes`], and
//! [`UiSizeLowRes`] instead of spawning UI primitives by hand.

pub mod animation;
pub mod atlas;
pub mod camera;
pub mod canvas;
pub mod clip;
pub mod clock;
pub mod color;
pub mod dialog;
pub mod draw;
pub mod fade;
pub mod gauge;
pub mod geometry;
pub mod gradient;
pub mod handles;
pub mod number;
pub mod resources;
pub mod settings;
pub mod text;
pub mod window;

pub use geometry::{
    UiDeltaHighRes, UiPointHighRes, UiPointLowRes, UiRectHighRes, UiRectLowRes, UiSizeHighRes,
    UiSizeLowRes,
};
pub use lifestream_types::WindowMode;
pub use number::NumberFormat;

use atlas::UiGlyphMaterial;
use color::UiColorMaterial;
use dialog::DialogHost;
use gauge::material::UiGaugeMaterial;
use gradient::{UiGradientMaterial, UiGradientMaterialPlugin};
use lifestream_render::camera_passes::CameraPassPlugin;
use text::{effects, stream};

use lifestream_app::language::{log_reload_failure, LanguageReload};
use lifestream_app::state::{AppLoadSystems, AppState};
use lifestream_localization::Localization;

use bevy::camera::{visibility::VisibilitySystems, CameraUpdateSystems};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::transform::TransformSystems;
use resources::GuiResources;
use std::marker::PhantomData;

/// System parameter for UI drawing helpers.
#[derive(SystemParam)]
pub struct LifestreamUi<'w, 's> {
    /// Mesh assets used for text glyphs, cursor quads, and UI geometry.
    pub meshes: ResMut<'w, Assets<Mesh>>,
    /// Loaded GUI resources used for fonts, cursors, portraits, and UI atlas handles.
    pub gui: Res<'w, GuiResources>,
    /// Color material assets used for solid and textured UI quads.
    pub materials: ResMut<'w, Assets<UiColorMaterial>>,
    /// Window background material assets used for display-space gradients.
    pub gradient_materials: ResMut<'w, Assets<UiGradientMaterial>>,
    /// Gauge material assets used for indexed frames with display-space fills.
    pub(crate) gauge_materials: ResMut<'w, Assets<UiGaugeMaterial>>,
    /// Indexed glyph materials used for caller-scoped text clipping.
    pub(crate) glyph_materials: ResMut<'w, Assets<UiGlyphMaterial>>,
    /// Text of the selected language that menus and HUDs draw.
    pub text: Res<'w, Localization>,
    /// Marker for the system-param lifetime.
    _marker: PhantomData<&'s ()>,
}

/// Registers common UI resources and presentation systems.
///
/// Loads shared menu textures during [`AppState::LoadRequiredResources`],
/// Installs [`fade::FadePlugin`] and window, glyph and gauge presentation.
/// Spawns the UI cameras at startup. Each frame it fits [`camera::GameArea`]
/// and the window camera viewports, then the frame cameras and edge anchors.
/// Turns the global, field and menu UI cameras off while their layers show nothing.
/// Installs [`CameraPassPlugin`] and initializes [`Localization`] for [`LifestreamUi::text`].
/// Scene adapters register dialog playback and completion in their schedules.
pub struct UiPlugin;

impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(CameraPassPlugin)
            .add_plugins(fade::FadePlugin)
            .add_plugins(color::UiColorMaterialPlugin)
            .add_plugins(atlas::UiGlyphMaterialPlugin)
            .add_plugins(UiGradientMaterialPlugin)
            .add_plugins(gauge::UiGaugePlugin)
            .init_resource::<stream::TextSpeed>()
            .init_resource::<stream::DialogInputPolicy>()
            .init_resource::<clock::ClockTimer>()
            .init_resource::<DialogHost>()
            .init_resource::<camera::GameArea>()
            .init_resource::<Localization>()
            .add_systems(
                LanguageReload,
                resources::ui_load_gui_resources
                    .pipe(log_reload_failure)
                    .in_set(AppLoadSystems::RequiredResources),
            )
            .add_message::<animation::UiAnimationCompleted>()
            .add_systems(Startup, camera::ui_spawn_cameras)
            .add_systems(
                PostUpdate,
                (
                    camera::fit_game_area,
                    (camera::fit_frame_cameras, camera::fit_edge_anchors),
                )
                    .chain()
                    .before(CameraUpdateSystems)
                    .before(TransformSystems::Propagate),
            )
            .add_systems(
                PostUpdate,
                camera::ui_idle_empty_cameras.after(VisibilitySystems::VisibilityPropagate),
            )
            .add_systems(
                Update,
                text::mutable::ui_update_mutable_text.run_if(in_state(AppState::Running)),
            )
            .add_systems(
                Update,
                resources::sync_button_images.run_if(in_state(AppState::Running)),
            )
            .add_systems(
                PostUpdate,
                (
                    settings::apply_window_colors,
                    // Reveals rebuild the chrome after color changes and before clip tagging.
                    animation::ui_apply_window_reveal.before(clip::ui_apply_clip_rects),
                )
                    .chain()
                    .run_if(in_state(AppState::Running)),
            )
            .add_systems(
                Update,
                (
                    animation::ui_advance_translation_animations,
                    animation::ui_advance_color_alpha_animations,
                    animation::ui_advance_window_rect_animations
                        .in_set(animation::UiWindowRectSystems),
                    animation::ui_advance_visibility_animations,
                )
                    .run_if(in_state(AppState::Running)),
            )
            .add_systems(
                Update,
                window::ui_apply_window_depth
                    .after(animation::UiWindowRectSystems)
                    .run_if(in_state(AppState::Running)),
            )
            .add_systems(
                FixedUpdate,
                animation::ui_update_frame_effects.run_if(in_state(AppState::Running)),
            )
            .add_systems(
                OnEnter(AppState::LoadRequiredResources),
                resources::ui_load_gui_resources.in_set(AppLoadSystems::RequiredResources),
            )
            .add_systems(
                Update,
                (
                    effects::ui_update_rainbow_glyphs,
                    effects::ui_update_flash_glyphs,
                )
                    // Glyphs that a text update spawns take their effect
                    // color before their first frame.
                    .after(text::mutable::ui_update_mutable_text)
                    .run_if(in_state(AppState::Running)),
            );
    }
}
