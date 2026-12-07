//! Party-screen black-overlay animation lives here.
//!
//! The party session spawns the overlay above the current root and uses its
//! completion token to replace that root while the field remains paused.
//!
//! The overlay covers every party depth band, including hand cursors drawn
//! above popups. Only the command window, which shows the screen title,
//! stays visible: the transition raises it above the overlay and
//! [`TransitionTitle`] restores its depth when the inbound half ends.

use super::layout;
use lifestream_ui::window::{UiWindowDepth, UiWindowId};
use lifestream_ui::{
    animation::{UiAnimationToken, UiColorAlphaAnimation},
    canvas::UiCanvas,
    draw::UiDrawTarget,
    handles::{UiScreenHandle, UiWindowHandle},
    LifestreamUi, UiPointHighRes, UiSizeHighRes,
};

use bevy::prelude::*;
use std::time::Duration;

/// Defines each black-overlay transition half in real time.
pub(super) const HALF_DURATION: Duration = Duration::from_nanos(266_666_667);
/// Identifies the overlay completion that controls root replacement.
pub(super) const OVERLAY_TOKEN: UiAnimationToken = UiAnimationToken(0x600);
/// Identifies command-window rectangle interpolation completion.
pub(super) const COMMAND_TOKEN: UiAnimationToken = UiAnimationToken(0x601);

/// Depth band of the overlay, above the deepest party window band `8` and its cursors.
const OVERLAY_DEPTH: u8 = 9;

/// Returns the command window root depth during a transition, above the overlay.
pub(super) fn title_z() -> f32 {
    UiWindowId::Party {
        depth: OVERLAY_DEPTH,
    }
    .z_position()
        + 0.1
}

/// Records the command window that a transition raised above its overlay.
///
/// [`start_overlay`] inserts it on the overlay entity. The inbound completion
/// restores the window root to [`Self::z`] before it despawns the overlay; an
/// outbound overlay leaves with its screen.
#[derive(Component, Debug)]
pub(super) struct TransitionTitle {
    /// Command window root raised above the overlay.
    pub window: Entity,
    /// Window root depth in Bevy UI coordinates before the transition.
    pub z: f32,
}

/// Spawns and animates the fullscreen black overlay above `screen`.
///
/// The overlay covers every party window band. The command window moves above
/// the overlay, so the screen title stays visible during the fade.
pub(super) fn start_overlay(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    screen: &UiScreenHandle,
    command: &UiWindowHandle,
    inbound: bool,
    animate_command: bool,
) {
    let canvas = UiCanvas::new_child(command.surface.render_layers().clone(), 240.0, screen.root);
    let overlay_z = UiWindowId::Party {
        depth: OVERLAY_DEPTH,
    }
    .z_position();
    let overlay = ui.solid_rect_handle(
        commands,
        &canvas,
        UiSizeHighRes::new(640, 480),
        Color::BLACK.with_alpha(if inbound { 1.0 } else { 0.0 }),
        UiPointHighRes::new(320, 240),
        overlay_z,
    );
    commands.entity(overlay.entity).insert((
        UiColorAlphaAnimation::linear(
            if inbound { 1.0 } else { 0.0 },
            if inbound { 0.0 } else { 1.0 },
            HALF_DURATION,
            OVERLAY_TOKEN,
        ),
        TransitionTitle {
            window: command.root,
            z: command.z,
        },
    ));
    let title = UiWindowHandle {
        z: title_z(),
        ..command.clone()
    };
    commands
        .entity(command.root)
        .insert(UiWindowDepth { z: title_z() });
    if animate_command && !inbound {
        // The rectangle animation writes the root depth each frame, so it uses the raised depth.
        ui.animate_window_rect(
            commands,
            &title,
            layout::command_rect(),
            super::equip::layout::command_rect(),
            HALF_DURATION,
            COMMAND_TOKEN,
        );
    }
}
