//! Camera window positioning and animated camera movement.
//!
//! The field camera operates in a logical 320x240 pixel space. A
//! [`FieldCameraWindow`] resource tracks the current window center and
//! drives the projection offset each frame.
//!
//! Steady-state behavior starts by following the current playable field
//! entity. [`FieldCameraSetWindowMode`] messages can later switch the
//! camera window to entity follow, playable follow, or fixed coordinates.
//! Scripted camera moves arrive as a [`CameraMoveRequest`] in
//! [`FieldSimulation`]; the fixed apply phase turns the request into
//! interpolation state and reports the scroll done when the move ends.
//! A view offset shifts the rendered window without
//! changing follow targets, scripted scroll targets, or scroll completion state.
//! Display offsets move model joints but do not affect camera-window follow
//! targets or section-7 clamping.
//!
//! # Clamp rule
//!
//! The original clamps the camera-window center to the section-7 bounds
//! inset by the `320x240` half-window: `left + 0xa0 ..= right - 0xa0` and
//! `top + 0x78 ..= bottom - 0x78`. The `224` rendered rows sit inside that
//! window with `8` rows of overscan above and below. Lifestream applies the
//! rule to the visible window of the field frame
//! ([`lifestream_ui::camera::UiFrame::field`]): `W x H` logical field pixels with
//! the camera-window center at frame row `112` and `E = (H - 224) / 2` extra
//! rows above and below the `224` view rows:
//!
//! | Axis | Extent before the center | Extent after the center |
//! | --- | --- | --- |
//! | X | `W / 2` | `W / 2` |
//! | Y | `112 + E + 8` | `112 + E + 8` |
//!
//! At `W = 320` and `H = 224` the extents are the original `0xa0` and `0x78`.
//! Per axis:
//!
//! - Field at least as large as the view: the view stays inside the field.
//! - Field smaller than the view: the field is centered in the view. When
//!   the view is larger than the original view on the axis, this also
//!   applies to scripted positions without clamp.
//!
//! Scripted moves without clamp may leave the bounds. On an axis where the
//! `320x224` view at the target still lies inside the bounds, the rendered
//! center is clamped to the visible window's range, so a wider window shows
//! no black beyond the field where the original view shows none. On other
//! axes the move stays unbounded.
//!
//! Fields that [`quirks::camera::letterboxes_original_view`] selects keep the
//! visible window at the original view, so they show the `320x224` view with
//! black bands at any window size.
//!
//! The diagonal restriction uses the ends of these ranges as its diagonal.
//!
//! # Original center
//!
//! [`FieldCameraWindow::original`] is the center that the original `320x224`
//! view has for the same follow target, scripted scroll and clamp. Field
//! movies cover the frame columns `0..320` of that view, so the movie systems
//! move the movie by the difference between the original and the rendered
//! center.
//!
//! # Movie camera center
//!
//! While a movie camera record controls the field camera, the record's screen
//! anchor sets the original center to `(anchor_x, -anchor_y)` in logical field
//! pixels, Y down. The anchor `(96, 60)` of `mkup.cam` therefore draws the
//! models `96` pixels left and `60` pixels down in the original view. The
//! difference between the original and the rendered center stays at its value
//! from the frame before the movie camera took over, so the movie covers the
//! same part of the visible window as the original view did, and the models
//! keep their place on the movie. Follow targets and scripted scrolls do not
//! move the window until the movie camera releases it.

use crate::{body::FieldBody, entity::FieldEntity, quirks, simulation::FieldSimulation, Field};
use lifestream_ui::camera::UiFrame;

use bevy::{ecs::message::MessageReader, prelude::*};
use lifestream_formats::fld::CameraDiagonalRestriction as ParsedCameraDiagonalRestriction;
use lifestream_vm_field::InterpolationCurve;
use log::{error, warn};

use lifestream_types::FrameDuration;

use super::{
    field::{FieldCamera, FieldModelCamera},
    projection::FieldPerspectiveProjection,
    shake::CameraShakeController,
    view_height::FieldCameraViewHeight,
    FIELD_LOGICAL_VIEWPORT_WIDTH, FIELD_RENDER_OVERSCAN, FIELD_RENDER_VIEWPORT_HEIGHT,
    FIELD_VIEW_CENTER_ROW,
};

/// Logical camera-window half-height in native field pixels.
const FIELD_LOGICAL_VIEWPORT_HALF_HEIGHT: i64 = 0x78;

/// Original `320x224` render view in frame coordinates, logical field pixels.
const ORIGINAL_VIEW: Rect = Rect {
    min: Vec2::ZERO,
    max: Vec2::new(FIELD_LOGICAL_VIEWPORT_WIDTH, FIELD_RENDER_VIEWPORT_HEIGHT),
};

/// Message to set the steady-state camera window mode.
///
/// Used by the player assignment system to bind the camera to an entity.
#[derive(Message, Clone, Debug)]
pub struct FieldCameraSetWindowMode(pub FieldCameraWindowMode);

/// Steady-state camera window behavior.
#[derive(Clone, Debug)]
pub enum FieldCameraWindowMode {
    /// Track a Bevy entity's position each frame.
    FollowsEntity(Entity),
    /// Track the current player-controlled field entity each frame.
    FollowsPlayableCharacter,
    /// Hold a fixed position in logical field pixels, Y down.
    ///
    /// The rendered center is computed again from `original` every frame, so
    /// it follows changes of the visible view size.
    FixedPosition {
        /// Camera-window center of the original `320x224` view.
        original: Vec2,
        /// Whether the rendered center is clamped to the field bounds.
        clamp: bool,
    },
}

/// A scripted camera move, instant or animated.
///
/// The field host stores it in [`FieldSimulation`]; [`camera_apply_move`]
/// takes it in the fixed apply phase of the same tick.
#[derive(Clone, Debug)]
pub struct CameraMoveRequest {
    /// Target destination in logical field pixels, or the Bevy entity
    /// whose field-viewport position should be tracked as target.
    pub target: CameraMoveTarget,
    /// Interpolation curve, or `None` for an instant snap.
    pub curve: Option<InterpolationCurve>,
    /// Length of the move in 30 Hz frames; ignored for instant moves.
    pub duration: FrameDuration,
    /// Target to follow after the move completes.
    pub follow_after: Option<CameraFollowTarget>,
    /// Whether field bounds clamping is enabled for this move.
    pub clamp_to_bounds: bool,
}

/// Target for a camera move.
#[derive(Clone, Copy, Debug)]
pub enum CameraMoveTarget {
    /// Move toward a Bevy entity's viewport position.
    Entity(Entity),
    /// Move toward the current player-controlled field entity.
    PlayableCharacter,
    /// Move to fixed coordinates in logical field pixels.
    Coordinates(f32, f32),
}

/// Target followed after a camera move completes.
#[derive(Clone, Copy, Debug)]
pub enum CameraFollowTarget {
    /// Follow a Bevy entity each frame.
    Entity(Entity),
    /// Follow the current player-controlled field entity each frame.
    PlayableCharacter,
}

impl CameraFollowTarget {
    /// Converts a follow target into steady-state camera-window mode.
    fn window_mode(&self) -> FieldCameraWindowMode {
        match self {
            Self::Entity(entity) => FieldCameraWindowMode::FollowsEntity(*entity),
            Self::PlayableCharacter => FieldCameraWindowMode::FollowsPlayableCharacter,
        }
    }
}

/// The logical camera window.
#[derive(Resource, Clone, Debug)]
pub struct FieldCameraWindow {
    /// Current camera window center in logical field pixels on the X axis.
    pub x: f32,
    /// Current camera window center in logical field pixels on the Y axis.
    /// Positive values move the window down.
    pub y: f32,
    /// Camera-window center of the original `320x224` view in logical field
    /// pixels, Y down.
    ///
    /// [`camera_positioning_update_camera_window`] writes it with the rendered
    /// center from the same target. It differs from the rendered center only
    /// when the visible window is larger than the original view and the clamp
    /// moves the two centers to different positions.
    pub(crate) original: Vec2,
    /// Camera-window center that the active movie camera record selects, in
    /// logical field pixels, Y down.
    ///
    /// The movie runtime writes it while a movie camera record controls the
    /// field camera and clears it when normal field composition returns.
    /// While it is present, it replaces the original center, and the rendered
    /// center keeps [`FieldCameraWindow::movie_offset`] to it.
    pub(crate) movie_center: Option<Vec2>,
    /// Original center minus rendered center, latched in the first frame of
    /// [`FieldCameraWindow::movie_center`] and cleared when it ends; logical
    /// field pixels, Y down.
    movie_offset: Option<Vec2>,
    /// Rendered window offset in logical field pixels.
    ///
    /// The offset is added after follow and scripted movement resolve the
    /// authoritative window center. Positive Y moves the rendered window down.
    /// The field debug plugin moves it; gameplay leaves it at zero.
    pub(crate) view_offset: Vec2,
    /// Left camera bound in native field pixels.
    pub(super) x_min: f32,
    /// Right camera bound in native field pixels.
    pub(super) x_max: f32,
    /// Top camera bound in native field pixels.
    pub(super) y_min: f32,
    /// Bottom camera bound in native field pixels.
    pub(super) y_max: f32,
    /// Visible window in frame coordinates: logical field pixels, X right and Y down.
    ///
    /// The `320x224` view covers `(0, 0)..(320, 224)`, and the rectangle
    /// contains it. [`camera_positioning_update_camera_window`] writes it from
    /// the window size each rendered frame before it clamps the center.
    pub(crate) view: Rect,
    /// Diagonal camera restriction in logical camera-window pixels.
    diagonal_restriction: FieldCameraDiagonalRestriction,
    /// Steady-state mode applied when no scripted move is active.
    mode: FieldCameraWindowMode,
    /// Active interpolation state, present while a scripted camera move
    /// is in progress. The field host reports a running scroll while it exists.
    pub(crate) movement: Option<CameraMovementState>,
    /// Whether field composition uses the scripted-scroll camera branch.
    ///
    /// Entity and coordinate camera scrolls latch this state after movement
    /// completion. Normal playable-character follow clears it.
    pub(crate) scripted_scroll_composition: bool,
    /// Whether the field shows only the original `320x224` view; set at field load
    /// from [`quirks::camera::letterboxes_original_view`].
    pub(crate) letterbox: bool,
    /// Area that the field mask keeps visible beyond the original view, in
    /// logical field pixels, Y down.
    ///
    /// It is the extent of the layer 0 and 1 tiles inside the camera bounds,
    /// set at field load. Camera bounds can reach past the tiles, as in field
    /// `colne_4`; the area beyond them holds no background, so models and
    /// helpers there stay masked. A field without tiles inside its bounds uses
    /// the bounds.
    pub(crate) field_rect: Rect,
}

/// Runtime state for an in-progress animated camera move.
#[derive(Clone, Debug)]
pub(crate) struct CameraMovementState {
    /// Interpolation curve driving the transition.
    curve: InterpolationCurve,
    /// Rendered camera position snapshot at the start of the move.
    start: Vec2,
    /// Original camera position snapshot at the start of the move.
    start_original: Vec2,
    /// Movement target.
    target: CameraMoveTarget,
    /// Length of the move in 30 Hz frames.
    duration: FrameDuration,
    /// Fixed ticks since the move started.
    elapsed: u16,
    /// Target to follow after the move finishes, if any.
    follow_after: Option<CameraFollowTarget>,
    /// Whether field bounds clamping applies to this move.
    clamp_to_bounds: bool,
}

/// Diagonal restriction applied to normal follow-camera window centers.
#[derive(Clone, Copy, Debug)]
enum FieldCameraDiagonalRestriction {
    /// No diagonal camera-window restriction applies.
    None,
    /// The camera center projects from top-left to bottom-right.
    TopLeftToBottomRight,
    /// The camera center projects from bottom-left to top-right.
    BottomLeftToTopRight,
}

impl FieldCameraWindow {
    /// Returns the rendered camera window center in logical field pixels.
    pub(crate) fn effective_center(&self) -> Vec2 {
        Vec2::new(self.x, self.y) + self.view_offset
    }

    /// Returns the area that the field mask keeps visible, in logical field
    /// pixels, Y down.
    ///
    /// `original` is the center of the original `320x224` view. The area is
    /// [`Self::field_rect`] extended to that view, or only that view when
    /// [`Self::letterbox`] is set.
    pub(crate) fn visible_field_rect(&self, original: Vec2) -> Rect {
        let half_view = ORIGINAL_VIEW.size() / 2.0;
        let view = Rect::from_corners(original - half_view, original + half_view);
        if self.letterbox {
            view
        } else {
            self.field_rect.union(view)
        }
    }

    /// Returns the lowest and highest camera-window centers for `view`.
    ///
    /// `view` is a visible window in frame coordinates. The values are in
    /// logical field pixels; the module documentation states the rule.
    fn center_ranges(&self, view: &Rect) -> (Vec2, Vec2) {
        let half_x = view.width() / 2.0;
        let before_y = FIELD_VIEW_CENTER_ROW - view.min.y + FIELD_RENDER_OVERSCAN;
        let after_y = view.max.y - FIELD_VIEW_CENTER_ROW + FIELD_RENDER_OVERSCAN;
        let (x_low, x_high) = center_range(self.x_min, self.x_max, half_x, half_x);
        let (y_low, y_high) = center_range(self.y_min, self.y_max, before_y, after_y);
        (Vec2::new(x_low, y_low), Vec2::new(x_high, y_high))
    }

    /// Returns `center` clamped to the rectangular field camera range for `view`.
    fn clamp_rectangular(&self, center: Vec2, view: &Rect) -> Vec2 {
        let (low, high) = self.center_ranges(view);
        // `max` then `min` cannot panic, unlike `clamp` with a rounded empty range.
        center.max(low).min(high)
    }

    /// Returns `center` clamped to the normal follow-camera range for `view`.
    ///
    /// Applies the section-7 diagonal restriction after rectangular clamping.
    fn clamp_follow(&self, center: Vec2, view: &Rect) -> Vec2 {
        let center = self.clamp_rectangular(center, view);
        let top = self.y_min as i64;
        let x = center.x as i64;
        let y = center.y as i64;

        let (low, high) = self.center_ranges(view);
        let left_center = low.x as i64;
        let right_center = high.x as i64;
        let top_center = low.y as i64;
        let bottom_center = high.y as i64;

        let dx = right_center - left_center;
        let (projection_numerator, denominator, dy_for_y, y_base) = match &self.diagonal_restriction
        {
            FieldCameraDiagonalRestriction::None => {
                return center;
            }
            FieldCameraDiagonalRestriction::TopLeftToBottomRight => {
                let dy = bottom_center - top_center;
                (
                    -((left_center - x) * dx + (top_center - y) * dy),
                    (dx * dx + dy * dy) >> 8,
                    dy,
                    top_center,
                )
            }
            FieldCameraDiagonalRestriction::BottomLeftToTopRight => {
                let dy = top_center - bottom_center;
                let denominator_dy_a = top - FIELD_LOGICAL_VIEWPORT_HALF_HEIGHT - bottom_center;
                let denominator_dy_b = top_center - bottom_center;
                (
                    -((left_center - x) * dx + (bottom_center - y) * dy),
                    (dx * dx + denominator_dy_a * denominator_dy_b) >> 8,
                    dy,
                    bottom_center,
                )
            }
        };

        if denominator == 0 {
            return center;
        }

        // The field runtime uses signed integer fixed-point math after the
        // rectangular clamp. This might seem inaccurate at first because
        // we could just use floats instead, but the inaccuracies in the calculation
        // are actually necessary to keep the camera properly contained
        // (see field ship_1 for an example).
        Vec2::new(
            (((projection_numerator * dx) / denominator) >> 8) as f32 + left_center as f32,
            (((projection_numerator * dy_for_y) / denominator) >> 8) as f32 + y_base as f32,
        )
    }

    /// Writes the rendered and the original center without clamping.
    ///
    /// On an axis where the visible window is larger than the original view
    /// and the field is not larger than the visible window, the rendered
    /// center stays at the value that centers the field, also for scripted
    /// positions outside the bounds.
    fn set_centers(&mut self, rendered: Vec2, original: Vec2) {
        let (low, high) = self.center_ranges(&self.view);
        let centered = low.cmpeq(high) & self.view.size().cmpgt(ORIGINAL_VIEW.size());
        let rendered = Vec2::select(centered, low, rendered);
        self.x = rendered.x;
        self.y = rendered.y;
        self.original = original;
    }

    /// Returns the rendered center for an unclamped scripted target.
    ///
    /// Per axis, the target is clamped to the visible window's range when the
    /// `320x224` rows that the original shows at the target lie inside the
    /// bounds; otherwise it stays as given. The overscan rows do not count,
    /// because the original never shows them. Both values are in logical field
    /// pixels, Y down.
    fn bounded_rendered_target(&self, target: Vec2) -> Vec2 {
        let half_view = Vec2::new(FIELD_LOGICAL_VIEWPORT_WIDTH / 2.0, FIELD_VIEW_CENTER_ROW);
        let inside = (target - half_view).cmpge(Vec2::new(self.x_min, self.y_min))
            & (target + half_view).cmple(Vec2::new(self.x_max, self.y_max));
        Vec2::select(inside, self.clamp_rectangular(target, &self.view), target)
    }

    /// Sets both centers and clamps each to the rectangular field bounds of its view.
    fn set_clamped(&mut self, rendered: Vec2, original: Vec2) {
        let rendered = self.clamp_rectangular(rendered, &self.view);
        let original = self.clamp_rectangular(original, &ORIGINAL_VIEW);
        self.set_centers(rendered, original);
    }

    /// Sets both centers to the follow target and applies the field
    /// restrictions of each view.
    fn set_follow(&mut self, target: Vec2) {
        let rendered = self.clamp_follow(target, &self.view);
        let original = self.clamp_follow(target, &ORIGINAL_VIEW);
        self.set_centers(rendered, original);
    }
}

/// Initializes the camera window resource from the field's camera range.
pub(super) fn camera_load_window(mut commands: Commands, field: Res<Field>) {
    let diagonal_restriction = match &field.fld.camera_diagonal_restriction {
        ParsedCameraDiagonalRestriction::None => FieldCameraDiagonalRestriction::None,
        ParsedCameraDiagonalRestriction::TopLeftToBottomRight => {
            FieldCameraDiagonalRestriction::TopLeftToBottomRight
        }
        ParsedCameraDiagonalRestriction::BottomLeftToTopRight => {
            FieldCameraDiagonalRestriction::BottomLeftToTopRight
        }
    };

    let bounds = Rect::new(
        f32::from(field.fld.camera_range.left),
        f32::from(field.fld.camera_range.top),
        f32::from(field.fld.camera_range.right),
        f32::from(field.fld.camera_range.bottom),
    );
    // Layer 0 and 1 tiles are 16 field pixels square.
    let tiles = field.fld.layers[..2]
        .iter()
        .flatten()
        .flat_map(|layer| &layer.tiles)
        .map(|tile| {
            let min = Vec2::new(f32::from(tile.position_x), f32::from(tile.position_y));
            Rect::from_corners(min, min + 16.0)
        })
        .reduce(|extent, tile| extent.union(tile));
    let field_rect = tiles
        .map(|tiles| tiles.intersect(bounds))
        .filter(|rect| !rect.is_empty())
        .unwrap_or(bounds);

    commands.insert_resource(FieldCameraWindow {
        x: 0.0,
        y: 0.0,
        original: Vec2::ZERO,
        movie_center: None,
        movie_offset: None,
        view_offset: Vec2::ZERO,
        x_min: field.fld.camera_range.left as f32,
        x_max: field.fld.camera_range.right as f32,
        y_min: field.fld.camera_range.top as f32,
        y_max: field.fld.camera_range.bottom as f32,
        view: ORIGINAL_VIEW,
        diagonal_restriction,
        mode: FieldCameraWindowMode::FollowsPlayableCharacter,
        movement: None,
        scripted_scroll_composition: false,
        letterbox: quirks::camera::letterboxes_original_view(&field.fld.name),
        field_rect,
    });
}

/// Applies steady-state window mode changes from the player assignment
/// system and other sources.
pub(super) fn camera_set_window_mode_listener(
    mut events: MessageReader<FieldCameraSetWindowMode>,
    mut field_camera_window: ResMut<FieldCameraWindow>,
) {
    for event in events.read() {
        field_camera_window.mode = event.0.clone();
        field_camera_window.scripted_scroll_composition = false;
    }
}

/// Applies the camera move request of the current tick to the camera window resource.
///
/// Instant moves snap immediately and report the scroll done.
/// Animated moves initialize interpolation state for the free-running
/// positioning system. [`camera_advance_scroll`] advances animated moves in
/// the fixed state-update phase and ends them.
pub(super) fn camera_apply_move(
    mut simulation: ResMut<FieldSimulation>,
    mut camera_window: ResMut<FieldCameraWindow>,
    field_camera: Res<FieldCamera>,
    view_height: Res<FieldCameraViewHeight>,
    bodies: Query<&FieldBody>,
    field_entities: Query<(Entity, &FieldEntity)>,
) {
    // Scripts place entities on their bodies; the drawn transforms follow at
    // the end of the tick.
    let position_of = |entity: Entity| bodies.get(entity).ok().map(|body| body.position);

    if let Some(msg) = simulation.camera.move_request.take() {
        camera_window.scripted_scroll_composition =
            !matches!(&msg.target, CameraMoveTarget::PlayableCharacter);
        match &msg.curve {
            None => {
                // Instant snap.
                let Some((tx, ty)) = resolve_move_target(
                    &msg.target,
                    &field_camera,
                    &view_height,
                    &position_of,
                    &field_entities,
                ) else {
                    camera_window.movement = None;
                    if let Some(follow_target) = msg.follow_after {
                        camera_window.mode = follow_target.window_mode();
                    }
                    return;
                };

                let target = Vec2::new(tx, ty);
                if msg.clamp_to_bounds && msg.follow_after.is_some() {
                    camera_window.set_follow(target);
                } else if msg.clamp_to_bounds {
                    camera_window.set_clamped(target, target);
                } else {
                    let rendered = camera_window.bounded_rendered_target(target);
                    camera_window.set_centers(rendered, target);
                }

                // Update steady-state mode. Entity targets with follow
                // resume tracking; everything else holds the position.
                if let Some(follow_target) = msg.follow_after {
                    camera_window.mode = follow_target.window_mode();
                } else {
                    camera_window.mode = FieldCameraWindowMode::FixedPosition {
                        original: camera_window.original,
                        clamp: msg.clamp_to_bounds,
                    };
                }

                // Cancel any ongoing movement.
                camera_window.movement = None;
            }
            Some(curve) => {
                // Start an animated move.
                let start = Vec2::new(camera_window.x, camera_window.y);
                let start_original = camera_window.original;

                camera_window.movement = Some(CameraMovementState {
                    curve: *curve,
                    start,
                    start_original,
                    target: msg.target,
                    duration: msg.duration,
                    elapsed: 0,
                    follow_after: msg.follow_after,
                    clamp_to_bounds: msg.clamp_to_bounds,
                });
            }
        }
    }
}

/// Advances camera window interpolation and steady-state tracking.
///
/// When an animated move is active, it takes priority. Once it completes,
/// the camera transitions to its steady-state mode (follow or fixed).
pub(crate) fn camera_positioning_update_camera_window(
    time: Res<Time<Fixed>>,
    mut camera_window: ResMut<FieldCameraWindow>,
    field_camera: Res<FieldCamera>,
    mut cameras: Query<(&Camera, &mut Projection), With<FieldModelCamera>>,
    entity_transforms: Query<&Transform>,
    field_entities: Query<(Entity, &FieldEntity)>,
    shake_controller: Query<&CameraShakeController>,
    view_height: Res<FieldCameraViewHeight>,
) -> Result {
    let (camera, mut projection) = cameras.single_mut()?;
    // The field frame scale is `min(width / 320, height / 224)` window pixels
    // per logical field pixel, so the visible window contains the `320x224`
    // view. The clamp below uses this window. A letterboxed field keeps the
    // original view.
    if let Some(frame) = camera
        .logical_viewport_size()
        .and_then(UiFrame::field)
        .filter(|_| !camera_window.letterbox)
    {
        let view = Rect::from_corners(
            Vec2::new(frame.left(), frame.top),
            Vec2::new(frame.left(), frame.top) + frame.size,
        );
        if camera_window.view != view {
            camera_window.view = view;
        }
    }
    let view = camera_window.view;
    // The centers still hold the last frame before the movie camera, which
    // the latch needs.
    camera_window.movie_offset = match (camera_window.movie_center, camera_window.movie_offset) {
        (None, _) => None,
        (Some(_), Some(offset)) => Some(offset),
        (Some(_), None) => {
            Some(camera_window.original - Vec2::new(camera_window.x, camera_window.y))
        }
    };

    // Check if an animated move is in progress. We compute the
    // interpolated position and elapsed time first, then apply them
    // to avoid overlapping mutable borrows on the resource.
    let movement_result = camera_window.movement.as_ref().map(|movement| {
        // The fixed tick counts whole frames; the overstep fraction places the
        // rendered frame between the last tick and the next one.
        let frames = f32::from(movement.duration.0);
        let fraction = if frames > 0.0 {
            (f32::from(movement.elapsed) + time.overstep_fraction()) / frames
        } else {
            1.0
        };
        let t = movement.curve.ease(fraction);

        let position = resolve_move_target(
            &movement.target,
            &field_camera,
            &view_height,
            &|entity: Entity| {
                entity_transforms
                    .get(entity)
                    .ok()
                    .map(|transform| transform.translation)
            },
            &field_entities,
        );

        // Each center moves from its own start, so the original center
        // follows the original scroll path.
        // An unclamped move ends at the bounded rendered target, so the pan
        // stays smooth when it starts outside the bounds and ends inside.
        let positions = position.map(|(tx, ty)| {
            let target = Vec2::new(tx, ty);
            let rendered = if movement.clamp_to_bounds {
                target
            } else {
                camera_window.bounded_rendered_target(target)
            };
            (
                movement.start.lerp(rendered, t),
                movement.start_original.lerp(target, t),
            )
        });
        (positions, movement.clamp_to_bounds)
    });

    if let Some((positions, clamp)) = movement_result {
        if let Some((rendered, original)) = positions {
            if clamp {
                camera_window.set_clamped(rendered, original);
            } else {
                camera_window.set_centers(rendered, original);
            }
        }
    } else if camera_window.movement.is_none() {
        // No active movement — run steady-state tracking.
        match camera_window.mode.clone() {
            FieldCameraWindowMode::FollowsEntity(entity) => {
                if let Some((x, y)) =
                    resolve_follow_position(entity, &field_camera, &entity_transforms, &view_height)
                {
                    camera_window.set_follow(Vec2::new(x, y));
                }
            }
            FieldCameraWindowMode::FollowsPlayableCharacter => {
                if let Some(entity) = playable_entity(&field_entities) {
                    if let Some((x, y)) = resolve_follow_position(
                        entity,
                        &field_camera,
                        &entity_transforms,
                        &view_height,
                    ) {
                        camera_window.set_follow(Vec2::new(x, y));
                    }
                }
            }
            FieldCameraWindowMode::FixedPosition { original, clamp } => {
                // The view size can change after the position was set, for
                // example when the first scripted move runs before the view
                // takes the window size. The rendered center therefore uses
                // the current view.
                if clamp {
                    camera_window.set_clamped(original, original);
                } else {
                    let rendered = camera_window.bounded_rendered_target(original);
                    camera_window.set_centers(rendered, original);
                }
            }
        }
    }
    // The movie camera center ignores the field bounds. The rendered center
    // keeps the latched offset, so the movie stays over the part of the
    // window that the original view covered when the movie camera started.
    if let (Some(center), Some(offset)) = (camera_window.movie_center, camera_window.movie_offset) {
        camera_window.x = center.x - offset.x;
        camera_window.y = center.y - offset.y;
        camera_window.original = center;
    }

    let (shake_x, shake_y) = match shake_controller.single() {
        Ok(controller) => (controller.x_offset(), controller.y_offset()),
        Err(_) => (0.0, 0.0),
    };

    match *projection {
        Projection::Custom(ref mut p_maybe) => {
            let p = p_maybe
                .get_mut::<FieldPerspectiveProjection>()
                .ok_or("Custom projection is not a FieldPerspectiveProjection")?;
            let effective_center = camera_window.effective_center();

            // Camera window contributes the scrolled position; the shake
            // controller adds an oscillating offset on top. Y axes share
            // the same negation convention as the window write below.
            p.offset = Vec3::new(
                -effective_center.x + shake_x,
                effective_center.y + shake_y,
                0.0,
            );
            // The camera-window center appears at frame position (160, 112).
            // Frame coordinates (Y down) convert to logical field pixels with
            // Y up and the origin at the center: `(x - 160, 112 - y)`.
            p.view_rect = Rect::new(
                view.min.x - FIELD_LOGICAL_VIEWPORT_WIDTH / 2.0,
                FIELD_VIEW_CENTER_ROW - view.max.y,
                view.max.x - FIELD_LOGICAL_VIEWPORT_WIDTH / 2.0,
                FIELD_VIEW_CENTER_ROW - view.min.y,
            );
        }
        _ => {
            error!("Projection is not a custom projection");
        }
    }
    Ok(())
}

/// Returns the lowest and highest camera-window centers on one axis.
///
/// `min` and `max` are the field bounds and `before` and `after` the visible
/// extents before and after the center, all in logical field pixels. A field
/// smaller than the visible extent gives the center that places the field in
/// the middle of the visible extent.
fn center_range(min: f32, max: f32, before: f32, after: f32) -> (f32, f32) {
    if max - min >= before + after {
        (min + before, max - after)
    } else {
        let center = (min + before + max - after) / 2.0;
        (center, center)
    }
}

/// Advances an animated camera move by a frame and ends it after its last frame.
///
/// Runs during fixed state update, before the VM tick, so a scroll wait sees
/// the end in the same tick. A move of `n` frames reaches its target at frame
/// `n`; it ends on the following tick, so the target renders before the camera
/// returns to its steady-state mode.
pub(crate) fn camera_advance_scroll(mut camera_window: ResMut<FieldCameraWindow>) {
    let Some(movement) = camera_window.movement.as_mut() else {
        return;
    };
    movement.elapsed = movement.elapsed.saturating_add(1);
    if movement.elapsed <= movement.duration.0 {
        return;
    }

    let Some(movement) = camera_window.movement.take() else {
        return;
    };

    if let Some(follow_target) = movement.follow_after {
        camera_window.mode = follow_target.window_mode();
    } else {
        camera_window.mode = FieldCameraWindowMode::FixedPosition {
            original: camera_window.original,
            clamp: movement.clamp_to_bounds,
        };
    }
}

/// Resolves a [`CameraMoveTarget`] to logical field-pixel coordinates.
///
/// `position_of` returns the field-unit position of an entity: its body on
/// the fixed tick, its drawn transform on render updates.
fn resolve_move_target(
    target: &CameraMoveTarget,
    field_camera: &FieldCamera,
    view_height: &FieldCameraViewHeight,
    position_of: &dyn Fn(Entity) -> Option<Vec3>,
    field_entities: &Query<(Entity, &FieldEntity)>,
) -> Option<(f32, f32)> {
    match target {
        CameraMoveTarget::Entity(entity) => {
            let Some(mut target_position) = position_of(*entity) else {
                warn!(
                    "Camera move target entity {:?} has no position; falling back to origin",
                    entity,
                );
                return Some((0.0, 0.0));
            };
            target_position.z += view_height.current();
            let position = field_camera.world_to_field_viewport(target_position);
            Some((position.x, position.y))
        }
        CameraMoveTarget::PlayableCharacter => {
            let Some(entity) = playable_entity(field_entities) else {
                warn!("Camera move target playable character is not set; skipping");
                return None;
            };

            let Some(mut target_position) = position_of(entity) else {
                warn!(
                    "Camera move target playable character {:?} has no position; skipping",
                    entity,
                );
                return None;
            };
            target_position.z += view_height.current();
            let position = field_camera.world_to_field_viewport(target_position);
            Some((position.x, position.y))
        }
        // Negate Y to convert from native field coordinates
        // (positive Y = down) to the camera-window viewport space
        // (positive Y = down after world_to_field_viewport's Y flip).
        // Background tiles apply the same negation during positioning.
        CameraMoveTarget::Coordinates(x, y) => Some((*x, -*y)),
    }
}

/// Resolves the current player-controlled field entity.
fn playable_entity(field_entities: &Query<(Entity, &FieldEntity)>) -> Option<Entity> {
    field_entities
        .iter()
        .find(|(_, field_entity)| field_entity.player_controlled)
        .map(|(entity, _)| entity)
}

/// Resolves a followed entity to logical field-pixel coordinates.
fn resolve_follow_position(
    entity: Entity,
    field_camera: &FieldCamera,
    entity_transforms: &Query<&Transform>,
    view_height: &FieldCameraViewHeight,
) -> Option<(f32, f32)> {
    let Ok(transform) = entity_transforms.get(entity) else {
        warn!(
            "Camera follow entity {:?} has no transform; skipping",
            entity,
        );
        return None;
    };
    // View-height shifts the follow target along the native Z axis before projection.
    // The camera follow path consumes that adjusted point before applying
    // logical-center subtraction.
    let mut follow_position = transform.translation;
    follow_position.z += view_height.current();
    let position = field_camera.world_to_field_viewport(follow_position);
    Some((position.x, position.y))
}
