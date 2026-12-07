//! Background tile visibility message application.
//!
//! This module consumes background-state and movie-composition messages after
//! field script commands have been dispatched. It updates Bevy [`Visibility`] on
//! overlay tiles and leaves base-layer visibility to [`super::base`].
//!
//! # State ownership
//! - [`BackgroundTileState`] owns the static visibility rule and runtime override
//!   latches for overlay tiles.
//! - [`FieldBackgroundVisibilityChanged`] carries transient background-state
//!   byte changes produced by the field script host.
//! - [`FieldBackgroundMovieVisibilityMessage`] carries transient movie hide
//!   state produced by the field movie runtime.

use crate::background::tile::{BackgroundTileState, BackgroundTileVisibility};

use bevy::{ecs::message::MessageReader, prelude::*};

/// Message emitted when a field background-state byte changes.
///
/// The field script host produces this message during startup and fixed
/// frames. `background_apply_visibility_changes` consumes it in the
/// background VM-apply stage and derives overlay tile [`Visibility`] from the
/// latest byte value plus each tile's override latches.
#[derive(Message, Debug)]
pub struct FieldBackgroundVisibilityChanged {
    /// Index of the changed background-state byte in field VM background state.
    pub register_index: usize,
    /// New bit mask stored in the background-state byte.
    pub mask: u8,
}

/// Message emitted when movie composition changes whether background tiles are visible.
///
/// The field movie runtime produces this message when field movie playback starts
/// or ends. Background visibility systems consume it during fixed VM-apply
/// frames and render-frame movie playback so the latch remains authoritative
/// until the next message.
#[derive(Message, Debug)]
pub(crate) struct FieldBackgroundMovieVisibilityMessage {
    /// Whether background tiles are hidden by active movie composition.
    pub(crate) suppressed: bool,
}

/// Applies field background-state changes to tile visibility.
///
/// Runs during the data-loaded startup pass and the fixed VM-apply stage after
/// field VM background-state writes are dispatched. It updates
/// [`BackgroundTileState::true_visibility`] and writes the effective Bevy
/// [`Visibility`] after debug and movie-composition overrides.
pub(super) fn background_apply_visibility_changes(
    mut events: MessageReader<FieldBackgroundVisibilityChanged>,
    mut tiles: Query<(&mut BackgroundTileState, &mut Visibility)>,
) {
    for event in events.read() {
        for (mut tile, mut visibility) in tiles.iter_mut() {
            tile.true_visibility = match &tile.visibility {
                BackgroundTileVisibility::Always => Visibility::Visible,
                BackgroundTileVisibility::Conditional {
                    register_index,
                    bitmask,
                } => {
                    if *register_index == event.register_index {
                        if (event.mask & *bitmask) != 0 {
                            Visibility::Visible
                        } else {
                            Visibility::Hidden
                        }
                    } else {
                        tile.true_visibility
                    }
                }
            };

            let next_visibility = effective_visibility(&tile);

            if *visibility == next_visibility {
                continue;
            }

            *visibility = next_visibility;
        }
    }
}

/// Applies movie-composition visibility changes to all background tiles.
///
/// Runs during the data-loaded startup pass, fixed VM-apply stage, and
/// render-frame movie playback stage. The movie override stays latched on each
/// [`BackgroundTileState`] until the next
/// [`FieldBackgroundMovieVisibilityMessage`] changes it.
pub(crate) fn background_apply_movie_visibility(
    mut events: MessageReader<FieldBackgroundMovieVisibilityMessage>,
    mut tiles: Query<(&mut BackgroundTileState, &mut Visibility)>,
) {
    for event in events.read() {
        for (mut tile, mut visibility) in tiles.iter_mut() {
            tile.movie_invisible = event.suppressed;
            let next_visibility = effective_visibility(&tile);

            if *visibility == next_visibility {
                continue;
            }

            *visibility = next_visibility;
        }
    }
}

/// Returns the Bevy visibility after debug and movie composition overrides.
fn effective_visibility(tile: &BackgroundTileState) -> Visibility {
    if tile.force_invisible || tile.movie_invisible {
        Visibility::Hidden
    } else {
        tile.true_visibility
    }
}
