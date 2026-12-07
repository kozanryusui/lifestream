//! Opens the battle screen with two black bands that part from its center.
//!
//! Arena spawning creates the [`EntryWipe`] under the scene root. The fixed clock
//! advances its step at 15 Hz; rendering redraws the bands each frame as children
//! of the wipe entity. The entity despawns after its last step. The party panel
//! opens separately and draws over the bands (see [`crate::menu::hud::panel`]).
//!
//! # Native layout
//!
//! The original draws the bands over its 320 by 166 (`0xa6`) scene viewport.
//! Values are logical pixels with `H = 166`:
//!
//! | Band | Rows at step `s` | Alpha |
//! | --- | --- | --- |
//! | Upper solid | `-4s .. 50 - 4s` | 255 |
//! | Upper edge | `50 - 4s .. 83 - 4s` | 255 to 0 |
//! | Lower edge | `83 + 4s .. 116 + 4s`, clipped at `H` | 0 to 255 over its drawn height |
//! | Lower solid | `116 + 4s .. H` | 255 |
//!
//! # Window fit
//!
//! The original leaves the rows below its scene viewport black. Lifestream
//! renders the scene into the whole window, so the bands cover the whole visible
//! area instead: `H` is the visible height in frame rows (240 at 4:3 and wider),
//! every row value in the table scales by `H / 166`, and the bands span the window
//! width. The gap therefore opens at the center of the window and both bands
//! leave the window at the last step, as they leave the viewport in the
//! original. See [`crate::camera::frame`] for the frame placement.

use crate::{camera::frame::BattleUiCamera, turn::clock::TimerHolds};
use lifestream_app::scene::{Scene, SceneCamera};
use lifestream_render::layer::UiPlane;
use lifestream_ui::{
    camera::{GameArea, UiFrame, UI_HEIGHT, UI_WIDTH},
    canvas::UiCanvas,
    gradient::{UiGradientBlendMode, UiGradientCorners, UiGradientRect},
    LifestreamUi, UiPointLowRes,
};

use bevy::{camera::visibility::RenderLayers, prelude::*, window::PrimaryWindow};

/// Defines the number of drawn wipe steps.
const STEPS: u8 = 21;

/// Defines the original scene viewport height in logical UI pixels.
const VIEWPORT_HEIGHT: f32 = 166.0;

/// Defines the solid part of the upper band in logical UI pixels of the original viewport.
const SOLID: f32 = 50.0;

/// Defines the height of each band's alpha edge in logical UI pixels of the original viewport.
const EDGE: f32 = 33.0;

/// Defines the distance each band moves per step in logical UI pixels of the original viewport.
const SPEED: f32 = 4.0;

/// Defines opaque black as ARGB.
const BLACK: u32 = 0xff00_0000;

/// Retains the entry wipe's progress until its last step.
///
/// [`advance`] owns the step; [`present`] draws the bands for the current step.
#[derive(Component)]
pub(crate) struct EntryWipe {
    /// Fixed-clock step from 0 through 20, one per unpaused battle frame.
    pub step: u8,
    /// Whether the first unpaused battle frame has run; that frame shows step 0.
    ///
    /// The battle swirl keeps the screen black until it is set.
    pub started: bool,
}

/// Advances the wipe in [`FixedUpdate`] and removes it after step 20.
///
/// The first battle frame draws step 0 and later frames advance one step each,
/// as the original draws before it advances. That frame also marks the battle
/// scene cameras ready, so the battle shows first with the wipe over a
/// complete scene. An explicit pause holds the wipe.
pub(crate) fn advance(
    mut commands: Commands,
    roots: Query<&TimerHolds>,
    mut wipes: Query<(Entity, &mut EntryWipe, &ChildOf)>,
    mut cameras: Query<&mut SceneCamera>,
) {
    for (entity, mut wipe, parent) in &mut wipes {
        if roots.get(parent.parent()).is_ok_and(|holds| holds.paused) {
            continue;
        }
        if !wipe.started {
            wipe.started = true;
            for mut camera in &mut cameras {
                if camera.scene == Scene::Battle && !camera.ready {
                    camera.ready = true;
                }
            }
            continue;
        }
        wipe.step += 1;
        if wipe.step >= STEPS {
            commands.entity(entity).despawn();
        }
    }
}

/// Redraws the bands of each wipe in [`Update`].
///
/// The bands cover the visible area of the battle UI camera's frame. In the
/// first battle frame the new camera has no target size yet; the bands then
/// use the [`GameArea`], or the primary window without it, which the camera
/// draws to, so the whole area is covered from the first frame. Without a window they cover the 320 by 240
/// frame.
pub(crate) fn present(
    mut commands: Commands,
    mut ui: LifestreamUi,
    cameras: Query<&Camera, With<BattleUiCamera>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    area: Option<Res<GameArea>>,
    wipes: Query<(Entity, &EntryWipe, Option<&Children>)>,
) {
    let frame = cameras
        .iter()
        .find_map(|camera| camera.logical_viewport_size())
        .or_else(|| {
            area.as_ref()
                .map(|area| area.logical_size())
                .filter(|size| size.min_element() > 0.0)
        })
        .or_else(|| windows.iter().next().map(|window| window.size()))
        .and_then(UiFrame::new)
        .or_else(|| UiFrame::new(Vec2::new(UI_WIDTH, UI_HEIGHT)));
    let Some(frame) = frame else {
        return;
    };
    let left = frame.left();
    let width = frame.size.x;
    let top = frame.top;
    let height = frame.size.y;
    // Original viewport rows scale to visible rows: 166 rows become `height` rows.
    let scale = height / VIEWPORT_HEIGHT;
    let solid = SOLID * scale;
    let edge = EDGE * scale;
    // Edge strips stay about one logical pixel high.
    let strips = edge.ceil().max(1.0) as u16;
    let strip_height = edge / f32::from(strips);
    let bottom = top + height;
    for (entity, wipe, children) in &wipes {
        if let Some(children) = children {
            for child in children.iter() {
                commands.entity(child).despawn();
            }
        }
        let offset = SPEED * scale * f32::from(wipe.step);
        let upper = top - offset;
        let lower = top + solid + edge + offset;
        let mut rects = vec![UiGradientRect::new(
            left,
            upper,
            width,
            solid,
            UiGradientCorners::from_argb(BLACK, BLACK, BLACK, BLACK),
        )];
        // Each edge strip gets its own alpha sampled at the strip center.
        for strip in 0..strips {
            let fraction = (f32::from(strip) + 0.5) / f32::from(strips);
            rects.push(UiGradientRect::new(
                left,
                upper + solid + f32::from(strip) * strip_height,
                width,
                strip_height,
                black(1.0 - fraction),
            ));
        }
        // A clipped lower edge ramps from 0 to 255 over its drawn height.
        let drawn = edge.min(bottom - lower);
        if drawn > 0.0 {
            let count = drawn.ceil().max(1.0) as u16;
            let step = drawn / f32::from(count);
            for strip in 0..count {
                let fraction = (f32::from(strip) + 0.5) / f32::from(count);
                rects.push(UiGradientRect::new(
                    left,
                    lower + f32::from(strip) * step,
                    width,
                    step,
                    black(fraction),
                ));
            }
        }
        let lower_solid = bottom - lower - edge;
        if lower_solid > 0.0 {
            rects.push(UiGradientRect::new(
                left,
                lower + edge,
                width,
                lower_solid,
                UiGradientCorners::from_argb(BLACK, BLACK, BLACK, BLACK),
            ));
        }
        let canvas =
            UiCanvas::new_child(RenderLayers::layer(UiPlane::Battle.id()), UI_HEIGHT, entity);
        ui.gradient_rects(
            &mut commands,
            &canvas,
            &rects,
            UiGradientBlendMode::Alpha,
            UiPointLowRes::new(0.0, 0.0),
            UiPlane::CONTENT_Z,
        );
    }
}

/// Builds the corner colors of black with alpha `display` in `0.0..=1.0`.
fn black(display: f32) -> UiGradientCorners {
    let color = u32::from((display.clamp(0.0, 1.0) * 255.0).round() as u8) << 24;
    UiGradientCorners::from_argb(color, color, color, color)
}
