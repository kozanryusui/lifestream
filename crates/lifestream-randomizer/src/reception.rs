//! Shows items that arrive from outside the game in the top right corner.
//!
//! Each [`ItemReceived`] becomes a line such as `Received "Highwind" from
//! Alice`, and each [`DeathLinkReceived`] the cause of the death, such as
//! `Alice's party fell.`. A window on the overlay UI plane shows
//! one line at a time for [`SHOW_SECONDS`] and then the next one, so it stays
//! visible in every scene and menu. The window keeps its distance to the
//! right window edge. Items that the player picks up in the game do not show here; the field
//! dialog names them already.
//!
//! Each line plays [`ITEM_SOUND`] when it shows, as the field plays before
//! the message of a received item.

use crate::death_link::DeathLinkReceived;
use crate::ItemReceived;

use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;
use lifestream_media::audio::{PlaySound, SoundEffect};
use lifestream_render::layer::UiPlane;
use lifestream_ui::camera::EdgeAnchor;
use lifestream_ui::canvas::UiCanvas;
use lifestream_ui::resources::FontColor;
use lifestream_ui::window::UiWindowId;
use lifestream_ui::{LifestreamUi, UiPointLowRes, UiRectLowRes, WindowMode};
use std::collections::VecDeque;

/// Sound that field scripts play before the message of a received item,
/// such as after a chest opens (`gaiin_1`, entity `tbox1`, script 1).
const ITEM_SOUND: u16 = 0x168;

/// Time that a line stays visible, in seconds.
const SHOW_SECONDS: f32 = 3.0;

/// Logical screen width in low-resolution pixels.
const SCREEN_WIDTH: f32 = 320.0;

/// Logical screen height in low-resolution pixels, for the measuring canvas.
const SCREEN_HEIGHT: f32 = 240.0;

/// Distance of the window from the top and right screen edges.
const EDGE: f32 = 8.0;

/// Window height for one text line, as the field reward dialogs use.
const WINDOW_HEIGHT: f32 = 25.0;

/// Text position inside the window.
const TEXT_X: f32 = 8.0;

/// Text position inside the window.
const TEXT_Y: f32 = 6.0;

/// Holds the lines that wait and the line on screen.
#[derive(Resource, Default)]
pub(crate) struct ReceptionOverlay {
    /// Lines in arrival order.
    queue: VecDeque<String>,
    /// Remaining seconds of the line on screen; `None` while none shows.
    shown: Option<f32>,
}

/// Marks the root of the reception window.
#[derive(Component)]
pub(crate) struct ReceptionWindow;

/// Queues the received items and deaths and shows them one after another,
/// each with [`ITEM_SOUND`].
///
/// Runs every update, also without a session, so a line that is on screen
/// when the game returns to the title still closes.
pub(crate) fn show_receptions(
    mut commands: Commands,
    mut received: MessageReader<ItemReceived>,
    mut deaths: MessageReader<DeathLinkReceived>,
    mut overlay: ResMut<ReceptionOverlay>,
    mut ui: LifestreamUi,
    time: Res<Time>,
    windows: Query<Entity, With<ReceptionWindow>>,
    mut sounds: MessageWriter<PlaySound>,
) {
    for item in received.read() {
        overlay
            .queue
            .push_back(format!("Received “{}” from {}", item.name, item.sender));
    }
    for death in deaths.read() {
        let line = match &death.cause {
            Some(cause) => cause.clone(),
            None => format!("{} died.", death.source),
        };
        overlay.queue.push_back(line);
    }
    if let Some(remaining) = &mut overlay.shown {
        *remaining -= time.delta_secs();
        if *remaining > 0.0 {
            return;
        }
        for window in &windows {
            commands.entity(window).despawn();
        }
        overlay.shown = None;
    }
    let Some(line) = overlay.queue.pop_front() else {
        return;
    };
    sounds.write(PlaySound::menu(SoundEffect::Id(ITEM_SOUND)));
    let canvas = UiCanvas::new(RenderLayers::layer(UiPlane::Overlay.id()), SCREEN_HEIGHT);
    let width = ui.label_width(&canvas, &line) + 2.0 * TEXT_X;
    let screen = ui.spawn_screen(&mut commands, (ReceptionWindow, EdgeAnchor::Right));
    let window = ui.spawn_screen_window(
        &mut commands,
        &screen,
        UiWindowId::Notification,
        UiRectLowRes::new(SCREEN_WIDTH - EDGE - width, EDGE, width, WINDOW_HEIGHT),
        WindowMode::Normal,
        (),
    );
    ui.label(
        &mut commands,
        &window.surface,
        &line,
        FontColor::White,
        UiPointLowRes::new(TEXT_X, TEXT_Y),
        1.0,
        1.0,
    );
    overlay.shown = Some(SHOW_SECONDS);
}
