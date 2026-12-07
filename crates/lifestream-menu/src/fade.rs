//! Menu lifecycle fade requests preserve field-frame timing and overlay ownership.
//!
//! [`apply_messages`] and [`finalize_completions`] own the
//! [`FadeLayer::MenuOverlay`] state in the fixed frame; the field crate owns the
//! field layers. Every menu request carries [`FadeOwner::Menu`], so menu
//! transitions wait only for their own fades on each layer.

use lifestream_ui::fade::{
    FadeColor, FadeCompletionMessage, FadeLayer, FadeMessage, FadeOverlay, FadeOwner, FadeRequest,
    FadeRequestMessage,
};

use bevy::prelude::*;
use lifestream_types::{FadeProfile, TimedFadeKind};
use lifestream_types::{FrameDuration, FRAME};
use std::time::Duration;

/// Requests the scripted party-selection overlay's 17 native menu-frame fade.
pub(super) fn write_party_selection_fade(fades: &mut MessageWriter<FadeMessage>, opening: bool) {
    fades.write(FadeMessage {
        layer: FadeLayer::MenuOverlay,
        owner: FadeOwner::Menu,
        request: FadeRequestMessage::BlackTransition {
            opening,
            duration: Duration::from_secs_f64(17.0 / 60.0),
        },
    });
}

/// Field-frame duration used by script menus and party return fades.
const MENU_TRANSITION_FADE_FRAMES: u16 = 32;

/// Writes a timed black alpha fade request for `layer`.
pub(super) fn write_black_fade(
    fade_writer: &mut MessageWriter<FadeMessage>,
    layer: FadeLayer,
    kind: TimedFadeKind,
    initial_progress: f32,
) {
    write_black_fade_with_frames(
        fade_writer,
        layer,
        kind,
        initial_progress,
        MENU_TRANSITION_FADE_FRAMES,
    );
}

/// Writes a timed black alpha fade request with an explicit field-frame duration.
pub(super) fn write_black_fade_with_frames(
    fade_writer: &mut MessageWriter<FadeMessage>,
    layer: FadeLayer,
    kind: TimedFadeKind,
    initial_progress: f32,
    frames: u16,
) {
    fade_writer.write(FadeMessage {
        layer,
        owner: FadeOwner::Menu,
        request: FadeRequestMessage::Request {
            request: FadeRequest {
                color: FadeColor { r: 0, g: 0, b: 0 },
                profile: FadeProfile::Timed {
                    kind,
                    duration: FrameDuration(frames),
                    initial_progress,
                },
            },
        },
    });
}

/// Writes an instant opaque-black fade request for `layer`.
pub(super) fn write_instant_black(fade_writer: &mut MessageWriter<FadeMessage>, layer: FadeLayer) {
    fade_writer.write(FadeMessage {
        layer,
        owner: FadeOwner::Menu,
        request: FadeRequestMessage::Request {
            request: FadeRequest {
                color: FadeColor { r: 0, g: 0, b: 0 },
                profile: FadeProfile::InstantBlack,
            },
        },
    });
}

/// Applies [`FadeMessage`]s for the menu overlay in the fixed frame.
///
/// An operation that completes at once, or replaces the running fade of
/// another owner, emits the [`FadeCompletionMessage`] in the same frame.
pub(super) fn apply_messages(
    mut messages: MessageReader<FadeMessage>,
    mut completions: MessageWriter<FadeCompletionMessage>,
    mut overlays: Query<&mut FadeOverlay>,
) {
    for message in messages.read() {
        if message.layer != FadeLayer::MenuOverlay {
            continue;
        }
        for mut overlay in &mut overlays {
            if overlay.layer != FadeLayer::MenuOverlay {
                continue;
            }
            for owner in overlay
                .state
                .apply_message(&message.owner, &message.request)
            {
                completions.write(FadeCompletionMessage {
                    layer: FadeLayer::MenuOverlay,
                    owner,
                });
            }
        }
    }
}

/// Advances the menu overlay by a 30 Hz frame and emits its completion when
/// the timed fade reaches the endpoint.
pub(super) fn finalize_completions(
    mut overlays: Query<&mut FadeOverlay>,
    mut completions: MessageWriter<FadeCompletionMessage>,
) {
    for mut overlay in &mut overlays {
        if overlay.layer != FadeLayer::MenuOverlay {
            continue;
        }
        overlay.state.tick(FRAME);
        if let Some(owner) = overlay.state.finalize_completion() {
            completions.write(FadeCompletionMessage {
                layer: FadeLayer::MenuOverlay,
                owner,
            });
        }
    }
}
