//! Render layer IDs, camera ordering and UI z bands.
//!
//! Every camera pass draws one Bevy
//! [`RenderLayers`](bevy::camera::visibility::RenderLayers) layer at a fixed
//! camera order. [`SceneLayer`] lists the perspective and backdrop passes of the
//! field, battle, world and minigame scenes. [`UiPlane`] lists the orthographic frame
//! passes: scene UI, menus, masks and full-screen overlays. Inside a plane,
//! entities sort by the z band constants of [`UiPlane`].
//!
//! | Pass | Layer | Order |
//! |---|---:|---:|
//! | Backdrop clear | none | [`BACKDROP_ORDER`] |
//! | [`SceneLayer::WorldSky`] | 21 | -1 |
//! | [`SceneLayer::Field`] | 10 | 10 |
//! | [`SceneLayer::BattleBackground`] | 11 | 11 |
//! | [`SceneLayer::Battle`] | 12 | 12 |
//! | [`SceneLayer::MinigameBackdrop`] | 14 | 13 |
//! | [`SceneLayer::Minigame`] | 13 | 14 |
//! | [`SceneLayer::CreditsMovie`] | 15 | 15 |
//! | [`UiPlane::Title`] | 30 | 100 |
//! | [`UiPlane::GameOver`] | 31 | 110 |
//! | [`UiPlane::Credits`] | 33 | 120 |
//! | [`UiPlane::Battle`] | 22 | 400 |
//! | [`UiPlane::World`] | 23 | 450 |
//! | [`UiPlane::Minigame`] | 28 | 460 |
//! | [`UiPlane::Field`] | 26 | 490 |
//! | [`UiPlane::SwirlFeedback`] | 32 | 499 |
//! | [`UiPlane::Global`] | 20 | 500 |
//! | [`UiPlane::Menu`] | 24 | 550 |
//! | [`UiPlane::MovieMask`] | 25 | 600 |
//! | [`UiPlane::Overlay`] | 34 | 650 |
//!
//! Battle effect capture uses the layers from [`CAPTURE_FIRST_LAYER`] upward.
//! The field camera also draws [`FIELD_MOVIE_LAYER`].
//!
//! # Compositing
//!
//! Every camera that draws to the window uses [`display_compositing`]. The
//! cameras then share a main texture that stores display (gamma-encoded) color
//! values, so all blending, including UI over the scene, works on display
//! values like the original renderer. Shaders write display values: Bevy's 2D
//! shaders encode through `SRGB_OUTPUT`, and the 3D shaders encode themselves.

use bevy::{
    camera::CompositingSpace,
    prelude::*,
    render::{extract_component::ExtractComponent, RenderApp},
};

/// Camera order of the backdrop camera that clears the window before every pass.
pub const BACKDROP_ORDER: isize = -1000;

/// First render layer of the battle effect capture passes.
pub const CAPTURE_FIRST_LAYER: usize = 64;

/// Render layer of the field movie quad.
///
/// The field camera draws it together with the field scene layer. It has no
/// camera pass of its own, so the field camera can draw the movie without the
/// field scene.
pub const FIELD_MOVIE_LAYER: usize = 16;

/// Selects a perspective or backdrop scene pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SceneLayer {
    /// Field models, background tiles and movie frames.
    Field,
    /// Battle stage geometry drawn before battle foreground geometry.
    BattleBackground,
    /// Battle foreground geometry and actor models.
    Battle,
    /// World map sky gradient and artwork, drawn before the world terrain camera at order 0.
    WorldSky,
    /// Minigame backdrop drawn before the minigame scene.
    MinigameBackdrop,
    /// Minigame road and models.
    Minigame,
    /// Full-screen startup and ending movies owned by the credits scene crate.
    CreditsMovie,
}

impl SceneLayer {
    /// Returns the render layer ID of the pass.
    pub fn id(&self) -> usize {
        match self {
            Self::Field => 10,
            Self::BattleBackground => 11,
            Self::Battle => 12,
            Self::WorldSky => 21,
            Self::MinigameBackdrop => 14,
            Self::Minigame => 13,
            Self::CreditsMovie => 15,
        }
    }

    /// Returns the camera order of the pass; lower orders draw first.
    pub fn order(&self) -> isize {
        match self {
            Self::Field => 10,
            Self::BattleBackground => 11,
            Self::Battle => 12,
            Self::WorldSky => -1,
            Self::MinigameBackdrop => 13,
            Self::Minigame => 14,
            Self::CreditsMovie => 15,
        }
    }
}

/// Selects an orthographic frame pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiPlane {
    /// Debug windows and engine-wide UI outside scene UI composition.
    Global,
    /// Field helpers, script fades, field windows and engine field fades.
    ///
    /// The plane draws over the field scene and below [`UiPlane::Global`].
    Field,
    /// Battle UI over the battle scene and below [`UiPlane::Global`].
    Battle,
    /// World map overlays and dialogs; entities use the field z bands inside this plane.
    World,
    /// Menu screens, battle reward screens and menu fades over every scene UI.
    Menu,
    /// Black mask outside the movie rectangle while a field movie plays; draws after every other pass.
    MovieMask,
    /// Title screen.
    Title,
    /// Game over screen.
    GameOver,
    /// Battle swirl feedback grid, drawn below [`UiPlane::Global`].
    SwirlFeedback,
    /// Minigame HUD and fades over the minigame scene and below [`UiPlane::Field`].
    Minigame,
    /// Startup artwork and ending credits lines, captions and fades over the credits movies.
    Credits,
    /// Notifications and status icons of plugins, such as received items;
    /// draws after every other pass, so menus and fades do not hide it.
    Overlay,
}

impl UiPlane {
    /// Z band of field helpers, below script fades.
    pub const HELPER_Z: f32 = -10.0;
    /// Z band of the field mask, over field helpers and below script fades.
    pub const FIELD_MASK_Z: f32 = -5.0;
    /// Z band of script-controlled fades, which cover the scene but not windows.
    pub const SCRIPT_FADE_Z: f32 = 0.0;
    /// Z band of dialog and clock windows.
    pub const WINDOW_Z: f32 = 100.0;
    /// Z band of engine fades, which cover the scene and windows.
    pub const OVERLAY_FADE_Z: f32 = 200.0;
    /// Z band of global, battle and menu content.
    pub const CONTENT_Z: f32 = 300.0;
    /// Z band of menu fades; party window bands, title content and prompts stay below it.
    pub const MENU_FADE_Z: f32 = 500.0;

    /// Returns the render layer ID of the plane.
    pub fn id(&self) -> usize {
        match self {
            Self::Global => 20,
            Self::Battle => 22,
            Self::World => 23,
            Self::Menu => 24,
            Self::MovieMask => 25,
            Self::Field => 26,
            Self::Title => 30,
            Self::GameOver => 31,
            Self::SwirlFeedback => 32,
            Self::Minigame => 28,
            Self::Credits => 33,
            Self::Overlay => 34,
        }
    }

    /// Returns the camera order of the plane; lower orders draw first.
    pub fn order(&self) -> isize {
        match self {
            Self::Title => 100,
            Self::GameOver => 110,
            Self::Credits => 120,
            Self::Battle => 400,
            Self::World => 450,
            Self::Minigame => 460,
            Self::Field => 490,
            Self::SwirlFeedback => 499,
            Self::Global => 500,
            Self::Menu => 550,
            Self::MovieMask => 600,
            Self::Overlay => 650,
        }
    }
}

/// Marks a camera whose shaders write display-space colors.
///
/// Scene and UI camera construction insert this alongside [`CompositingSpace::Srgb`].
/// [`CameraPassPlugin`](crate::camera_passes::CameraPassPlugin) extracts the marker
/// and sets the resolved color space before view preparation. The marker stays
/// authoritative until the camera is removed, including on offscreen targets.
#[derive(Component, Clone, Copy, ExtractComponent)]
#[extract_app(RenderApp)]
pub struct DisplayCompositing;

/// Returns the display-space settings every window camera uses.
///
/// Cameras with the same target, texture format, texture usage and multisample count
/// draw into the same main texture in order. [`DisplayCompositing`] keeps its
/// display encoding authoritative for custom scene shaders and UI shaders.
/// Callers install [`CameraPassPlugin`](crate::camera_passes::CameraPassPlugin).
/// The returned 4x multisampling is the count every GPU supports.
/// [`GraphicsPlugin`](crate::graphics::GraphicsPlugin) replaces it with the
/// anti-aliasing preference before the camera renders its first frame.
pub fn display_compositing() -> (CompositingSpace, Msaa, DisplayCompositing) {
    (CompositingSpace::Srgb, Msaa::Sample4, DisplayCompositing)
}
