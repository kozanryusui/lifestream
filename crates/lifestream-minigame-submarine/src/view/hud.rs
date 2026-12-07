//! Draws the HUD sprites, the hull bar, the target markers and the red
//! screen fade.
//!
//! The run draws these as screen quads anew every frame; the view fills a
//! quad list in submission order and copies it into a pool of 2D mesh
//! entities on the minigame UI plane.
//!
//! | Order | Content |
//! | --- | --- |
//! | 1 | Hull bar, half-alpha additive |
//! | 2 | Additive HUD and text sprites |
//! | 3 | Target markers |
//! | 4 | Red screen fade |
//! | 5 | Opaque HUD and text sprites |
//!
//! # Coordinate space
//!
//! Sprite records place sprites in pixels of the 640 by 480 frame relative to
//! `(320, 270)`; the 320 by 240 HUD frame halves them: `x = rx / 2 + 160`,
//! `y = ry / 2 + 135`, Y pointing down, then `frame_y = 240 - y` with Y up.
//! Sprite sizes are 320 by 240 frame pixels.
//!
//! # Wide windows
//!
//! Windows wider than 4:3 show `margin` extra frame pixels at each side of
//! the 320-pixel frame. Sprites move by the margin toward their [`HudEdge`].
//! The hull bar and the target markers stay centered; the red fade covers the
//! margins.

use super::scene_entity;
use crate::{
    assets::SubmarineAssets,
    sim::{hud::HudEdge, SubmarineSim},
    tables::{HudSprite, SpriteSheet},
};
use lifestream_render::layer::UiPlane;
use lifestream_ui::{camera::UI_HEIGHT, color::UiColorMaterial};

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::{NoFrustumCulling, RenderLayers},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    sprite_render::AlphaMode2d,
};

/// Z distance between quads in submission order.
const Z_STEP: f32 = 0.001;
/// HUD frame center: `(320, 270) / 2`.
const CENTER: [f32; 2] = [160.0, 135.0];
/// Red fade color `0x7f7f0000`.
const FADE: u32 = 0x7f7f_0000;
/// Marker line thickness in HUD frame pixels.
const LINE: f32 = 0.5;

/// Names how a quad composes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Blend {
    /// Adds the color, which carries the alpha factor.
    Add,
    /// Blends by the vertex alpha.
    Alpha,
    /// Draws texels above half alpha.
    Cutout,
}

/// Holds a screen quad.
struct Quad {
    /// Texture; `None` draws the vertex colors.
    texture: Option<Handle<Image>>,
    /// Corners in HUD frame pixels with Y down: top-left, top-right,
    /// bottom-left, bottom-right.
    corners: [Vec2; 4],
    /// Texture coordinates per corner.
    uvs: [[f32; 2]; 4],
    /// Vertex colors per corner, red, green, blue, alpha.
    colors: [[u8; 4]; 4],
    /// Composition.
    blend: Blend,
}

/// Returns the bytes of a `0xAARRGGBB` color in red, green, blue, alpha order.
fn argb(color: u32) -> [u8; 4] {
    [
        ((color >> 16) & 0xff) as u8,
        ((color >> 8) & 0xff) as u8,
        (color & 0xff) as u8,
        (color >> 24) as u8,
    ]
}

/// Returns an additive color: the color scaled by its alpha, full alpha.
fn premultiplied(color: [u8; 4]) -> [u8; 4] {
    let scale = |channel: u8| ((u32::from(channel) * u32::from(color[3])) / 0xff) as u8;
    [scale(color[0]), scale(color[1]), scale(color[2]), 0xff]
}

/// Returns the quad of a sprite record moved by `shift` frame pixels to the
/// right, `None` for an empty sprite.
fn sprite_quad(sprite: &HudSprite, shift: f32, assets: &SubmarineAssets) -> Option<Quad> {
    let [width, height] = sprite.size.map(f32::from);
    if width <= 0.0 || height <= 0.0 {
        return None;
    }
    let sheets = match sprite.sheet {
        SpriteSheet::Hud | SpriteSheet::HudOpaque | SpriteSheet::HudLate => &assets.hud,
        SpriteSheet::Text | SpriteSheet::TextOpaque => &assets.text,
    };
    let texture = sheets
        .get(usize::try_from(sprite.palette).unwrap_or(0))
        .or_else(|| sheets.first())
        .cloned();
    let blend = match sprite.sheet {
        SpriteSheet::HudOpaque | SpriteSheet::TextOpaque => Blend::Cutout,
        _ => Blend::Add,
    };
    // Record positions halve with an arithmetic shift.
    let left = f32::from(sprite.position[0] >> 1) + CENTER[0] + shift;
    let top = f32::from(sprite.position[1] >> 1) + CENTER[1];
    let [u, v] = sprite.uv.map(|value| f32::from(value) / 256.0);
    let [du, dv] = [width / 256.0, height / 256.0];
    let colors = sprite.colors.map(|color| {
        let color = argb(color);
        if blend == Blend::Add {
            premultiplied(color)
        } else {
            [color[0], color[1], color[2], 0xff]
        }
    });
    Some(Quad {
        texture,
        corners: [
            Vec2::new(left, top),
            Vec2::new(left + width, top),
            Vec2::new(left, top + height),
            Vec2::new(left + width, top + height),
        ],
        uvs: [[u, v], [u + du, v], [u, v + dv], [u + du, v + dv]],
        // Record corners: top-left, bottom-left, top-right, bottom-right.
        colors: [colors[0], colors[2], colors[1], colors[3]],
        blend,
    })
}

/// Adds an untextured rectangle with corner colors top-left, bottom-left,
/// top-right and bottom-right.
fn rect(quads: &mut Vec<Quad>, corners: [f32; 4], colors: [[u8; 4]; 4], blend: Blend) {
    let [left, top, right, bottom] = corners;
    quads.push(Quad {
        texture: None,
        corners: [
            Vec2::new(left, top),
            Vec2::new(right, top),
            Vec2::new(left, bottom),
            Vec2::new(right, bottom),
        ],
        uvs: [[0.0; 2]; 4],
        colors: [colors[0], colors[2], colors[1], colors[3]],
        blend,
    });
}

/// Builds the quads of the tick in submission order.
///
/// `margin` is the number of frame pixels that the window shows at each
/// side of the frame; zero or positive.
fn quads(
    sim: &SubmarineSim,
    assets: &SubmarineAssets,
    markers: &[([f32; 2], f32, u32)],
    margin: f32,
) -> Vec<Quad> {
    let mut list = Vec::new();
    let (position, size, colors, _) = &sim.hud.bar;
    // The bar halves its position and size and draws `(size / 2 + 1) * 2` pixels.
    let left = (position[0] >> 1) as f32 + CENTER[0];
    let top = (position[1] >> 1) as f32 + CENTER[1];
    let width = (((size[0] >> 1) + 1) * 2) as f32;
    let height = (((size[1] >> 1) + 1) * 2) as f32;
    rect(
        &mut list,
        [left, top, left + width, top + height],
        colors.map(|color| premultiplied(argb(color))),
        Blend::Add,
    );
    let sprites = sim.hud_sprites();
    let quad = |(edge, sprite): &(HudEdge, HudSprite)| {
        let shift = match edge {
            HudEdge::Left => -margin,
            HudEdge::Right => margin,
            HudEdge::Center => 0.0,
        };
        sprite_quad(sprite, shift, assets)
    };
    let additive = |sheet: &SpriteSheet| {
        matches!(
            sheet,
            SpriteSheet::Hud | SpriteSheet::HudLate | SpriteSheet::Text
        )
    };
    for sheet in [SpriteSheet::Hud, SpriteSheet::HudLate, SpriteSheet::Text] {
        for entry in sprites.iter().filter(|(_, sprite)| sprite.sheet == sheet) {
            list.extend(quad(entry));
        }
    }
    for (center, half, color) in markers {
        let color = [argb(*color); 4];
        let [x, y] = *center;
        let half = half / 2.0;
        for edge in [
            [x - half, y - half, x + half, y - half + LINE],
            [x + half - LINE, y - half, x + half, y + half],
            [x - half, y + half - LINE, x + half, y + half],
            [x - half, y - half, x - half + LINE, y + half],
        ] {
            rect(&mut list, edge, color, Blend::Alpha);
        }
    }
    if sim.hud.overlay & 0x100 != 0 {
        rect(
            &mut list,
            [-margin, 0.0, 320.0 + margin, 240.0],
            [argb(FADE); 4],
            Blend::Alpha,
        );
    }
    for entry in sprites
        .iter()
        .filter(|(_, sprite)| !additive(&sprite.sheet))
    {
        list.extend(quad(entry));
    }
    list
}

/// Holds a pooled quad entity, its mesh and its material.
type PoolEntry = (Entity, Handle<Mesh>, Handle<UiColorMaterial>);

/// Holds the pooled quad entities.
#[derive(Resource, Default)]
pub(crate) struct HudView {
    /// Quads.
    pool: Vec<PoolEntry>,
}

/// Marks a pooled screen quad.
#[derive(Component)]
pub(crate) struct HudQuad;

/// Copies the quads of the last tick into the pooled entities.
///
/// `markers` holds the target markers: center in HUD frame pixels, half
/// side in 640 by 480 frame pixels and color `0xAARRGGBB`. `margin` is the
/// number of frame pixels that the window shows at each side of the frame.
#[allow(clippy::too_many_arguments)]
pub(crate) fn sync(
    commands: &mut Commands,
    view: &mut HudView,
    sim: &SubmarineSim,
    assets: &SubmarineAssets,
    markers: &[([f32; 2], f32, u32)],
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<UiColorMaterial>,
    entities: &mut Query<(&mut Visibility, &mut Transform), With<HudQuad>>,
    margin: f32,
) {
    let quads = quads(sim, assets, markers, margin);
    let pool = &mut view.pool;
    while pool.len() < quads.len() {
        let mesh = meshes.add(quad_mesh(None));
        let material = materials.add(UiColorMaterial::default());
        let entity = commands
            .spawn((
                HudQuad,
                // The mesh changes every tick; its spawn bounds do not cover it.
                NoFrustumCulling,
                Mesh2d(mesh.clone()),
                MeshMaterial2d(material.clone()),
                Transform::default(),
                Visibility::Hidden,
                RenderLayers::layer(UiPlane::Minigame.id()),
                scene_entity(),
            ))
            .id();
        pool.push((entity, mesh, material));
    }
    for (index, (entity, mesh, material)) in pool.iter().enumerate() {
        let Ok((mut visibility, mut transform)) = entities.get_mut(*entity) else {
            continue;
        };
        let Some(quad) = quads.get(index) else {
            *visibility = Visibility::Hidden;
            continue;
        };
        *visibility = Visibility::Inherited;
        transform.translation.z = index as f32 * Z_STEP;
        if let Some(mut mesh) = meshes.get_mut(mesh) {
            *mesh = quad_mesh(Some(quad));
        }
        if let Some(mut material) = materials.get_mut(material) {
            material.texture = quad.texture.clone();
            material.additive = quad.blend == Blend::Add;
            material.alpha_mode = match quad.blend {
                Blend::Cutout => AlphaMode2d::Mask(0.5),
                _ => AlphaMode2d::Blend,
            };
        }
    }
}

/// Builds the mesh of a quad in frame coordinates; `None` builds an empty quad.
fn quad_mesh(quad: Option<&Quad>) -> Mesh {
    let (positions, uvs, colors) = match quad {
        Some(quad) => (
            quad.corners
                .map(|corner| [corner.x, UI_HEIGHT - corner.y, 0.0])
                .to_vec(),
            quad.uvs.to_vec(),
            quad.colors
                .map(|[r, g, b, a]| Color::srgba_u8(r, g, b, a).to_linear().to_f32_array())
                .to_vec(),
        ),
        None => (vec![[0.0; 3]; 4], vec![[0.0; 2]; 4], vec![[1.0; 4]; 4]),
    };
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(vec![0, 2, 1, 1, 2, 3]))
}
