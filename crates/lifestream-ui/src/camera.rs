//! Orthographic UI camera setup.
//!
//! The global UI camera uses a fixed orthographic projection sized to the
//! game's `320x240` logical resolution and stretched over the window. Debug
//! windows and the battle swirl draw on [`UiPlane::Global`].
//! The UI camera draws into the scene cameras' shared display-space texture
//! without clearing it, so UI blending works on display values over the scene.
//!
//! # Frame cameras
//!
//! Scenes that keep uniform logical pixels in any window, such as battle and
//! the world map, draw their UI with a frame camera ([`frame_camera`]) instead
//! of the stretched global camera. The menu UI camera ([`MenuUiCamera`]) is a
//! frame camera for [`UiPlane::Menu`] that exists for the whole
//! application run and draws menu screens, battle reward screens and menu fades.
//! The overlay camera is a frame camera for [`UiPlane::Overlay`] that also
//! exists for the whole run; it draws plugin notifications over every pass.
//! The field UI camera ([`FieldUiCamera`]) is a frame camera for the field UI
//! layers ([`UiPlane::Field`] and the field helper and fade z bands) that the
//! field spawns with its scene, so field windows and fades draw only while the
//! field scene draws. [`fit_frame_cameras`] fits every frame camera each frame
//! by its [`FrameFit`]: the field UI and mask cameras to the visible area of
//! the field frame ([`UiFrame::field`]), so field fades cover the field rectangle and
//! field windows keep their positions on the field view; scene UI cameras to
//! the visible area of the 320 by 240 frame; and the menu UI and title screen
//! cameras to a viewport clipped to the frame: these screens open after a fade
//! to black, and nothing they draw shows beside or below the frame. The
//! backdrop camera keeps the area outside the frame black.
//! [`UiFrame`] states the fitting rules:
//!
//! | Part | Rule |
//! | --- | --- |
//! | Scale | `s = min(window_width / 320, window_height / 240)` window pixels per logical pixel, the same on both axes |
//! | Frame | Centered horizontally, top edge at the window top |
//! | Visible area | `window / s` logical pixels: wider windows add columns at both sides, taller windows add rows below the frame |
//!
//! Content in frame coordinates keeps its distance to the window top. Content
//! that keeps its distance to another window edge adds [`UiFrame::left`] or
//! [`UiFrame::bottom_shift`] to its position. On a [`FrameFit::Frame`] camera,
//! children of an [`EdgeAnchor`] entity keep their distance to the left or
//! right window edge; [`fit_edge_anchors`] moves the anchor each frame.
//!
//! The field frame ([`UiFrame::field`]) fits the `320x224` field view, frame
//! rows `0..224`, into the window instead of the whole frame:
//!
//! | Part | Rule |
//! | --- | --- |
//! | Scale | `s = min(window_width / 320, window_height / 224)`, so the view fills the window height at 10:7 or wider |
//! | Frame | Centered horizontally; frame rows `0..224` centered vertically |
//! | Visible area | `window / s` logical pixels: wider windows add columns at both sides, windows narrower than 10:7 add the same number of rows above and below |
//!
//! The field scene, field movies and the field UI use this frame, so they
//! share scale and position in every window.
//!
//! Window chrome and content take the render layer of the window root, which
//! [`crate::window::UiWindowId`] selects. Frame, background, text, cursors
//! and clock glyphs therefore draw on the same camera, and window clipping
//! works in that camera's world coordinates. A scene moves its windows to a
//! frame camera by changing the window id's layer only.
//!
//! # Game area
//!
//! The window in the rules above is the [`GameArea`]: the largest centered
//! rectangle of the window with the aspect ratio from the graphics
//! preferences. [`fit_game_area`] sets it as viewport of every window camera,
//! so scenes draw only inside it and the backdrop camera keeps the bars black.

use lifestream_app::preferences::Preferences;
use lifestream_render::camera_passes::BackdropCamera;
use lifestream_render::graphics::FixedStartupWindow;
use lifestream_render::layer::{display_compositing, DisplayCompositing, UiPlane, BACKDROP_ORDER};

use bevy::camera::visibility::RenderLayers;
use bevy::camera::{RenderTarget, ScalingMode, Viewport};
use bevy::prelude::*;
use bevy::window::{PrimaryWindow, WindowRef};

/// Game logical viewport width in pixels.
pub const UI_WIDTH: f32 = 320.0;

/// Game logical viewport height in pixels.
pub const UI_HEIGHT: f32 = 240.0;

/// Height in logical pixels of the field view, which covers frame rows `0..224`.
///
/// Field scenes, field movies and field windows use this view; field window
/// rectangles stay inside rows `0..0xe0`.
pub const UI_FIELD_HEIGHT: f32 = 224.0;

/// Describes how the logical 320 by 240 frame fits into a window.
pub struct UiFrame {
    /// Window pixels per logical pixel, in the unit of the size the frame was built from.
    pub scale: f32,
    /// Visible window size in logical pixels.
    ///
    /// At least 320 by 240 for [`UiFrame::new`] and 320 by 224 for [`UiFrame::field`].
    pub size: Vec2,
    /// Frame row at the window top in logical pixels, Y down; zero or negative.
    pub top: f32,
}

impl UiFrame {
    /// Builds the frame for a window size in pixels; returns `None` for an empty or non-finite size.
    pub fn new(window: Vec2) -> Option<Self> {
        Self::fit(window, UI_HEIGHT, false)
    }

    /// Builds the field frame for a window size in pixels; returns `None` for an empty or non-finite size.
    ///
    /// The `320x224` field view fills the window height at 10:7 or wider and
    /// stays centered vertically in narrower windows. The module documentation
    /// states the rules.
    pub fn field(window: Vec2) -> Option<Self> {
        Self::fit(window, UI_FIELD_HEIGHT, true)
    }

    /// Fits `320 x height` frame rows from row 0 into `window`, centered vertically if `center` is set.
    fn fit(window: Vec2, height: f32, center: bool) -> Option<Self> {
        if !window.is_finite() || window.min_element() <= 0.0 {
            return None;
        }
        let scale = (window.x / UI_WIDTH).min(window.y / height);
        let size = window / scale;
        let top = if center { (height - size.y) * 0.5 } else { 0.0 };
        Some(Self { scale, size, top })
    }

    /// Returns the frame X of the window's left edge in logical pixels; zero or negative.
    ///
    /// Its negation is the X offset that moves right-anchored content to the window's right edge.
    pub fn left(&self) -> f32 {
        (UI_WIDTH - self.size.x) * 0.5
    }

    /// Returns the UI Y offset that moves bottom-anchored content to the window bottom.
    ///
    /// The value is in logical pixels with Y up. It is zero or negative for
    /// [`UiFrame::new`]; the field frame gives `240 - 224 = 16` when the window
    /// shows rows `0..224` only.
    pub fn bottom_shift(&self) -> f32 {
        UI_HEIGHT - self.top - self.size.y
    }

    /// Converts a viewport position to frame coordinates.
    ///
    /// `viewport` is in window pixels from the viewport's top-left corner. The
    /// result is in logical pixels with X right and Y down from the frame's
    /// top-left corner.
    pub fn to_frame(&self, viewport: Vec2) -> Vec2 {
        viewport / self.scale + Vec2::new(self.left(), self.top)
    }
}

/// Returns an orthographic frame camera bundle that draws `layer`.
///
/// The camera renders at the layer's order and does not clear the target.
/// Logical UI coordinates are frame coordinates with Y up after
/// [`fit_frame_camera`] runs; callers add their own marker component.
pub fn frame_camera(plane: UiPlane) -> impl Bundle {
    (
        FrameFit::for_plane(&plane),
        Camera2d,
        Camera {
            order: plane.order(),
            clear_color: ClearColorConfig::None,
            ..default()
        },
        Projection::from(OrthographicProjection {
            near: UI_CAMERA_NEAR,
            far: UI_CAMERA_FAR,
            viewport_origin: Vec2::ZERO,
            scaling_mode: ScalingMode::Fixed {
                width: UI_WIDTH,
                height: UI_HEIGHT,
            },
            ..OrthographicProjection::default_2d()
        }),
        Transform::from_xyz(0.0, 0.0, UI_CAMERA_Z),
        RenderLayers::layer(plane.id()),
        display_compositing(),
    )
}

/// Sets a [`frame_camera`] projection and position for `frame`.
///
/// Call in [`PostUpdate`] before camera and transform updates. The projection
/// covers the visible area, and its origin is the window's bottom-left corner
/// in frame coordinates with Y up, so frame row [`UiFrame::top`] is at the window top.
/// Unchanged values are not written, so change detection stays quiet.
pub fn fit_frame_camera(
    frame: &UiFrame,
    mut projection: Mut<Projection>,
    mut transform: Mut<Transform>,
) {
    if let Projection::Orthographic(orthographic) = projection.as_ref() {
        let unchanged = matches!(
            orthographic.scaling_mode,
            ScalingMode::Fixed { width, height } if width == frame.size.x && height == frame.size.y
        );
        if !unchanged {
            if let Projection::Orthographic(orthographic) = projection.as_mut() {
                orthographic.scaling_mode = ScalingMode::Fixed {
                    width: frame.size.x,
                    height: frame.size.y,
                };
            }
        }
    }
    let origin = Vec2::new(frame.left(), frame.bottom_shift());
    if transform.translation.truncate() != origin {
        transform.translation.x = origin.x;
        transform.translation.y = origin.y;
    }
}

/// Orthographic UI camera Z position in logical UI depth units.
const UI_CAMERA_Z: f32 = 999.0;
/// Orthographic UI camera near plane in logical UI depth units.
const UI_CAMERA_NEAR: f32 = -1000.0;
/// Orthographic UI camera far plane in logical UI depth units.
const UI_CAMERA_FAR: f32 = 1200.0;

/// Marker component for the orthographic global UI camera.
#[derive(Component, Debug)]
pub(crate) struct UiCamera;

/// Marks the frame camera that draws [`UiPlane::Menu`].
#[derive(Component, Debug)]
pub struct MenuUiCamera;

/// Marks the frame camera that draws the field UI layers.
///
/// The camera draws field helpers, VM fades, field windows and engine overlay
/// fades in frame coordinates. The field spawns it with its scene camera, so it
/// draws only while the field scene draws.
#[derive(Component, Debug)]
pub struct FieldUiCamera;

/// Selects how [`fit_frame_cameras`] fits a frame camera to its window.
///
/// [`frame_camera`] inserts it from the camera's [`UiPlane`]; the value stays
/// for the camera's lifetime.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameFit {
    /// The projection covers the visible area of the 320 by 240 frame.
    Frame,
    /// The projection covers the visible area of the field frame, whose view
    /// is the 320 by 224 field view.
    FieldFrame,
    /// The viewport is the 320 by 240 frame in physical window pixels.
    ///
    /// The camera's projection must cover 320 by 240 logical pixels with `(0,0)`
    /// at the bottom-left corner, as [`frame_camera`] spawns it. The viewport
    /// scale is `min(width / 320, height / 240)`, centered horizontally, with its
    /// top edge at the window top, so the content never draws in the side or
    /// bottom areas of the window.
    Clip,
}

impl FrameFit {
    /// Returns the fit that the frame camera of `plane` uses.
    fn for_plane(plane: &UiPlane) -> Self {
        match plane {
            UiPlane::Field | UiPlane::MovieMask => Self::FieldFrame,
            UiPlane::Menu | UiPlane::Title => Self::Clip,
            UiPlane::Global
            | UiPlane::Battle
            | UiPlane::World
            | UiPlane::GameOver
            | UiPlane::Credits
            | UiPlane::SwirlFeedback
            | UiPlane::Minigame
            | UiPlane::Overlay => Self::Frame,
        }
    }
}

/// Rectangle of the primary window that shows the game, in physical window pixels.
///
/// [`fit_game_area`] updates it in [`PostUpdate`]: it is the largest centered
/// rectangle with the ratio of
/// [`GraphicsPreferences::aspect_ratio`](lifestream_app::preferences::GraphicsPreferences::aspect_ratio).
/// The whole window is the area for
/// [`AspectRatio::Monitor`](lifestream_app::preferences::AspectRatio::Monitor), without
/// [`Preferences`] and while [`FixedStartupWindow`] exists. Window cameras
/// draw only inside the area, and the backdrop camera keeps the rest of the
/// window black. Code that fits content to the window uses its size in place
/// of the window size.
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct GameArea {
    /// Top-left corner in physical pixels from the window's top-left corner.
    pub position: UVec2,
    /// Size in physical pixels; zero without a primary window or while the window has no area.
    pub size: UVec2,
    /// Physical pixels per logical pixel of the primary window.
    pub scale_factor: f32,
}

impl Default for GameArea {
    /// Starts without area at scale factor 1.
    fn default() -> Self {
        Self {
            position: UVec2::ZERO,
            size: UVec2::ZERO,
            scale_factor: 1.0,
        }
    }
}

impl GameArea {
    /// Returns the size in logical window pixels.
    pub fn logical_size(&self) -> Vec2 {
        self.size.as_vec2() / self.scale_factor
    }
}

/// Updates [`GameArea`] and sets it as viewport of every window camera.
///
/// Runs in [`PostUpdate`] before [`fit_frame_cameras`] and before camera
/// updates, so projections use the area in the same frame. Cameras with
/// [`FrameFit::Clip`] get their viewport from [`fit_frame_cameras`], and the
/// backdrop camera keeps the whole window. An area that covers the whole
/// window clears the viewports. Without a primary window nothing changes.
pub fn fit_game_area(
    mut area: ResMut<GameArea>,
    preferences: Option<Res<Preferences>>,
    fixed: Option<Res<FixedStartupWindow>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut cameras: Query<
        (&mut Camera, &RenderTarget, Option<&FrameFit>),
        (With<DisplayCompositing>, Without<BackdropCamera>),
    >,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let target = window.physical_size();
    let ratio = preferences
        .filter(|_| fixed.is_none())
        .and_then(|preferences| preferences.graphics.aspect_ratio.ratio());
    let size = ratio.map_or(target, |(width, height)| {
        let (width, height) = (u64::from(width), u64::from(height));
        let (target_x, target_y) = (u64::from(target.x), u64::from(target.y));
        // A window wider than the ratio gets bars at the sides, a narrower window above and below.
        // The divided dimension is at most the window dimension, so it fits in `u32`.
        if target_x * height > target_y * width {
            UVec2::new(
                u32::try_from(target_y * width / height).unwrap_or(target.x),
                target.y,
            )
        } else {
            UVec2::new(
                target.x,
                u32::try_from(target_x * height / width).unwrap_or(target.y),
            )
        }
    });
    let fitted = GameArea {
        position: (target - size) / 2,
        size,
        scale_factor: window.resolution.scale_factor(),
    };
    let viewport = (size != target && size.min_element() > 0).then(|| Viewport {
        physical_position: fitted.position,
        physical_size: size,
        ..default()
    });
    if *area != fitted {
        *area = fitted;
    }
    for (mut camera, render_target, fit) in &mut cameras {
        if fit == Some(&FrameFit::Clip)
            || !matches!(render_target, RenderTarget::Window(WindowRef::Primary))
        {
            continue;
        }
        if !same_viewport(&camera.viewport, &viewport) {
            camera.viewport = viewport.clone();
        }
    }
}

/// Returns whether two viewports cover the same physical rectangle.
fn same_viewport(current: &Option<Viewport>, new: &Option<Viewport>) -> bool {
    match (current, new) {
        (Some(current), Some(new)) => {
            current.physical_position == new.physical_position
                && current.physical_size == new.physical_size
        }
        (None, None) => true,
        _ => false,
    }
}

/// Fits every [`FrameFit`] camera to the [`GameArea`].
///
/// Runs in [`PostUpdate`] after [`fit_game_area`] and before camera and
/// transform updates. While the area has no size, the cameras keep their last
/// values, and a [`FrameFit::Clip`] camera clears its viewport.
/// Unchanged values are not written, so change detection stays quiet.
pub fn fit_frame_cameras(
    area: Res<GameArea>,
    mut cameras: Query<(&FrameFit, &mut Camera, &mut Projection, &mut Transform)>,
) {
    for (fit, mut camera, projection, transform) in &mut cameras {
        match fit {
            FrameFit::Frame | FrameFit::FieldFrame => {
                let size = area.logical_size();
                let frame = if *fit == FrameFit::Frame {
                    UiFrame::new(size)
                } else {
                    UiFrame::field(size)
                };
                if let Some(frame) = frame {
                    fit_frame_camera(&frame, projection, transform);
                }
            }
            FrameFit::Clip => {
                let target = area.size;
                let viewport = (target.min_element() > 0).then(|| {
                    let scale = (target.x as f32 / UI_WIDTH).min(target.y as f32 / UI_HEIGHT);
                    // Rounding can give zero or a value one pixel above the area, so
                    // the size is clamped to at least one pixel and at most the area.
                    let size = (Vec2::new(UI_WIDTH, UI_HEIGHT) * scale)
                        .round()
                        .as_uvec2()
                        .clamp(UVec2::ONE, target);
                    Viewport {
                        physical_position: area.position + UVec2::new((target.x - size.x) / 2, 0),
                        physical_size: size,
                        ..default()
                    }
                });
                if !same_viewport(&camera.viewport, &viewport) {
                    camera.viewport = viewport;
                }
            }
        }
    }
}

/// Keeps the children of an entity at a window edge of the 320 by 240 frame.
///
/// Children use frame coordinates. [`fit_edge_anchors`] sets the anchor's X
/// translation each frame from the [`GameArea`]: [`UiFrame::left`] for the
/// left anchors and its negation for the right anchors. It also sets the Y
/// translation of the bottom anchors to [`UiFrame::bottom_shift`]. Other Y and
/// all Z translations stay as spawned. Use it only on layers that a
/// [`FrameFit::Frame`] camera draws.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum EdgeAnchor {
    /// Keeps the distance of the children to the left window edge.
    Left,
    /// Keeps the distance of the children to the right window edge.
    Right,
    /// Keeps the distance of the children to the left and the bottom window edges.
    BottomLeft,
    /// Keeps the distance of the children to the right and the bottom window edges.
    BottomRight,
}

/// Moves every [`EdgeAnchor`] to its window edge.
///
/// Runs in [`PostUpdate`] after [`fit_game_area`] and before transform
/// propagation. The edges are the edges of the [`GameArea`]; while it has no
/// size, the anchors keep their last values. Unchanged values are not written,
/// so change detection stays quiet.
pub fn fit_edge_anchors(area: Res<GameArea>, mut anchors: Query<(&EdgeAnchor, &mut Transform)>) {
    let Some(frame) = UiFrame::new(area.logical_size()) else {
        return;
    };
    for (anchor, mut transform) in &mut anchors {
        let x = match anchor {
            EdgeAnchor::Left | EdgeAnchor::BottomLeft => frame.left(),
            EdgeAnchor::Right | EdgeAnchor::BottomRight => -frame.left(),
        };
        if transform.translation.x != x {
            transform.translation.x = x;
        }
        let bottom = matches!(anchor, EdgeAnchor::BottomLeft | EdgeAnchor::BottomRight);
        if bottom && transform.translation.y != frame.bottom_shift() {
            transform.translation.y = frame.bottom_shift();
        }
    }
}

/// Marks a UI camera that renders only while visible content is on its layers.
///
/// Every camera pass costs render setup and command encoding even when it draws
/// nothing. [`ui_idle_empty_cameras`] owns the [`Camera::is_active`] flag of
/// marked cameras, so no other system may change it.
#[derive(Component, Debug)]
pub(crate) struct IdleWhenEmpty;

/// Turns marked UI cameras off while no visible mesh or sprite is on their layers.
///
/// Runs in [`PostUpdate`] after visibility propagation, so content spawned or
/// shown this frame keeps its camera on for this frame. Render extraction reads
/// the flag afterwards. Marked cameras do not clear the window texture, so an
/// inactive camera leaves the image unchanged.
pub(crate) fn ui_idle_empty_cameras(
    mut cameras: Query<(&mut Camera, &RenderLayers), With<IdleWhenEmpty>>,
    content: Query<
        (&InheritedVisibility, &RenderLayers),
        Or<(With<Mesh2d>, With<Mesh3d>, With<Sprite>)>,
    >,
) {
    for (mut camera, layers) in &mut cameras {
        let active = content
            .iter()
            .any(|(visibility, content)| visibility.get() && content.intersects(layers));
        if camera.is_active != active {
            camera.is_active = active;
        }
    }
}

/// Spawns the backdrop camera, the global UI camera and the menu UI camera.
///
/// The global and menu UI cameras carry [`IdleWhenEmpty`].
/// The backdrop camera draws nothing and clears the shared window texture to
/// black while no active scene camera clears it, so the UI cameras, which do
/// not clear, never draw over a stale image. The UI projection maps `(0,0)` at the
/// bottom-left corner and `(320,240)` at the top-right; [`fit_frame_cameras`]
/// fits the menu UI camera. All cameras use [`display_compositing`] and draw into the
/// scene cameras' texture.
pub fn ui_spawn_cameras(mut commands: Commands) {
    commands.spawn((
        BackdropCamera,
        Camera2d,
        Camera {
            order: BACKDROP_ORDER,
            clear_color: ClearColorConfig::Custom(Color::BLACK),
            ..default()
        },
        RenderLayers::none(),
        display_compositing(),
    ));
    let ui_layer_id = UiPlane::Global.id();
    commands.spawn((
        UiCamera,
        IdleWhenEmpty,
        Camera2d,
        Camera {
            order: UiPlane::Global.order(),
            clear_color: ClearColorConfig::None,
            ..default()
        },
        Projection::from(OrthographicProjection {
            near: UI_CAMERA_NEAR,
            far: UI_CAMERA_FAR,
            viewport_origin: Vec2::new(0.0, 0.0),
            scaling_mode: ScalingMode::Fixed {
                width: UI_WIDTH,
                height: UI_HEIGHT,
            },
            ..OrthographicProjection::default_2d()
        }),
        Transform::from_xyz(0.0, 0.0, UI_CAMERA_Z),
        RenderLayers::layer(ui_layer_id),
        display_compositing(),
    ));
    commands.spawn((MenuUiCamera, IdleWhenEmpty, frame_camera(UiPlane::Menu)));
    commands.spawn((IdleWhenEmpty, frame_camera(UiPlane::Overlay)));
}
