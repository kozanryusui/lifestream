//! Field movie playback and composition systems live here.
//!
//! The field VM emits movie requests through its commands. This module
//! owns the field-side runtime state for those requests: camera packet loading,
//! time-based movie camera playback, field background suppression, movie
//! stream inspection, VM completion for one-shot movies, and the movie's screen
//! placement in the field frame and the mask outside the movie rectangle.

mod camera;
mod keyframe;
mod runtime;
mod surface;

use crate::FieldUpdate;
use crate::{field_running, FieldDataLoadedSystems, FieldFrameSystems, FieldPhase};
use crate::{FieldApply, FieldApplySystems};
use lifestream_media::audio::AudioUpdateSystems;

use bevy::{camera::CameraUpdateSystems, prelude::*};
use lifestream_media::movie::MovieMaterialPlugin;
use lifestream_types::MoviePlayback;

pub(crate) use runtime::FieldMovieState;

/// Message requesting field movie playback.
#[derive(Message, Clone, Debug)]
pub(crate) struct FieldMoviePlayMessage {
    /// Movie filename from the field movie table.
    pub(crate) movie_name: String,
    /// Optional camera-packet filename.
    pub(crate) camera_name: Option<String>,
    /// End-of-stream behavior.
    pub(crate) playback: MoviePlayback,
}

/// Message requesting a stop of the active field movie.
///
/// Produced by the field script host. [`FieldApply`] consumes it before new
/// play requests of the same tick, so a movie that a later script starts is
/// not stopped. The stop ends looped and one-shot movies alike and always
/// reports movie completion to the VM, also when no movie plays.
#[derive(Message, Clone, Debug)]
pub(crate) struct FieldMovieStopMessage;

/// Movie frame shown on screen, which field scripts read.
#[derive(Resource, Default, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FieldMovieShownFrame {
    /// Shown decoded video frame number, counted from the movie start.
    pub(crate) value: u16,
}

/// Shows whether the screen draws the field movie without the field scene.
///
/// Set while a one-shot movie frame shows and the field script fade is an
/// instant black, which turns off the field scene but not the movie. The field
/// camera then draws only the movie layer, and the application hides the
/// black overlay of the script fade; field windows still draw. Field `nvmkin32`
/// sets the instant black before `jenova_e.avi` and fades in after it.
/// Written by the field in [`FieldUpdate`] after movie playback; cleared at
/// field load.
#[derive(Resource, Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldMovieOnly {
    /// Whether the movie draws without the field scene and the script fade overlay.
    pub active: bool,
}

/// Reports that movie playback has reached its completion point.
///
/// Produced by render-frame movie playback after the final frame or camera
/// sample of a one-shot movie, and by [`FieldMovieStopMessage`] handling.
/// Fixed-frame VM writeback consumes it before the VM tick, and map-jump
/// transition selection consumes it after script command handling.
#[derive(Message, Clone, Debug)]
pub(crate) struct FieldMovieCompletionMessage;

/// Ordered movie playback sets used by movie systems.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, SystemSet)]
pub(crate) enum FieldMovieSystems {
    /// Ordering point after the movie play and stop messages apply: map-jump
    /// transition selection runs before it, background visibility after it.
    Cleanup,
    /// Advances active movie playback before composition messages are consumed.
    Playback,
}

/// Registers field movie playback systems.
pub(crate) struct FieldMoviePlugin;

impl Plugin for FieldMoviePlugin {
    /// Registers movie messages, material assets, playback systems, and the
    /// [`PostUpdate`] systems that fit the movie mask cameras and place movie quads.
    fn build(&self, app: &mut App) {
        app.add_plugins(MovieMaterialPlugin)
            .init_resource::<runtime::FieldMovieState>()
            .init_resource::<FieldMovieShownFrame>()
            .init_resource::<FieldMovieOnly>()
            .add_message::<FieldMoviePlayMessage>()
            .add_message::<FieldMovieCompletionMessage>()
            .add_message::<FieldMovieStopMessage>()
            .add_systems(
                OnEnter(FieldPhase::Load),
                runtime::movie_clear_transient_messages
                    .in_set(FieldDataLoadedSystems::ClearTransient),
            )
            .add_systems(
                FieldApply,
                (
                    runtime::movie_apply_stop_messages,
                    runtime::movie_apply_play_messages,
                )
                    .chain()
                    .in_set(FieldApplySystems::Apply)
                    .before(FieldMovieSystems::Cleanup),
            )
            .add_systems(
                FixedUpdate,
                runtime::movie_release_completed_visuals
                    .in_set(FieldFrameSystems::StateUpdate)
                    .run_if(field_running),
            )
            .add_systems(
                FixedUpdate,
                runtime::movie_notify_completion
                    .run_if(on_message::<FieldMovieCompletionMessage>)
                    .in_set(FieldFrameSystems::StateUpdate)
                    .run_if(field_running),
            )
            .add_systems(
                FieldUpdate,
                (
                    runtime::movie_update_active_camera.in_set(FieldMovieSystems::Playback),
                    runtime::movie_show_movie_only.after(FieldMovieSystems::Playback),
                )
                    .run_if(field_running),
            )
            .add_systems(
                Update,
                (
                    runtime::movie_hold_while_suspended.before(AudioUpdateSystems),
                    runtime::movie_pace_fixed_clock,
                ),
            )
            .add_systems(
                PostUpdate,
                runtime::movie_place_video_surfaces.after(CameraUpdateSystems),
            );
    }
}
