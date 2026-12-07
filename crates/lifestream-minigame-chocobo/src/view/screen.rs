//! Draws the screen quads of the HUD, the ticket screen and the result screen.
//!
//! The race draws its screen sprites anew every frame. The view does the
//! same: each present step fills a [`ScreenDraws`] list, and [`sync`] copies
//! it into a pool of 2D mesh entities.
//!
//! # Coordinate space
//!
//! Quads use HUD pixels: the 320 by 232 race frame with the origin at the
//! top-left corner. The race frame starts 4 rows below the window top, so a
//! quad at HUD row `y` covers frame row `y + 4`; the Bevy frame has Y up:
//! `frame_y = 240 - (y + 4)`.
//!
//! # Streams
//!
//! A quad selects a screen stream for its texture and its blending:
//!
//! | Stream | Texture | Blending |
//! | --- | --- | --- |
//! | `0..=9` | Class textures of the race class | Opaque; streams `2` and `3` blend 50% in classes B and A |
//! | `10..=13` | `class_z` textures | Opaque |
//! | `14..=17` | `kao` textures `0..=3` | Opaque |
//! | `19` | `kao` minimap of the course | 50% |
//! | `20..=23` | `kao` textures `7..=10` (only when the player rides) | Opaque |
//! | `24` | None | Opaque |
//! | `25` | None | 50% |
//! | `26` | Class texture `3` (classes B and A) | Opaque |
//!
//! 50% streams blend with the vertex alpha, which is `0x80` unless the caller
//! sets it. Opaque streams keep the texture alpha, which hides the
//! transparent texels.
//!
//! # Depth
//!
//! A quad's depth orders it among the other quads. Quads deeper than
//! [`MODEL_DEPTH`] draw on the backdrop camera behind the models; the ticket
//! screen shows a model in front of its panels. The other quads draw on the
//! overlay camera in front of the scene.

use super::scene_entity;
use crate::{assets::ScreenStream, tables::HudSprite};
use lifestream_render::layer::{SceneLayer, UiPlane};
use lifestream_ui::{camera::UI_HEIGHT, color::UiColorMaterial};

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::{NoFrustumCulling, RenderLayers},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    sprite_render::AlphaMode2d,
};

/// Stream ids of the quads that the draw code sets itself.
pub(crate) mod stream {
    /// Bubble texture of the runner numbers.
    pub(crate) const BUBBLES: u8 = 16;
    /// Portrait texture; the palette selects the chocobo color.
    pub(crate) const PORTRAITS: u8 = 17;
    /// Minimap of the course.
    pub(crate) const MINIMAP: u8 = 19;
    /// Stamina gauge frame.
    pub(crate) const GAUGE: u8 = 22;
    /// Stamina gauge frame while the dash lights it.
    pub(crate) const GAUGE_LIT: u8 = 23;
    /// Untextured opaque quads.
    pub(crate) const OPAQUE: u8 = 24;
    /// Untextured quads that blend with their vertex alpha.
    pub(crate) const TRANSLUCENT: u8 = 25;
    /// Opaque variant of class texture `3` in classes B and A.
    pub(crate) const CLASS_OPAQUE_PANEL: u8 = 26;
}

/// Depth of the ticket screen model: camera depth `900` with near plane
/// `100` and far plane `80000` maps to `80000 / 79900 * (1 - 100 / 900)`.
pub(crate) const MODEL_DEPTH: f32 = 0.89;

/// Rows between the window top and the race frame.
const FRAME_TOP: f32 = 4.0;

/// Z range of the quads on a camera.
const Z_RANGE: f32 = 10.0;

/// Z step between quads of equal depth, in draw order.
const Z_ORDER_STEP: f32 = 0.0001;

/// Holds a quad of a screen stream.
#[derive(Debug, Clone)]
pub(crate) struct ScreenQuad {
    /// Screen stream.
    pub stream: u8,
    /// Corners in HUD pixels: top-left, top-right, bottom-left, bottom-right.
    pub corners: [Vec2; 4],
    /// Top-left texture coordinate as fractions of the texture size.
    pub uv: Vec2,
    /// Texture extent as fractions of the texture size.
    pub uv_size: Vec2,
    /// Vertex color: red, green, blue and alpha.
    pub color: [u8; 4],
    /// Depth `0..=1`; smaller values draw in front.
    pub depth: f32,
    /// Texture palette.
    pub palette: usize,
}

/// Collects the quads of a frame in draw order.
#[derive(Default)]
pub(crate) struct ScreenDraws {
    /// Quads in draw order.
    pub quads: Vec<ScreenQuad>,
}

impl ScreenDraws {
    /// Adds an untinted sprite at its table position.
    pub(crate) fn sprite(&mut self, sprite: &HudSprite) {
        self.sprite_at(
            sprite,
            Vec2::new(f32::from(sprite.position[0]), f32::from(sprite.position[1])),
            0,
        );
    }

    /// Adds an untinted sprite at `position` with a texture palette.
    pub(crate) fn sprite_at(&mut self, sprite: &HudSprite, position: Vec2, palette: usize) {
        self.textured(
            sprite.stream,
            position,
            Vec2::new(f32::from(sprite.size[0]), f32::from(sprite.size[1])),
            Vec2::from(sprite.uv),
            Vec2::from(sprite.uv_size),
            sprite.depth,
            palette,
        );
    }

    /// Adds an untinted textured rectangle.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn textured(
        &mut self,
        stream: u8,
        position: Vec2,
        size: Vec2,
        uv: Vec2,
        uv_size: Vec2,
        depth: f32,
        palette: usize,
    ) {
        self.quads.push(ScreenQuad {
            stream,
            corners: rectangle(position, size),
            uv,
            uv_size,
            color: [0xff, 0xff, 0xff, 0x80],
            depth,
            palette,
        });
    }

    /// Adds an untextured rectangle; the vertex alpha is `0x80`.
    pub(crate) fn rectangle(
        &mut self,
        stream: u8,
        position: Vec2,
        size: Vec2,
        color: [u8; 3],
        depth: f32,
    ) {
        self.quads.push(ScreenQuad {
            stream,
            corners: rectangle(position, size),
            uv: Vec2::ZERO,
            uv_size: Vec2::ZERO,
            color: [color[0], color[1], color[2], 0x80],
            depth,
            palette: 0,
        });
    }
}

/// Returns the corners of an axis-aligned rectangle.
fn rectangle(position: Vec2, size: Vec2) -> [Vec2; 4] {
    [
        position,
        position + Vec2::new(size.x, 0.0),
        position + Vec2::new(0.0, size.y),
        position + size,
    ]
}

/// Holds a pooled quad entity.
struct PoolEntry {
    /// Quad entity.
    entity: Entity,
    /// Mesh of the quad.
    mesh: Handle<Mesh>,
    /// Material of the quad.
    material: Handle<UiColorMaterial>,
}

/// Holds the quad entities of the backdrop and the overlay camera.
#[derive(Resource, Default)]
pub(crate) struct ScreenView {
    /// Quads behind the models.
    backdrop: Vec<PoolEntry>,
    /// Quads in front of the scene.
    overlay: Vec<PoolEntry>,
}

/// Selects the camera of a quad.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Plane {
    /// Backdrop camera behind the models.
    Backdrop,
    /// Overlay camera in front of the scene.
    Overlay,
}

/// Returns the render layer of a plane.
fn plane_layer(plane: Plane) -> RenderLayers {
    match plane {
        Plane::Backdrop => RenderLayers::layer(SceneLayer::MinigameBackdrop.id()),
        Plane::Overlay => RenderLayers::layer(UiPlane::Minigame.id()),
    }
}

/// Copies the quads into the pooled entities and hides the unused entities.
pub(crate) fn sync(
    commands: &mut Commands,
    view: &mut ScreenView,
    draws: &ScreenDraws,
    streams: &[ScreenStream],
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<UiColorMaterial>,
    visibilities: &mut Query<(&mut Visibility, &mut Transform), With<ScreenQuadMarker>>,
) {
    for plane in [Plane::Backdrop, Plane::Overlay] {
        let quads: Vec<&ScreenQuad> = draws
            .quads
            .iter()
            .filter(|quad| (quad.depth > MODEL_DEPTH) == (plane == Plane::Backdrop))
            .collect();
        let pool = match plane {
            Plane::Backdrop => &mut view.backdrop,
            Plane::Overlay => &mut view.overlay,
        };
        while pool.len() < quads.len() {
            let mesh = meshes.add(quad_mesh(&[Vec2::ZERO; 4], Vec2::ZERO, Vec2::ZERO));
            let material = materials.add(UiColorMaterial::default());
            let entity = commands
                .spawn((
                    ScreenQuadMarker,
                    // The mesh changes every frame; its spawn bounds do not cover it.
                    NoFrustumCulling,
                    Mesh2d(mesh.clone()),
                    MeshMaterial2d(material.clone()),
                    Transform::default(),
                    Visibility::Hidden,
                    plane_layer(plane),
                    scene_entity(),
                ))
                .id();
            pool.push(PoolEntry {
                entity,
                mesh,
                material,
            });
        }
        for (index, entry) in pool.iter().enumerate() {
            let Ok((mut visibility, mut transform)) = visibilities.get_mut(entry.entity) else {
                continue;
            };
            let Some(quad) = quads.get(index) else {
                *visibility = Visibility::Hidden;
                continue;
            };
            let Some(source) = streams.get(usize::from(quad.stream)) else {
                *visibility = Visibility::Hidden;
                continue;
            };
            *visibility = Visibility::Inherited;
            // Smaller depths draw in front; equal depths keep the draw order.
            transform.translation.z =
                (1.0 - quad.depth.clamp(0.0, 1.0)) * Z_RANGE + index as f32 * Z_ORDER_STEP;
            if let Some(mut mesh) = meshes.get_mut(&entry.mesh) {
                *mesh = quad_mesh(&quad.corners, quad.uv, quad.uv_size);
            }
            if let Some(mut material) = materials.get_mut(&entry.material) {
                let [r, g, b, a] = quad.color;
                let alpha = if source.translucent {
                    f32::from(a) / 255.0
                } else {
                    1.0
                };
                material.color = Color::srgb_u8(r, g, b).with_alpha(alpha);
                material.alpha_mode = AlphaMode2d::Blend;
                material.texture = source
                    .images
                    .get(quad.palette)
                    .or(source.images.first())
                    .cloned();
            }
        }
    }
}

/// Marks a pooled screen quad entity.
#[derive(Component)]
pub(crate) struct ScreenQuadMarker;

/// Builds a quad mesh in frame coordinates.
fn quad_mesh(corners: &[Vec2; 4], uv: Vec2, uv_size: Vec2) -> Mesh {
    let positions: Vec<[f32; 3]> = corners
        .iter()
        .map(|corner| [corner.x, UI_HEIGHT - (corner.y + FRAME_TOP), 0.0])
        .collect();
    let uvs = vec![
        [uv.x, uv.y],
        [uv.x + uv_size.x, uv.y],
        [uv.x, uv.y + uv_size.y],
        [uv.x + uv_size.x, uv.y + uv_size.y],
    ];
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(vec![0, 2, 1, 1, 2, 3]))
}
