//! Draws the credit view: line glyphs, caption, wipe strips and fade.
//!
//! A frame camera on [`UiPlane::Credits`] draws the 320 × 240 logical frame
//! with Y up. [`present`] rebuilds the sprites whenever an update changed the
//! drawn state. Positions come from hi-res pixels of the 640 × 480 screen
//! with Y down, scaled by [`HI_RES_SCALE`].
//!
//! The original clips the scrolling lines to the credit view, rows `62..418`.
//! Lifestream draws them over the whole window instead, so the lines enter at
//! the window's bottom edge and leave at its top edge.
//!
//! | Phase | Sprites |
//! | --- | --- |
//! | Scroll | Glyphs of the lines that cover the window |
//! | Wipe | Caption and the remaining strips |
//! | Fade | Caption and the black overlay |
//! | Movies | None |

use crate::{
    assets::{glyph, CreditsAssets, HI_RES_SCALE},
    sequence::{CreditsRun, Phase, Scroll, Wipe},
};
use lifestream_formats::credits::CreditGlyph;
use lifestream_render::layer::UiPlane;
use lifestream_ui::camera::{frame_camera, UI_HEIGHT};

use bevy::{camera::visibility::RenderLayers, prelude::*};
use lifestream_app::scene::{Scene, SceneCamera};

/// Top of the credit view during the scroll in hi-res pixels; the first drawn
/// line's offset counts from it.
const VIEW_TOP: f32 = 62.0;
/// Lowest line top that is drawn, in hi-res pixels: one frame height below the
/// frame, which covers windows up to twice as tall as 4:3.
const DRAW_BOTTOM: f32 = 960.0;
/// Pen position of the centre control in hi-res pixels: half the view width.
const VIEW_CENTER: f32 = 320.0;
/// Left edge of the first wipe strip in hi-res pixels.
const STRIP_LEFT: f32 = 131.0;
/// Top of the wipe strips in hi-res pixels.
const STRIP_TOP: f32 = 224.0;
/// Wipe strip size in hi-res pixels.
const STRIP_SIZE: Vec2 = Vec2::new(5.0, 32.0);
/// Z of glyphs and caption.
const CONTENT_Z: f32 = 0.0;
/// Z of the wipe strips.
const STRIP_Z: f32 = 1.0;
/// Z of the fade overlay.
const OVERLAY_Z: f32 = 2.0;

/// Marks every entity of the credit view.
#[derive(Component)]
pub(crate) struct CreditsViewEntity;

/// Marks the sprites that [`present`] rebuilds.
#[derive(Component)]
pub(crate) struct CreditsSprite;

/// Spawns the frame camera of the credit view.
pub(crate) fn spawn(commands: &mut Commands) {
    commands.spawn((
        CreditsViewEntity,
        frame_camera(UiPlane::Credits),
        SceneCamera {
            scene: Scene::Credits,
            ready: true,
        },
    ));
}

/// Rebuilds the sprites when the drawn state changed since the last call.
pub(crate) fn present(
    mut commands: Commands,
    run: Option<Res<CreditsRun>>,
    assets: Option<Res<CreditsAssets>>,
    sprites: Query<Entity, With<CreditsSprite>>,
    mut shown: Local<Option<u64>>,
) {
    let Some(run) = run else {
        return;
    };
    if *shown == Some(run.revision) {
        return;
    }
    *shown = Some(run.revision);
    for entity in &sprites {
        commands.entity(entity).despawn();
    }
    let Some(assets) = assets else {
        return;
    };
    let mut builder = Builder {
        commands: &mut commands,
        layer: RenderLayers::layer(UiPlane::Credits.id()),
    };
    match &run.phase {
        Phase::Scroll(scroll) => builder.lines(&assets, scroll),
        Phase::Wipe(wipe) => {
            builder.caption(&assets);
            builder.strips(wipe);
        }
        Phase::Fade(alpha) => {
            builder.caption(&assets);
            builder.rect(
                Rect::new(0.0, 0.0, 640.0, 480.0),
                Color::BLACK.with_alpha(f32::from(*alpha.min(&255)) / 255.0),
                OVERLAY_Z,
            );
        }
        Phase::EndingMovie(_) | Phase::LastMovie(_) | Phase::Done => {}
    }
}

/// Spawns sprites on the credits plane.
struct Builder<'a, 'w, 's> {
    /// Commands of the presenting system.
    commands: &'a mut Commands<'w, 's>,
    /// Render layer of the credits plane.
    layer: RenderLayers,
}

impl Builder<'_, '_, '_> {
    /// Spawns the glyphs of the lines that cover the window.
    ///
    /// Lines before the first drawn line have scrolled above the credit view
    /// and stay visible up to the window top.
    fn lines(&mut self, assets: &CreditsAssets, scroll: &Scroll) {
        let mut first = scroll.line.min(assets.lines.len());
        let mut top = VIEW_TOP + scroll.offset as f32;
        while top > 0.0 {
            let Some(previous) = first
                .checked_sub(1)
                .and_then(|index| assets.lines.get(index))
            else {
                break;
            };
            first -= 1;
            top -= f32::from(previous.advance);
        }
        for line in assets.lines.iter().skip(first) {
            if top >= DRAW_BOTTOM {
                break;
            }
            if let Some(font) = assets.font(line) {
                let mut pen = line.x as f32;
                for step in &line.glyphs {
                    match step {
                        CreditGlyph::Center => pen = VIEW_CENTER,
                        CreditGlyph::Cell(cell) => {
                            let cell = glyph(&line.style, *cell);
                            let min = Vec2::new(pen, top) * HI_RES_SCALE;
                            self.sprite(
                                Sprite {
                                    image: font.clone(),
                                    rect: Some(cell.rect),
                                    custom_size: Some(cell.size),
                                    ..default()
                                },
                                Rect::from_corners(min, min + cell.size),
                                CONTENT_Z,
                            );
                            pen += cell.advance / HI_RES_SCALE;
                        }
                    }
                }
            }
            top += f32::from(line.advance);
        }
    }

    /// Spawns the caption quads of the language.
    fn caption(&mut self, assets: &CreditsAssets) {
        for (screen, texture) in assets.layout.caption.iter().cloned() {
            let screen = Rect::from_corners(screen.min * HI_RES_SCALE, screen.max * HI_RES_SCALE);
            self.sprite(
                Sprite {
                    image: assets.caption.clone(),
                    rect: Some(texture),
                    custom_size: Some(screen.size()),
                    ..default()
                },
                screen,
                CONTENT_Z,
            );
        }
    }

    /// Spawns the wipe strips that are still visible.
    fn strips(&mut self, wipe: &Wipe) {
        for (index, alpha) in wipe.strips.iter().enumerate() {
            if *alpha <= 0 {
                continue;
            }
            let min = Vec2::new(STRIP_LEFT + index as f32 * STRIP_SIZE.x, STRIP_TOP);
            self.rect(
                Rect::from_corners(min, min + STRIP_SIZE),
                Color::BLACK.with_alpha(*alpha.min(&255) as f32 / 255.0),
                STRIP_Z,
            );
        }
    }

    /// Spawns a solid rectangle given in hi-res pixels.
    fn rect(&mut self, rect: Rect, color: Color, z: f32) {
        let rect = Rect::from_corners(rect.min * HI_RES_SCALE, rect.max * HI_RES_SCALE);
        self.sprite(Sprite::from_color(color, rect.size()), rect, z);
    }

    /// Spawns `sprite` over `rect`, given in logical pixels with Y down.
    fn sprite(&mut self, sprite: Sprite, rect: Rect, z: f32) {
        let center = rect.center();
        self.commands.spawn((
            CreditsViewEntity,
            CreditsSprite,
            sprite,
            // The frame camera has Y up with frame row 0 at the top.
            Transform::from_xyz(center.x, UI_HEIGHT - center.y, z),
            self.layer.clone(),
        ));
    }
}
