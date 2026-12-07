//! Shows the Archipelago connection state as a materia in the bottom right corner.
//!
//! The socket sits on the overlay UI plane, the plane of the reception
//! window, so it stays visible in every scene and menu, and keeps its
//! distance to the right and bottom window edges. It shows only while the
//! session belongs to an Archipelago game:
//!
//! | State | Orb |
//! | --- | --- |
//! | Connected | Green (magic materia) |
//! | Connecting | Yellow (command materia) |
//! | Disconnected | Red (summon materia) |

use crate::archipelago::{ArchipelagoStatus, LinkState};
use crate::session::RandomizerSession;

use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;
use lifestream_formats::MateriaCategory;
use lifestream_menu::socket::MateriaSocketPainter;
use lifestream_render::layer::UiPlane;
use lifestream_ui::camera::EdgeAnchor;
use lifestream_ui::canvas::UiCanvas;
use lifestream_ui::window::UiWindowId;
use lifestream_ui::UiPointHighRes;

/// Logical screen height in low-resolution pixels.
const SCREEN_HEIGHT: f32 = 240.0;

/// Top-left point of the socket in high-resolution pixels: 40 pixels from
/// the right and bottom edges of the 640 by 480 screen.
const SOCKET_POINT: (i16, i16) = (600, 440);

/// Marks the root of the status materia.
#[derive(Component)]
pub(crate) struct StatusMateria;

/// Draws the status materia again when the connection state changes.
///
/// Runs every update after the client polled the connection.
pub(crate) fn show_status_materia(
    mut commands: Commands,
    session: Option<Res<RandomizerSession>>,
    status: Res<ArchipelagoStatus>,
    mut painter: MateriaSocketPainter,
    roots: Query<Entity, With<StatusMateria>>,
    mut shown: Local<Option<LinkState>>,
) {
    let remote = session.is_some_and(|session| session.state.remote.is_some());
    let wanted = remote.then_some(status.state);
    if *shown == wanted {
        return;
    }
    for root in &roots {
        commands.entity(root).despawn();
    }
    *shown = None;
    let Some(state) = wanted else {
        return;
    };
    let category = match state {
        LinkState::Connected => MateriaCategory::Magic,
        LinkState::Connecting => MateriaCategory::Command,
        LinkState::Disconnected | LinkState::Off => MateriaCategory::Summon,
    };
    let root = commands
        .spawn((
            StatusMateria,
            EdgeAnchor::BottomRight,
            Transform::default(),
            Visibility::Inherited,
        ))
        .id();
    let canvas = UiCanvas::new_child(
        RenderLayers::layer(UiPlane::Overlay.id()),
        SCREEN_HEIGHT,
        root,
    );
    let z = UiWindowId::Notification.z_position() + 4.0;
    if painter.spawn(
        &mut commands,
        &canvas,
        Some(&category),
        UiPointHighRes::new(SOCKET_POINT.0, SOCKET_POINT.1),
        z,
    ) {
        *shown = wanted;
    } else {
        // The sprites are not loaded yet; the next update tries again.
        commands.entity(root).despawn();
    }
}
