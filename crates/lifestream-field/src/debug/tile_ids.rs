//! Background tile ID debug overlay lives here.
//!
//! The module owns a developer-facing overlay that labels visible field
//! background tiles in screen space. It reads background tile metadata
//! components and UI font resources during render updates, then draws
//! translucent tile bounds and bitmap tile IDs on the field helper layer in frame coordinates. The
//! overlay leaves simulation state, background materials, render phases, and
//! depth writes unchanged.

use crate::FieldUpdate;
use crate::{
    background::{tile::BackgroundTileInfo, FieldLayerType},
    camera::{
        position::FieldCameraWindow, FIELD_LOGICAL_VIEWPORT_WIDTH, FIELD_RENDER_VIEWPORT_HEIGHT,
    },
    field_running, FieldPhase, FieldSceneEntity,
};
use lifestream_render::layer::UiPlane;
use lifestream_ui::{
    camera::UI_HEIGHT, canvas::UiCanvas, resources::FontColor, LifestreamUi, UiPointLowRes,
    UiSizeLowRes,
};

use bevy::{camera::visibility::RenderLayers, ecs::message::MessageReader, prelude::*};

/// UI-layer Z position for tile ID overlay roots.
const TILE_ID_OVERLAY_Z: f32 = 40.0;

/// Scale applied to tile ID text glyph roots.
const TILE_ID_LABEL_SCALE: f32 = 0.5;

/// Selected layer for the background tile ID overlay.
///
/// [`BackgroundTileIdOverlayToggle`] advances this resource. Overlay systems
/// read it during [`FieldPhase::Ready`], and the value stays authoritative
/// until the next toggle message or field load.
#[derive(Resource, Debug, Clone, Copy, Default, Eq, PartialEq)]
pub(crate) enum BackgroundTileIdOverlay {
    /// Background tile ID labels are hidden.
    #[default]
    Disabled,
    /// Layer 0 base background tile ID labels are drawn.
    Layer0,
    /// Layer 1 overlay background tile ID labels are drawn.
    Layer1,
    /// Layer 2 overlay background tile ID labels are drawn.
    Layer2,
    /// Layer 3 overlay background tile ID labels are drawn.
    Layer3,
}

/// Message that advances background tile ID overlay layer selection.
///
/// Field input produces this message. The overlay toggle system consumes it
/// during `Update`; each message advances the latched
/// [`BackgroundTileIdOverlay`].
#[derive(Message)]
pub(crate) struct BackgroundTileIdOverlayToggle;

/// Marker for a root entity owned by the tile ID overlay.
#[derive(Component, Debug)]
struct BackgroundTileIdOverlayLabel {
    /// Background tile metadata entity that owns the displayed ID.
    tile_entity: Entity,
}

/// Depth class used to color tile ID labels and bounds.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
enum BackgroundTileDepthClass {
    /// Tile with `z_order = 1` or raw transformed depth `10000`.
    NearSentinel,
    /// Tile with sprite-id depth `4090` or above.
    FarBucket,
    /// Tile with ordinary depth metadata.
    Normal,
}

impl BackgroundTileDepthClass {
    /// Returns the class for a background tile.
    fn from_tile_info(tile: &BackgroundTileInfo) -> Self {
        if tile.z_order == 1 || tile.raw_z_depth == 10_000 {
            Self::NearSentinel
        } else if tile.z_order >= 4_090 {
            Self::FarBucket
        } else {
            Self::Normal
        }
    }

    /// Returns the bitmap font color for this class.
    fn font_color(&self) -> FontColor {
        match self {
            Self::NearSentinel => FontColor::Yellow,
            Self::FarBucket => FontColor::Cyan,
            Self::Normal => FontColor::White,
        }
    }

    /// Returns the translucent rectangle material color for this class.
    fn material_color(&self) -> Color {
        match self {
            Self::NearSentinel => Color::srgba(1.0, 0.84, 0.0, 0.18),
            Self::FarBucket => Color::srgba(0.0, 0.75, 1.0, 0.18),
            Self::Normal => Color::srgba(1.0, 1.0, 1.0, 0.12),
        }
    }
}

/// Plugin that registers background tile ID overlay state and systems.
///
/// The plugin registers [`BackgroundTileIdOverlay`],
/// [`BackgroundTileIdOverlayToggle`], and UI overlay systems that draw tile IDs
/// for the selected background layer during `Update`.
pub(crate) struct FieldTileIdOverlayPlugin;

impl Plugin for FieldTileIdOverlayPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BackgroundTileIdOverlay>()
            .add_message::<BackgroundTileIdOverlayToggle>()
            .add_systems(
                FieldUpdate,
                (
                    background_tile_id_overlay_toggle,
                    background_tile_id_overlay_sync.run_if(field_running),
                )
                    .chain(),
            )
            .add_systems(
                OnEnter(FieldPhase::Load),
                background_tile_id_overlay_disable,
            );
    }
}

/// Advances the overlay layer selection and removes the labels of the previous layer.
fn background_tile_id_overlay_toggle(
    mut commands: Commands,
    mut messages: MessageReader<BackgroundTileIdOverlayToggle>,
    tiles: Query<&BackgroundTileInfo>,
    labels: Query<Entity, With<BackgroundTileIdOverlayLabel>>,
    mut overlay: ResMut<BackgroundTileIdOverlay>,
) {
    let layer2_has_tiles = tiles
        .iter()
        .any(|tile| tile.layer == FieldLayerType::Layer(2));
    let layer3_has_tiles = tiles
        .iter()
        .any(|tile| tile.layer == FieldLayerType::Layer(3));
    let mut next_overlay_state = *overlay;
    let mut received_message = false;

    for _ in messages.read() {
        received_message = true;
        next_overlay_state = match next_overlay_state {
            BackgroundTileIdOverlay::Disabled => BackgroundTileIdOverlay::Layer0,
            BackgroundTileIdOverlay::Layer0 => BackgroundTileIdOverlay::Layer1,
            BackgroundTileIdOverlay::Layer1 => {
                if layer2_has_tiles {
                    BackgroundTileIdOverlay::Layer2
                } else if layer3_has_tiles {
                    BackgroundTileIdOverlay::Layer3
                } else {
                    BackgroundTileIdOverlay::Disabled
                }
            }
            BackgroundTileIdOverlay::Layer2 => {
                if layer3_has_tiles {
                    BackgroundTileIdOverlay::Layer3
                } else {
                    BackgroundTileIdOverlay::Disabled
                }
            }
            BackgroundTileIdOverlay::Layer3 => BackgroundTileIdOverlay::Disabled,
        };
    }

    if received_message {
        *overlay = next_overlay_state;
        for entity in labels.iter() {
            commands.entity(entity).despawn();
        }
    }
}

/// Disables the tile ID overlay and removes its labels when a field load starts.
fn background_tile_id_overlay_disable(
    mut commands: Commands,
    labels: Query<Entity, With<BackgroundTileIdOverlayLabel>>,
    mut overlay: ResMut<BackgroundTileIdOverlay>,
) {
    *overlay = BackgroundTileIdOverlay::Disabled;
    for entity in labels.iter() {
        commands.entity(entity).despawn();
    }
}

/// Creates and updates background tile ID overlay labels.
///
/// Runs during [`FieldPhase::Ready`]. Tile positions are converted from field
/// pixels through the current [`FieldCameraWindow`] into bottom-left-origin UI
/// camera space. The displayed label uses the tile's draw order, which
/// is the same ID printed by background diagnostics.
fn background_tile_id_overlay_sync(
    mut commands: Commands,
    mut ui: LifestreamUi,
    camera_window: Res<FieldCameraWindow>,
    selected_layer: Res<BackgroundTileIdOverlay>,
    tiles: Query<(Entity, &BackgroundTileInfo, &Visibility)>,
    mut labels: Query<
        (
            Entity,
            &BackgroundTileIdOverlayLabel,
            &mut Transform,
            &mut Visibility,
        ),
        Without<BackgroundTileInfo>,
    >,
) {
    let target_layer = match *selected_layer {
        BackgroundTileIdOverlay::Layer0 => FieldLayerType::Background,
        BackgroundTileIdOverlay::Layer1 => FieldLayerType::Layer(1),
        BackgroundTileIdOverlay::Layer2 => FieldLayerType::Layer(2),
        BackgroundTileIdOverlay::Layer3 => FieldLayerType::Layer(3),
        BackgroundTileIdOverlay::Disabled => return,
    };

    for (tile_entity, tile_info, tile_visibility) in tiles.iter() {
        if tile_info.layer != target_layer {
            continue;
        }

        let existing_label = labels.iter_mut().find_map(|label| {
            let (entity, overlay_label, transform, visibility) = label;
            if overlay_label.tile_entity == tile_entity {
                Some((entity, transform, visibility))
            } else {
                None
            }
        });

        let camera_center = camera_window.effective_center();
        let field_window_left = camera_center.x - FIELD_LOGICAL_VIEWPORT_WIDTH / 2.0;
        let field_window_top = camera_center.y - FIELD_RENDER_VIEWPORT_HEIGHT / 2.0;
        let screen_x = tile_info.x - field_window_left;
        let screen_y = tile_info.y - field_window_top;
        let center_x = screen_x + tile_info.width / 2.0;
        // Field render rows map to frame rows one to one; the frame camera uses Y up.
        let overlay_height = tile_info.height;
        let center_y = UI_HEIGHT - (screen_y + tile_info.height / 2.0);
        let visible = if *tile_visibility == Visibility::Hidden {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };

        if let Some((_entity, mut transform, mut visibility)) = existing_label {
            transform.translation.x = center_x;
            transform.translation.y = center_y;
            *visibility = visible;
            continue;
        }

        spawn_tile_id_overlay_label(
            &mut commands,
            &mut ui,
            tile_entity,
            tile_info.draw_order,
            tile_info.width,
            overlay_height,
            BackgroundTileDepthClass::from_tile_info(tile_info),
            Vec3::new(center_x, center_y, UiPlane::CONTENT_Z + TILE_ID_OVERLAY_Z),
            visible,
        );
    }
}

/// Spawns a tile ID label root and its UI children.
fn spawn_tile_id_overlay_label(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    tile_entity: Entity,
    draw_order: usize,
    tile_width: f32,
    overlay_height: f32,
    depth_class: BackgroundTileDepthClass,
    translation: Vec3,
    visibility: Visibility,
) {
    let layer = RenderLayers::layer(UiPlane::Field.id());
    let root = commands
        .spawn((
            FieldSceneEntity::new(),
            BackgroundTileIdOverlayLabel { tile_entity },
            Transform::from_translation(translation),
            visibility,
            layer.clone(),
        ))
        .id();
    let canvas = UiCanvas::new_child(layer, 0.0, root);

    ui.solid_rect_centered(
        commands,
        &canvas,
        UiSizeLowRes::new(tile_width, overlay_height),
        depth_class.material_color(),
        UiPointLowRes::new(0.0, 0.0),
        0.0,
    );

    ui.label(
        commands,
        &canvas,
        &format!("{}", draw_order),
        depth_class.font_color(),
        UiPointLowRes::new(-tile_width / 2.0 + 1.0, -overlay_height / 2.0 + 1.0),
        1.0,
        TILE_ID_LABEL_SCALE,
    );
}
