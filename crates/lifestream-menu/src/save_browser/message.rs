//! Browser errors draw timed overlays above the retained page.

use super::render::{label_width, window};
use bevy::prelude::*;
use lifestream_formats::WindowCornerColors;
use lifestream_ui::{
    canvas::UiCanvas, handles::UiScreenHandle, resources::FontColor, LifestreamUi, UiPointHighRes,
    UiRectHighRes,
};

/// Draws the opening, dwell, or closing geometry for a transient error.
pub(super) fn draw(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    screen: &UiScreenHandle,
    canvas: &UiCanvas,
    text: &str,
    seconds: f32,
    colors: &WindowCornerColors,
) {
    let frame = seconds * 60.0;
    let scale = if frame < 2.0 {
        (frame.floor() + 1.0) / 3.0
    } else if frame < 42.0 {
        1.0
    } else {
        (44.0 - frame).ceil().max(0.0) / 3.0
    };
    let width = label_width(ui, text).min(570.0);
    let w = (width + 27.0) * scale;
    let h = 51.0 * scale;
    window(
        commands,
        ui,
        screen,
        UiRectHighRes::new(
            (300.5 - w / 2.0) as i16,
            (227.5 - h / 2.0) as i16,
            w as u16,
            h as u16,
        ),
        13,
        colors,
    );
    if (2.0..42.0).contains(&frame) {
        ui.label(
            commands,
            canvas,
            text,
            FontColor::White,
            UiPointHighRes::new((300.0 - width / 2.0) as i16, 215),
            478.0,
            1.0,
        );
    }
}
