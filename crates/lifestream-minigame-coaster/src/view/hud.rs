//! Draws the HUD of the ride: beams, sight, power bar, score, pause, score
//! popup points and fade.
//!
//! The ride draws its HUD anew every tick; the view fills a quad list in
//! draw order and copies it into a pool of 2D mesh entities.
//!
//! | Element | Texture | Area in 320 by 240 pixels |
//! | --- | --- | --- |
//! | Beams | `beam1..3`, additive | From each muzzle to the cursor, `power / 16` pixels to each side at the muzzle |
//! | Sight | `sight` | 32 by 32 around the cursor |
//! | Power bar | None | `x 20..28`, rows `220 - power..220` |
//! | Power frame | `waku2` | `x 18..30`, rows `86..226` |
//! | Score box | `co1` | `x 200..311` (`326` from score `9999`), rows `192..223` |
//! | Score label | `score`, U `0..0.184` | `x 204..243`, rows `200..232` |
//! | Score | `score` digits | 15 by 29 digits from `x 236`, row `200` |
//! | Popup points | `score` digits | From `x 220`, row `160` |
//! | Pause | `co1`, `pause` | `x 200..311`, rows `192..224` |
//! | Fade | None | Black, alpha from the start and end actors |
//!
//! Screen positions of the ride use 640 by 480 pixels; the HUD halves them.
//! The Bevy frame has Y up: `frame_y = 240 - y`.
//!
//! # Wide windows
//!
//! Windows wider than 4:3 show `margin` extra pixels at each side of the
//! 320-pixel frame. The power bar and its frame move left by the margin and
//! keep their distance to the left window edge. The score box, the score, the
//! popup points and the pause label move right by the margin. The beams and
//! the sight stay with the scene. The fade covers the margins.

use super::scene_entity;
use crate::{assets::CoasterAssets, sim::CoasterSim};
use lifestream_render::layer::UiPlane;
use lifestream_ui::{camera::UI_HEIGHT, color::UiColorMaterial};

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::{NoFrustumCulling, RenderLayers},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    sprite_render::AlphaMode2d,
};

/// Sight half size in 320 by 240 pixels.
const SIGHT_HALF: f32 = 16.0;
/// Power bar columns.
const POWER_X: (f32, f32) = (20.0, 28.0);
/// Bottom row of the power bar.
const POWER_BOTTOM: f32 = 220.0;
/// Power bar color at the bottom.
const POWER_BOTTOM_COLOR: [u8; 4] = [0x80, 0, 0, 0xff];
/// Power frame area: left, top, right, bottom.
const FRAME_AREA: [f32; 4] = [18.0, 86.0, 30.0, 226.0];
/// Score box area: left, top, right, bottom.
const BOX_AREA: [f32; 4] = [200.0, 192.0, 311.0, 223.0];
/// Score box right edge from score `9999`.
const BOX_WIDE_RIGHT: f32 = 326.0;
/// Score above which the box widens: `0x270e`.
const BOX_WIDE_SCORE: i32 = 9998;
/// Score label area: left, top, right, bottom.
const LABEL_AREA: [f32; 4] = [204.0, 200.0, 243.0, 232.0];
/// Score label texture width: `0x3e3cbcbd`.
const LABEL_U: f32 = 0.184_313_73;
/// Pause label area: left, top, right, bottom.
const PAUSE_AREA: [f32; 4] = [200.0, 192.0, 311.0, 224.0];
/// Score digits position.
const SCORE_POSITION: Vec2 = Vec2::new(236.0, 200.0);
/// Popup points position.
const POPUP_POSITION: Vec2 = Vec2::new(220.0, 160.0);
const DIGIT_SIZE: Vec2 = Vec2::new(15.0, 29.0);
/// Distance between digits.
const DIGIT_PITCH: f32 = 13.0;
/// Texture U of digit `0` in texels; the digits follow every 16 texels.
const DIGIT_TEXEL: f32 = 48.0;
/// Digit texture width in texels.
const DIGIT_TEXTURE_WIDTH: f32 = 256.0;
/// Z distance between quads in draw order.
const Z_STEP: f32 = 0.001;
/// White vertex color.
const WHITE: [u8; 4] = [0xff; 4];

/// Holds a HUD quad.
struct Quad {
    /// Texture; `None` draws the vertex colors.
    texture: Option<Handle<Image>>,
    /// Corners in 320 by 240 pixels, top-left, top-right, bottom-left, bottom-right.
    corners: [Vec2; 4],
    /// Texture coordinates per corner.
    uvs: [[f32; 2]; 4],
    /// Vertex colors per corner.
    colors: [[u8; 4]; 4],
    /// Whether the quad adds to the target.
    additive: bool,
}

impl Quad {
    /// Builds a textured rectangle from an area (left, top, right, bottom)
    /// and a texture area (left, top, right, bottom).
    fn textured(texture: &Handle<Image>, area: [f32; 4], uv: [f32; 4]) -> Self {
        let [left, top, right, bottom] = area;
        let [u0, v0, u1, v1] = uv;
        Self {
            texture: Some(texture.clone()),
            corners: [
                Vec2::new(left, top),
                Vec2::new(right, top),
                Vec2::new(left, bottom),
                Vec2::new(right, bottom),
            ],
            uvs: [[u0, v0], [u1, v0], [u0, v1], [u1, v1]],
            colors: [WHITE; 4],
            additive: false,
        }
    }
}

/// Holds the pooled HUD entities.
#[derive(Resource, Default)]
pub(crate) struct HudView {
    /// Entity, mesh and material per pooled quad.
    pool: Vec<(Entity, Handle<Mesh>, Handle<UiColorMaterial>)>,
}

/// Marks a pooled HUD quad.
#[derive(Component)]
pub(crate) struct HudQuad;

/// Builds the HUD quads of the last tick in draw order.
///
/// `margin` is the number of pixels that the window shows at each side of
/// the frame; zero or positive.
fn quads(sim: &CoasterSim, assets: &CoasterAssets, margin: f32) -> Vec<Quad> {
    let mut quads = Vec::new();
    if !sim.drawing {
        return quads;
    }
    let cursor = Vec2::new(sim.cursor.0 as f32, sim.cursor.1 as f32);
    // Moves an area (left, top, right, bottom) horizontally.
    let shift = |[left, top, right, bottom]: [f32; 4], x: f32| [left + x, top, right + x, bottom];
    let mut box_area = BOX_AREA;
    if BOX_WIDE_SCORE < sim.score {
        box_area[2] = BOX_WIDE_RIGHT;
    }
    let box_area = shift(box_area, margin);
    let power_x = (POWER_X.0 - margin, POWER_X.1 - margin);
    if sim.paused {
        quads.push(Quad::textured(
            &assets.score_box,
            box_area,
            [0.0, 0.0, 1.0, 1.0],
        ));
        quads.push(Quad::textured(
            &assets.pause,
            shift(PAUSE_AREA, margin),
            [0.0, 0.0, 1.0, 1.0],
        ));
    } else {
        if let Some(beam) = &sim.beam_draw {
            let texture = assets
                .beams
                .get(usize::from(beam.texture))
                .unwrap_or(&assets.sight);
            // The beam reaches `power >> 3` screen pixels to each side.
            let half = (beam.power >> 3) as f32 / 2.0;
            for (x, y) in beam.muzzles {
                let muzzle = Vec2::new(x as f32, y as f32) / 2.0;
                quads.push(Quad {
                    texture: Some(texture.clone()),
                    corners: [
                        muzzle + Vec2::new(half, 0.0),
                        cursor,
                        muzzle - Vec2::new(half, 0.0),
                        cursor,
                    ],
                    uvs: [[0.0, 0.0], [0.0, 1.0], [1.0, 0.0], [1.0, 1.0]],
                    colors: [WHITE; 4],
                    additive: true,
                });
            }
        }
        quads.push(Quad::textured(
            &assets.sight,
            [
                cursor.x - SIGHT_HALF,
                cursor.y - SIGHT_HALF,
                cursor.x + SIGHT_HALF,
                cursor.y + SIGHT_HALF,
            ],
            [0.0, 0.0, 1.0, 1.0],
        ));
        let power = sim.power;
        let top = POWER_BOTTOM - power as f32;
        let top_color = [(0x80 - power).clamp(0, 0xff) as u8, power as u8, 0, 0xff];
        quads.push(Quad {
            texture: None,
            corners: [
                Vec2::new(power_x.0, top),
                Vec2::new(power_x.1, top),
                Vec2::new(power_x.0, POWER_BOTTOM),
                Vec2::new(power_x.1, POWER_BOTTOM),
            ],
            uvs: [[0.0; 2]; 4],
            colors: [top_color, top_color, POWER_BOTTOM_COLOR, POWER_BOTTOM_COLOR],
            additive: false,
        });
        quads.push(Quad::textured(
            &assets.frame,
            shift(FRAME_AREA, -margin),
            [0.0, 0.0, 1.0, 1.0],
        ));
        quads.push(Quad::textured(
            &assets.score_box,
            box_area,
            [0.0, 0.0, 1.0, 1.0],
        ));
        // The popup points share the score texture stream, which draws after
        // the score box.
        if let Some(popup) = &sim.popup_draw {
            digits(
                &mut quads,
                assets,
                popup.points,
                POPUP_POSITION + Vec2::new(margin, 0.0),
            );
        }
        quads.push(Quad::textured(
            &assets.score,
            shift(LABEL_AREA, margin),
            [0.0, 0.0, LABEL_U, 1.0],
        ));
        digits(
            &mut quads,
            assets,
            sim.score,
            SCORE_POSITION + Vec2::new(margin, 0.0),
        );
    }
    if let Some(alpha) = sim.fade {
        quads.push(Quad {
            texture: None,
            corners: [
                Vec2::new(-margin, 0.0),
                Vec2::new(320.0 + margin, 0.0),
                Vec2::new(-margin, 240.0),
                Vec2::new(320.0 + margin, 240.0),
            ],
            uvs: [[0.0; 2]; 4],
            colors: [[0, 0, 0, alpha]; 4],
            additive: false,
        });
    }
    quads
}

/// Adds the digits of a value: four digits, five from `10000`, without
/// leading zeros; `0` shows a single digit.
fn digits(quads: &mut Vec<Quad>, assets: &CoasterAssets, value: i32, position: Vec2) {
    let (count, mut unit) = if 9999 < value { (5, 10000) } else { (4, 1000) };
    let mut rest = value + 1;
    let mut leading = true;
    for index in 0..count {
        let mut digit = 0;
        while unit < rest {
            rest -= unit;
            digit += 1;
        }
        if digit != 0 || (value == 0 && unit == 1) {
            leading = false;
        }
        if !leading {
            let x = position.x + index as f32 * DIGIT_PITCH;
            let u0 = (digit as f32 * 16.0 + DIGIT_TEXEL) / DIGIT_TEXTURE_WIDTH;
            let u1 = (digit as f32 * 16.0 + DIGIT_TEXEL + 16.0) / DIGIT_TEXTURE_WIDTH;
            quads.push(Quad::textured(
                &assets.score,
                [x, position.y, x + DIGIT_SIZE.x, position.y + DIGIT_SIZE.y],
                [u0, 0.0, u1, 1.0],
            ));
        }
        unit /= 10;
    }
}

/// Copies the HUD quads of the last tick into the pooled entities.
///
/// `margin` is the number of pixels that the window shows at each side of
/// the frame.
#[allow(clippy::too_many_arguments)]
pub(crate) fn sync(
    commands: &mut Commands,
    view: &mut HudView,
    sim: &CoasterSim,
    assets: &CoasterAssets,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<UiColorMaterial>,
    entities: &mut Query<(&mut Visibility, &mut Transform), With<HudQuad>>,
    margin: f32,
) {
    let quads = quads(sim, assets, margin);
    // New pool entities start with their quad, because the spawn applies after
    // this pass; the first frame of the ride then already shows the black fade.
    while let Some(quad) = quads.get(view.pool.len()) {
        let index = view.pool.len();
        let mesh = meshes.add(quad_mesh(Some(quad)));
        let material = materials.add(UiColorMaterial {
            texture: quad.texture.clone(),
            additive: quad.additive,
            alpha_mode: AlphaMode2d::Blend,
            ..default()
        });
        let entity = commands
            .spawn((
                HudQuad,
                // The mesh changes every tick; its spawn bounds do not cover it.
                NoFrustumCulling,
                Mesh2d(mesh.clone()),
                MeshMaterial2d(material.clone()),
                Transform::from_xyz(0.0, 0.0, index as f32 * Z_STEP),
                Visibility::Inherited,
                RenderLayers::layer(UiPlane::Minigame.id()),
                scene_entity(),
            ))
            .id();
        view.pool.push((entity, mesh, material));
    }
    for (index, (entity, mesh, material)) in view.pool.iter().enumerate() {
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
