//! Draws the bike HUD and the closing fade.
//!
//! The story course shows a frame, a face and an HP bar for each of the five
//! party members. The G-Bike course shows the best score, the score and the
//! start and finish messages. All positions use the 320 by 240 frame with the
//! origin at the top-left corner; HUD textures use twice that resolution.
//!
//! In windows wider than 4:3, the elements at the left and right frame edges
//! keep their distance to the left and right window edges through an
//! [`EdgeAnchor`]. The other elements stay centered.
//!
//! | Member | Position | Frame size | Face size | Edge |
//! | --- | --- | --- | --- | --- |
//! | 0 (Cloud) | `116, 200` | `92 x 24` | `22` | Centered |
//! | 1 | `20, 40` | `84 x 16` | `14` | Left |
//! | 2 | `217, 20` | `84 x 16` | `14` | Right |
//! | 3 | `20, 20` | `84 x 16` | `14` | Left |
//! | 4 | `217, 40` | `84 x 16` | `14` | Right |
//!
//! On the G-Bike course, the best score keeps the left edge and the score
//! keeps the right edge.

use super::scene_entity;
use crate::{assets::BikeAssets, sim::BikeSim};
use lifestream_render::layer::UiPlane;
use lifestream_ui::camera::{EdgeAnchor, UI_HEIGHT, UI_WIDTH};

use bevy::{camera::visibility::RenderLayers, prelude::*};
use lifestream_formats::minigame::bike::{BikeMode, HudMessage};

/// Story HUD texture with the frames and the bars.
const FRAMES: usize = 0;
/// Story HUD texture with the faces.
const FACES: usize = 1;
/// G-Bike texture with the score labels.
const LABELS: usize = 3;
/// G-Bike texture with the score digits.
const SCORE_DIGITS: usize = 4;
/// G-Bike texture with the best score digits.
const BEST_DIGITS: usize = 5;
/// Width of an HP bar at full HP, in frame pixels.
const BAR_WIDTH: i32 = 64;
/// Height of an HP bar, in frame pixels.
const BAR_HEIGHT: f32 = 4.0;
/// Number of score digits.
const DIGITS: usize = 5;

/// Describes the HUD layout of a party member.
struct MemberLayout {
    /// Frame top-left corner in frame pixels.
    frame: Vec2,
    /// HP bar top-left corner in frame pixels.
    bar: Vec2,
    /// Frame size in frame pixels.
    frame_size: Vec2,
    /// Face edge length in frame pixels.
    face: f32,
    /// Face X offset from the frame corner in frame pixels.
    face_x: f32,
    /// Texture U of the frame and of the faces by face state, in texels.
    u: [f32; 4],
    /// Texture V of the frame and of the faces by face state, in texels.
    v: [f32; 4],
    /// Window edge that the member keeps; `None` stays centered.
    edge: Option<EdgeAnchor>,
}

/// Layouts of the five party members.
const MEMBERS: [MemberLayout; 5] = [
    MemberLayout {
        frame: Vec2::new(116.0, 200.0),
        bar: Vec2::new(141.0, 217.0),
        frame_size: Vec2::new(92.0, 24.0),
        face: 22.0,
        face_x: 1.0,
        u: [0.0, 0.0, 44.0, 88.0],
        v: [68.0, 112.0, 112.0, 112.0],
        edge: None,
    },
    MemberLayout {
        frame: Vec2::new(20.0, 40.0),
        bar: Vec2::new(37.0, 49.0),
        frame_size: Vec2::new(84.0, 16.0),
        face: 14.0,
        face_x: 1.0,
        u: [0.0, 0.0, 28.0, 56.0],
        v: [34.0, 0.0, 0.0, 0.0],
        edge: Some(EdgeAnchor::Left),
    },
    MemberLayout {
        frame: Vec2::new(217.0, 20.0),
        bar: Vec2::new(219.0, 29.0),
        frame_size: Vec2::new(84.0, 16.0),
        face: 14.0,
        face_x: 69.0,
        u: [0.0, 0.0, 28.0, 56.0],
        v: [0.0, 28.0, 28.0, 28.0],
        edge: Some(EdgeAnchor::Right),
    },
    MemberLayout {
        frame: Vec2::new(20.0, 20.0),
        bar: Vec2::new(37.0, 29.0),
        frame_size: Vec2::new(84.0, 16.0),
        face: 14.0,
        face_x: 1.0,
        u: [0.0, 0.0, 28.0, 56.0],
        v: [34.0, 56.0, 56.0, 56.0],
        edge: Some(EdgeAnchor::Left),
    },
    MemberLayout {
        frame: Vec2::new(217.0, 40.0),
        bar: Vec2::new(219.0, 49.0),
        frame_size: Vec2::new(84.0, 16.0),
        face: 14.0,
        face_x: 69.0,
        u: [0.0, 0.0, 28.0, 56.0],
        v: [0.0, 84.0, 84.0, 84.0],
        edge: Some(EdgeAnchor::Right),
    },
];

/// Holds the HUD entities.
#[derive(Resource)]
pub(crate) enum HudView {
    /// Story party display.
    Story {
        /// Face, frame and bar entities of each member.
        members: Vec<[Entity; 3]>,
        /// Fade overlay.
        fade: Entity,
    },
    /// G-Bike score display.
    GBike {
        /// Best score digits.
        best: Vec<Entity>,
        /// Score digits.
        score: Vec<Entity>,
        /// Message sprites by message index.
        messages: Vec<Entity>,
        /// Fade overlay.
        fade: Entity,
    },
}

/// Returns a HUD sprite bundle.
///
/// `corner` and `size` are in frame pixels with the origin at the top-left;
/// `uv` is the texel rectangle of the texture.
fn sprite(
    image: Handle<Image>,
    corner: Vec2,
    size: Vec2,
    uv: Rect,
    color: Color,
    z: f32,
) -> impl Bundle {
    (
        Sprite {
            image,
            rect: Some(uv),
            custom_size: Some(size),
            color,
            ..default()
        },
        Transform::from_xyz(
            corner.x + size.x / 2.0,
            UI_HEIGHT - corner.y - size.y / 2.0,
            z,
        ),
        RenderLayers::layer(UiPlane::Minigame.id()),
        scene_entity(),
    )
}

/// Returns a color from 8-bit RGB channels.
fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::srgb_u8(r, g, b)
}

/// Spawns the fade overlay, hidden until the fade starts.
fn spawn_fade(commands: &mut Commands) -> Entity {
    commands
        .spawn((
            Sprite {
                color: Color::BLACK.with_alpha(0.0),
                custom_size: Some(Vec2::new(UI_WIDTH * 8.0, UI_HEIGHT * 8.0)),
                ..default()
            },
            Transform::from_xyz(UI_WIDTH / 2.0, UI_HEIGHT / 2.0, 10.0),
            RenderLayers::layer(UiPlane::Minigame.id()),
            Visibility::Hidden,
            scene_entity(),
        ))
        .id()
}

/// Spawns an [`EdgeAnchor`] parent for HUD sprites.
fn spawn_anchor(commands: &mut Commands, edge: EdgeAnchor) -> Entity {
    commands
        .spawn((
            edge,
            Transform::default(),
            Visibility::default(),
            scene_entity(),
        ))
        .id()
}

/// Spawns the HUD of the selected course.
pub(crate) fn spawn(commands: &mut Commands, assets: &BikeAssets, mode: &BikeMode) -> HudView {
    let image = |index: usize| {
        assets
            .hud
            .get(index)
            .map(|(image, _)| image.clone())
            .unwrap_or_default()
    };
    let fade = spawn_fade(commands);
    let left = spawn_anchor(commands, EdgeAnchor::Left);
    let right = spawn_anchor(commands, EdgeAnchor::Right);
    if *mode == BikeMode::Story {
        let members = MEMBERS
            .iter()
            .map(|layout| {
                let parent = match layout.edge {
                    Some(EdgeAnchor::Left | EdgeAnchor::BottomLeft) => Some(left),
                    // The member layouts use left and right anchors only.
                    Some(EdgeAnchor::Right | EdgeAnchor::BottomRight) => Some(right),
                    None => None,
                };
                let face = commands
                    .spawn(sprite(
                        image(FACES),
                        layout.frame + Vec2::new(layout.face_x, 1.0),
                        Vec2::splat(layout.face),
                        Rect::new(0.0, 0.0, 1.0, 1.0),
                        rgb(0x80, 0x80, 0x80),
                        1.0,
                    ))
                    .id();
                let frame = commands
                    .spawn(sprite(
                        image(FRAMES),
                        layout.frame,
                        layout.frame_size,
                        Rect::from_corners(
                            Vec2::new(layout.u[0], layout.v[0]),
                            Vec2::new(layout.u[0], layout.v[0]) + layout.frame_size * 2.0,
                        ),
                        rgb(0x80, 0x80, 0x80),
                        2.0,
                    ))
                    .id();
                let bar = commands
                    .spawn(sprite(
                        image(FRAMES),
                        layout.bar,
                        Vec2::new(1.0, BAR_HEIGHT),
                        Rect::new(0.0, 118.0, 2.0, 128.0),
                        rgb(0, 0x80, 0),
                        3.0,
                    ))
                    .id();
                if let Some(parent) = parent {
                    for entity in [face, frame, bar] {
                        commands.entity(entity).insert(ChildOf(parent));
                    }
                }
                [face, frame, bar]
            })
            .collect();
        return HudView::Story { members, fade };
    }
    let labels = image(LABELS);
    commands.spawn((
        sprite(
            labels.clone(),
            Vec2::new(18.0, 20.0),
            Vec2::new(108.0, 20.0),
            Rect::new(0.0, 64.0, 216.0, 104.0),
            Color::WHITE,
            2.0,
        ),
        ChildOf(left),
    ));
    commands.spawn((
        sprite(
            labels,
            Vec2::new(200.0, 20.0),
            Vec2::new(109.0, 27.0),
            Rect::new(0.0, 0.0, 218.0, 54.0),
            Color::WHITE,
            2.0,
        ),
        ChildOf(right),
    ));
    let best = (0..DIGITS)
        .map(|digit| {
            commands
                .spawn((
                    sprite(
                        image(BEST_DIGITS),
                        Vec2::new(85.0 + digit as f32 * 8.0, 24.0),
                        Vec2::new(8.0, 16.0),
                        Rect::new(0.0, 0.0, 16.0, 32.0),
                        Color::WHITE,
                        2.0,
                    ),
                    ChildOf(left),
                ))
                .id()
        })
        .collect();
    let score = (0..DIGITS)
        .map(|digit| {
            commands
                .spawn((
                    sprite(
                        image(SCORE_DIGITS),
                        Vec2::new(253.0 + digit as f32 * 10.0, 26.0),
                        Vec2::new(16.0, 16.0),
                        Rect::new(0.0, 0.0, 32.0, 32.0),
                        Color::WHITE,
                        2.0,
                    ),
                    ChildOf(right),
                ))
                .id()
        })
        .collect();
    let messages = (0..3)
        .map(|index| {
            let (handle, size) = assets.hud.get(index).cloned().unwrap_or_default();
            let offset_y = if index == 1 { 28.0 } else { 0.0 };
            let corner =
                Vec2::new(UI_WIDTH, UI_HEIGHT) / 2.0 - size / 4.0 + Vec2::new(0.0, offset_y);
            commands
                .spawn((
                    sprite(
                        handle,
                        corner,
                        size / 2.0,
                        Rect::from_corners(Vec2::ZERO, size),
                        Color::WHITE,
                        4.0,
                    ),
                    Visibility::Hidden,
                ))
                .id()
        })
        .collect();
    HudView::GBike {
        best,
        score,
        messages,
        fade,
    }
}

/// Returns the five decimal digits of a value; negative values give zeros.
fn digits(value: i32) -> [u32; DIGITS] {
    let value = value.max(0) as u32;
    [10_000, 1_000, 100, 10, 1].map(|divisor| value / divisor % 10)
}

/// Updates the HUD from the simulation.
pub(crate) fn sync(
    view: &HudView,
    sim: &BikeSim,
    sprites: &mut Query<(&mut Sprite, &mut Transform, &mut Visibility)>,
) {
    let fade = match view {
        HudView::Story { members, fade } => {
            for (index, entities) in members.iter().enumerate() {
                sync_member(index, entities, sim, sprites);
            }
            fade
        }
        HudView::GBike {
            best,
            score,
            messages,
            fade,
        } => {
            sync_digits(
                best,
                digits(sim.best),
                Vec2::new(16.0, 32.0),
                false,
                sprites,
            );
            sync_digits(score, digits(sim.score), Vec2::splat(32.0), true, sprites);
            let shown = match sim.hud {
                HudMessage::Start => Some(0),
                HudMessage::Go => Some(1),
                HudMessage::Finish => Some(2),
                HudMessage::None => None,
            };
            for (index, entity) in messages.iter().enumerate() {
                if let Ok((_, _, mut visibility)) = sprites.get_mut(*entity) {
                    *visibility = if shown == Some(index) {
                        Visibility::Inherited
                    } else {
                        Visibility::Hidden
                    };
                }
            }
            fade
        }
    };
    if let Ok((mut sprite, _, mut visibility)) = sprites.get_mut(*fade) {
        match sim.fade {
            Some(alpha) => {
                sprite.color = Color::BLACK.with_alpha(f32::from(alpha) / 255.0);
                *visibility = Visibility::Inherited;
            }
            None => *visibility = Visibility::Hidden,
        }
    }
}

/// Updates the face, the frame tint and the HP bar of a party member.
fn sync_member(
    index: usize,
    entities: &[Entity; 3],
    sim: &BikeSim,
    sprites: &mut Query<(&mut Sprite, &mut Transform, &mut Visibility)>,
) {
    let (Some(layout), Some(ratio), Some(flash), Some(face)) = (
        MEMBERS.get(index),
        sim.party.ratios.get(index),
        sim.party.flash.get(index),
        sim.party.face.get(index),
    ) else {
        return;
    };
    let [face_entity, _, bar_entity] = entities;
    let state = usize::from(*face).min(3);
    if let Ok((mut sprite, _, _)) = sprites.get_mut(*face_entity) {
        let corner = Vec2::new(layout.u[state], layout.v[state]);
        sprite.rect = Some(Rect::from_corners(
            corner,
            corner + Vec2::splat(layout.face * 2.0),
        ));
        let gray = if *ratio == 0 { 0x30 } else { 0x80 };
        sprite.color = rgb(gray, gray, gray);
    }
    let width = (i32::from(*ratio) * BAR_WIDTH) / 0xffff - 1;
    if let Ok((mut sprite, mut transform, mut visibility)) = sprites.get_mut(*bar_entity) {
        if width <= 0 {
            *visibility = Visibility::Hidden;
            return;
        }
        *visibility = Visibility::Inherited;
        let size = Vec2::new(width as f32, BAR_HEIGHT);
        sprite.custom_size = Some(size);
        transform.translation.x = layout.bar.x + size.x / 2.0;
        let flash = flash & 0x7f;
        sprite.color = rgb(flash.wrapping_mul(2), 0x80u8.wrapping_sub(flash), 0);
    }
}

/// Shows a five-digit number with a digit strip texture.
///
/// `cell` is the digit size in texels. With `two_rows`, digits 0..=4 lie in
/// the first row and 5..=9 in the second row; otherwise all digits lie in one
/// row.
fn sync_digits(
    entities: &[Entity],
    values: [u32; DIGITS],
    cell: Vec2,
    two_rows: bool,
    sprites: &mut Query<(&mut Sprite, &mut Transform, &mut Visibility)>,
) {
    for (entity, digit) in entities.iter().zip(values) {
        if let Ok((mut sprite, _, _)) = sprites.get_mut(*entity) {
            let digit = digit as f32;
            let corner = if two_rows && digit >= 5.0 {
                Vec2::new((digit - 5.0) * cell.x, cell.y)
            } else {
                Vec2::new(digit * cell.x, 0.0)
            };
            sprite.rect = Some(Rect::from_corners(corner, corner + cell));
        }
    }
}
