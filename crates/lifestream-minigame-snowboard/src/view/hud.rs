//! Draws the sky, the snow spray and the HUD.
//!
//! The run draws these as screen quads anew every frame; the view fills two
//! quad lists in draw order and copies them into pools of 2D mesh entities:
//! the backdrop behind the scene (gradient bands and sky tiles) and the
//! overlay in front of it (spray, text, windows, sprites and fades).
//!
//! # Sky
//!
//! The story sky is a ring of 16 tiles of 64 by 128 pixels (320 by 240
//! frame) on eight textures; the yaw scrolls it by `1024` texels per turn
//! and the pitch moves it by a quarter of the pitch angle units. Gradient
//! bands below the horizon line fill the width of the frame. Bands and
//! tiles continue past both frame sides to fill wide windows.
//!
//! # Coordinate space
//!
//! The run places screen quads in pixels of a 640 by 480 frame; the HUD
//! frame uses 320 by 240 pixels with Y up: `frame = (x / 2, 240 - y / 2)`.
//!
//! # Wide windows
//!
//! Windows wider than 4:3 show `margin` extra run pixels at each side of the
//! 640-pixel frame. The race time and the best time move left by the margin
//! and keep their distance to the left window edge; the speed moves right by
//! the margin. Banners, panels, menus and the stamp stay centered. Fills
//! cover the margins.

use super::scene_entity;
use crate::{
    assets::SnowboardAssets,
    data,
    sim::{
        hud::{HudItem, HudTexture},
        layout::HudLayout,
        math::UNITS_PER_RADIAN,
        SnowboardSim,
    },
};
use lifestream_render::layer::{SceneLayer, UiPlane};
use lifestream_ui::{camera::UI_HEIGHT, color::UiColorMaterial};

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::{NoFrustumCulling, RenderLayers},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    sprite_render::AlphaMode2d,
};

/// Z distance between quads in draw order.
const Z_STEP: f32 = 0.001;
/// White vertex color.
const WHITE: [u8; 4] = [0xff; 4];
/// Frame width in pixels of the run.
const FRAME_WIDTH: f32 = 640.0;
/// Frame height in pixels of the run.
const FRAME_HEIGHT: f32 = 480.0;
/// Sky width that the backdrop adds on each side of the frame for wide
/// windows, in run pixels: four sky tiles, a sky texture pair.
const SKY_MARGIN: i32 = 0x100;
/// Pen advance of a space.
const SPACE_ADVANCE: i32 = 0xe;
/// Distance in texels that a glyph samples inside its cell on each side.
///
/// The font cells touch. A multisampled pixel at a quad edge can read texture
/// coordinates outside the quad, and so the next cell, even with nearest
/// filtering. The farthest 4x sample lies `0.375` pixels from the pixel center,
/// which is `0.375` texels at a pixel per texel.
const GLYPH_INSET: f32 = 0.375;
/// Inner window inset: left, top, width and height change.
const WINDOW_INSET: [i32; 4] = [4, 2, -8, -4];
/// Inner window color: black at alpha `0x7f`.
const WINDOW_INNER: [u8; 4] = [0, 0, 0, 0x7f];

/// Holds a screen quad.
struct Quad {
    /// Texture; `None` draws the vertex colors.
    texture: Option<Handle<Image>>,
    /// Corners in 640 by 480 pixels: top-left, top-right, bottom-left,
    /// bottom-right.
    corners: [Vec2; 4],
    /// Texture coordinates per corner.
    uvs: [[f32; 2]; 4],
    /// Vertex colors per corner.
    colors: [[u8; 4]; 4],
    /// Whether the quad adds to the target.
    additive: bool,
}

impl Quad {
    /// Builds a rectangle from left, top, right, bottom with texture
    /// coordinates left, top, right, bottom and a color.
    fn rect(texture: Option<Handle<Image>>, rect: [f32; 4], uv: [f32; 4], color: [u8; 4]) -> Self {
        let [left, top, right, bottom] = rect;
        let [u0, v0, u1, v1] = uv;
        Self {
            texture,
            corners: [
                Vec2::new(left, top),
                Vec2::new(right, top),
                Vec2::new(left, bottom),
                Vec2::new(right, bottom),
            ],
            uvs: [[u0, v0], [u1, v0], [u0, v1], [u1, v1]],
            colors: [color; 4],
            additive: false,
        }
    }
}

/// Returns the bytes of a `0xAARRGGBB` color in red, green, blue, alpha
/// order.
fn argb(color: u32) -> [u8; 4] {
    [
        ((color >> 16) & 0xff) as u8,
        ((color >> 8) & 0xff) as u8,
        (color & 0xff) as u8,
        (color >> 24) as u8,
    ]
}

/// Adds the quads of font text at a pen position.
///
/// A space advances the pen by 14 pixels; other glyphs advance by their
/// width minus 2. Codes `0x28..=0x2b` are marks that center over the
/// previous glyph 6 pixels higher and keep the pen. `layout` selects the font
/// records of the language.
fn text(
    quads: &mut Vec<Quad>,
    font: &Handle<Image>,
    layout: &HudLayout,
    text: &[u8],
    x: i32,
    y: i32,
    color: u32,
) {
    let color = argb(color);
    let mut pen = x;
    let mut previous_width = 0;
    for code in text {
        if *code == 0x20 {
            pen += SPACE_ADVANCE;
            continue;
        }
        let Some(glyph) = layout.glyph(*code) else {
            continue;
        };
        let (left, top) = if (0x28..=0x2b).contains(code) {
            (pen - ((previous_width & 0xff) >> 1) - 4, y - 6)
        } else {
            let place = (pen, y);
            pen = pen - 2 + i32::from(glyph.size[0]);
            place
        };
        previous_width = i32::from(glyph.size[0]);
        let [u, v] = glyph.origin.map(f32::from);
        let [width, height] = glyph.size.map(f32::from);
        quads.push(Quad::rect(
            Some(font.clone()),
            [
                left as f32,
                top as f32,
                left as f32 + width,
                top as f32 + height,
            ],
            [
                (u + GLYPH_INSET) / 256.0,
                (v + GLYPH_INSET) / 256.0,
                (u + width - GLYPH_INSET) / 256.0,
                (v + height - GLYPH_INSET) / 256.0,
            ],
            color,
        ));
    }
}

/// Builds the backdrop quads: the story sky tiles and the gradient bands.
fn backdrop(sim: &SnowboardSim, assets: &SnowboardAssets) -> Vec<Quad> {
    let mut quads = Vec::new();
    if !sim.frame_draw.scene {
        return quads;
    }
    let pitch = (sim.camera.angles[0] * 4096.0 / std::f32::consts::TAU) as i32 as i16;
    let pitch = if pitch > 0x7ff { pitch | !0xfff } else { pitch };
    let yaw = (sim.camera.angles[1] * UNITS_PER_RADIAN) as i32 as i16;
    let horizon = -(i32::from(pitch) >> 2);
    // The bands lie deeper than the tiles; they draw first.
    let bands: &[_] = if sim.run.story {
        &data::STORY_SKY_BANDS
    } else {
        &data::GOLD_SKY_BANDS
    };
    for band in bands {
        let top = ((horizon + 0x20 + i32::from(band.offset)) * 2 + 0xf0) as f32;
        let bottom = top + f32::from(band.height) * 2.0;
        let [r0, g0, b0] = band.top;
        let [r1, g1, b1] = band.bottom;
        quads.push(Quad {
            texture: None,
            corners: [
                Vec2::new(-SKY_MARGIN as f32 * 2.0, top),
                Vec2::new(FRAME_WIDTH + SKY_MARGIN as f32 * 2.0, top),
                Vec2::new(-SKY_MARGIN as f32 * 2.0, bottom),
                Vec2::new(FRAME_WIDTH + SKY_MARGIN as f32 * 2.0, bottom),
            ],
            uvs: [[0.0; 2]; 4],
            colors: [
                [r0, g0, b0, 0xff],
                [r0, g0, b0, 0xff],
                [r1, g1, b1, 0xff],
                [r1, g1, b1, 0xff],
            ],
            additive: false,
        });
    }
    if sim.run.story {
        let scroll = (0x400 - (yaw >> 2)) as u16;
        let wrapped = scroll & 0x3ff;
        let mut half = (wrapped & 0xc0) as u8;
        // The margin starts four tiles earlier: a texture pair back.
        let mut page = (usize::from(wrapped >> 8) + 3) & 3;
        let mut x = -i32::from((scroll & 0x3f) + 0xa0) - SKY_MARGIN;
        loop {
            let texture = page * 2 + usize::from(half >> 7);
            let uv = if half & 0x40 != 0 {
                data::SKY_UVS[1]
            } else {
                data::SKY_UVS[0]
            };
            let left = (x * 2 + 0x140) as f32;
            let top = ((horizon - 0x40) * 2 + 0xf0) as f32;
            if let Some(image) = assets.sky.get(texture) {
                quads.push(Quad {
                    texture: Some(image.clone()),
                    corners: [
                        Vec2::new(left, top),
                        Vec2::new(left + 128.0, top),
                        Vec2::new(left, top + 256.0),
                        Vec2::new(left + 128.0, top + 256.0),
                    ],
                    uvs: [
                        [uv[0], uv[1]],
                        [uv[4], uv[5]],
                        [uv[2], uv[3]],
                        [uv[6], uv[7]],
                    ],
                    colors: [WHITE; 4],
                    additive: false,
                });
            }
            x += 0x40;
            if x > 0x9f + SKY_MARGIN {
                break;
            }
            half = half.wrapping_add(0x40);
            if half == 0 {
                page = (page + 1) & 3;
            }
        }
    }
    quads
}

/// Builds the overlay quads: the spray and the HUD items.
///
/// `margin` is the number of run pixels that the window shows at each side
/// of the frame; zero or positive.
fn overlay(sim: &SnowboardSim, assets: &SnowboardAssets, margin: f32) -> Vec<Quad> {
    let mut quads = Vec::new();
    if let Some(spray) = &sim.frame_draw.spray {
        let [x, y] = spray.center;
        let [hw, hh] = spray.half_size;
        let uv = data::SPRAY_FRAMES[spray.frame & 3];
        quads.push(Quad {
            texture: Some(assets.smoke.clone()),
            corners: [
                Vec2::new(x - hw, y - hh),
                Vec2::new(x + hw, y - hh),
                Vec2::new(x - hw, y + hh),
                Vec2::new(x + hw, y + hh),
            ],
            uvs: [
                [uv[0], uv[1]],
                [uv[4], uv[5]],
                [uv[2], uv[3]],
                [uv[6], uv[7]],
            ],
            colors: [[spray.gray, spray.gray, spray.gray, 0xff]; 4],
            additive: true,
        });
    }
    let (left, right) = sim.race_items();
    // The pen X is an integer; the margin rounds to whole run pixels.
    let shift = margin.round() as i32;
    let race = left
        .into_iter()
        .map(|item| (item, -shift))
        .chain(right.into_iter().map(|item| (item, shift)));
    let items = race.chain(sim.hud_items().into_iter().map(|item| (item, 0)));
    for (item, shift) in items {
        match item {
            HudItem::Text {
                text: codes,
                x,
                y,
                color,
            } => text(
                &mut quads,
                &assets.font,
                sim.layout,
                &codes,
                x + shift,
                y,
                color,
            ),
            HudItem::Window { rect } => {
                let [x, y, w, h] = rect;
                quads.push(Quad::rect(
                    Some(assets.window.clone()),
                    [x as f32, y as f32, (x + w) as f32, (y + h) as f32],
                    [0.0, 0.0, 1.0, 1.0],
                    WHITE,
                ));
                let [x, y, w, h] = [
                    x + WINDOW_INSET[0],
                    y + WINDOW_INSET[1],
                    w + WINDOW_INSET[2],
                    h + WINDOW_INSET[3],
                ];
                quads.push(Quad::rect(
                    None,
                    [x as f32, y as f32, (x + w) as f32, (y + h) as f32],
                    [0.0; 4],
                    WINDOW_INNER,
                ));
            }
            HudItem::Sprite {
                texture,
                rect,
                uv,
                color,
            } => {
                let image = match texture {
                    HudTexture::Time1 => &assets.banners[0],
                    HudTexture::Time2 => &assets.banners[1],
                    HudTexture::Stamp0 => &assets.stamps[0],
                    HudTexture::Stamp1 => &assets.stamps[1],
                };
                quads.push(Quad::rect(
                    Some(image.clone()),
                    rect.map(|value| value as f32),
                    uv,
                    argb(color),
                ));
            }
            HudItem::Fill(color) => quads.push(Quad::rect(
                None,
                [-margin, 0.0, FRAME_WIDTH + margin, FRAME_HEIGHT],
                [0.0; 4],
                argb(color),
            )),
        }
    }
    quads
}

/// Holds a pooled quad entity, its mesh and its material.
type PoolEntry = (Entity, Handle<Mesh>, Handle<UiColorMaterial>);

/// Holds the pooled quad entities of the backdrop and the overlay.
#[derive(Resource, Default)]
pub(crate) struct HudView {
    /// Backdrop quads.
    backdrop: Vec<PoolEntry>,
    /// Overlay quads.
    overlay: Vec<PoolEntry>,
}

/// Marks a pooled screen quad.
#[derive(Component)]
pub(crate) struct HudQuad;

/// Copies the quads of the last tick into the pooled entities.
///
/// `margin` is the number of run pixels that the window shows at each side
/// of the frame.
#[allow(clippy::too_many_arguments)]
pub(crate) fn sync(
    commands: &mut Commands,
    view: &mut HudView,
    sim: &SnowboardSim,
    assets: &SnowboardAssets,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<UiColorMaterial>,
    entities: &mut Query<(&mut Visibility, &mut Transform), With<HudQuad>>,
    margin: f32,
) {
    let planes = [
        (
            &mut view.backdrop,
            backdrop(sim, assets),
            RenderLayers::layer(SceneLayer::MinigameBackdrop.id()),
        ),
        (
            &mut view.overlay,
            overlay(sim, assets, margin),
            RenderLayers::layer(UiPlane::Minigame.id()),
        ),
    ];
    for (pool, quads, layer) in planes {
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
                    layer.clone(),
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
                material.additive = quad.additive;
                material.alpha_mode = AlphaMode2d::Blend;
            }
        }
    }
}

/// Builds the mesh of a quad in frame coordinates; `None` builds an empty quad.
fn quad_mesh(quad: Option<&Quad>) -> Mesh {
    let (positions, uvs, colors) = match quad {
        Some(quad) => (
            quad.corners
                .map(|corner| [corner.x / 2.0, UI_HEIGHT - corner.y / 2.0, 0.0])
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
