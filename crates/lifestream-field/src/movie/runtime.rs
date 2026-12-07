//! Field movie runtime state and playback systems live here.
//!
//! Playback and stop requests arrive from the field script host as local movie
//! messages. This module loads camera packets, updates field-scene composition,
//! advances visual playback, and finalizes one-shot and stopped movies in fixed
//! state update.

use super::{
    camera::MovieCameraTimeline,
    surface::{
        apply_current_field_camera, movie_despawn_video_surface, movie_place_video_surface,
        movie_show_video_surface, movie_spawn_video_surface, movie_upload_video_frame,
        MovieVideoSurface,
    },
    FieldMovieCompletionMessage, FieldMovieOnly, FieldMoviePlayMessage, FieldMovieShownFrame,
    FieldMovieStopMessage,
};
use crate::simulation::FieldSimulation;
use lifestream_vm_field::VmSignal;

use crate::FieldPhase;
use crate::{
    background::FieldBackgroundMovieVisibilityMessage,
    camera::{
        field::FieldCameraPosition, position::FieldCameraWindow, FieldCamera, FieldModelCamera,
    },
    helpers::FieldHelperState,
    map::jump::FieldDeparture,
};
use lifestream_app::{scene::Scene, vfs::VFS};
use lifestream_media::audio::{
    AudioCommandMessage, MovieAudioClip, MovieAudioClock, MovieAudioPlayback,
};

use bevy::{
    camera::visibility::RenderLayers,
    ecs::message::{MessageReader, MessageWriter, Messages},
    prelude::*,
};
use lifestream_formats::MovieCamera;
use lifestream_media::movie::{MovieDecoder, MovieMaterial};
use lifestream_render::layer::FIELD_MOVIE_LAYER;
use lifestream_types::{movie_path, MoviePlayback, FRAME};
use lifestream_ui::fade::{FadeLayer, FadeOverlay};
use log::{error, info, warn};

use std::{sync::Arc, time::Duration};

/// Longest wait for the first decoded frame when a movie starts.
///
/// Frame 0 of a field movie decodes in a few milliseconds. The bound keeps a
/// stalled decoder from blocking the frame; playback then shows the first
/// frame when it arrives.
const MOVIE_FIRST_FRAME_WAIT: Duration = Duration::from_millis(200);

/// Field movie runtime and completed-playback state.
#[derive(Resource, Default, Debug)]
pub(crate) struct FieldMovieState {
    /// Playback state for the current field movie.
    active: Option<ActiveFieldMovie>,
    /// Completed movie awaiting visual cleanup after transition selection.
    completed: Option<CompletedFieldMovie>,
}

impl FieldMovieState {
    /// Returns whether movie playback currently blocks player-menu entry.
    pub(crate) fn is_active(&self) -> bool {
        self.active.is_some()
    }
}

/// Runtime state for a movie started by the field VM.
#[derive(Debug)]
struct ActiveFieldMovie {
    /// Movie filename from the field VM movie table.
    movie_name: String,
    /// WebM stream decoder and movie timing metadata.
    decoder: Option<MovieDecoder>,
    /// Movie texture and quad that show decoded video frames.
    video_surface: Option<MovieVideoSurface>,
    /// End-of-stream behavior selected by the field VM.
    playback: MoviePlayback,
    /// Camera keyframes loaded from the optional `.cam` packet stream.
    camera_timeline: Option<MovieCameraTimeline>,
    /// Playback time since playback started or the current video loop restarted.
    ///
    /// Follows the movie audio position while [`ActiveFieldMovie::timed_by_audio`]
    /// is set and the audio plays, and real frame time otherwise.
    elapsed: Duration,
    /// Whether the movie audio clock times the video and movie camera.
    ///
    /// Set for one-shot movies with an audio track. Playback then holds at
    /// the first frame until the audio starts and follows the audio position
    /// while it plays.
    timed_by_audio: bool,
    /// Presentation time of the newest decoded video frame uploaded to the movie texture.
    shown_video_time: Option<Duration>,
    /// Duration of one video frame.
    ///
    /// Starts at the stream's frame rate when the stream declares one. From the
    /// second shown frame on it is the mean spacing of the shown frames. Keeps
    /// movie camera sampling near the visible frame and sets the fixed step in
    /// [`movie_pace_fixed_clock`].
    video_frame_duration: Option<Duration>,
    /// Whether the background tiles still show until the first decoded frame.
    ///
    /// Set at the start of a one-shot movie with a video surface. The first
    /// frame upload shows the surface, hides the background and clears it.
    background_pending: bool,
    /// Field camera pose to restore when playback ends.
    normal_camera: FieldCameraPosition,
    /// Active projection focal length in logical field pixels.
    ///
    /// Movie camera records with raw focal value `0` keep this value.
    projection_focal_length: f32,
}

/// Completed movie data needed to restore normal field composition.
#[derive(Debug)]
struct CompletedFieldMovie {
    /// Field camera pose to restore in logical field camera space.
    normal_camera: FieldCameraPosition,
    /// Movie texture and field-camera child quad removed when background visibility is restored.
    ///
    /// [`None`] means playback completed without a decoded video surface.
    video_surface: Option<MovieVideoSurface>,
    /// Remaining fixed field ticks that the last frame stays on screen.
    ///
    /// A stopped movie starts at [`STOPPED_MOVIE_HOLD_TICKS`], a movie that
    /// reached its end at [`COMPLETED_MOVIE_HOLD_TICKS`].
    hold_ticks: u8,
}

/// Fixed field ticks that the last frame of a stopped movie stays on screen.
///
/// The original stops the movie one frame after the request, and the battle
/// swirl captures the frame before the last presented one. A battle that a
/// script requests in the first or second tick after the stop (fields
/// `las4_2`, `las4_3` and `las4_4`) therefore swirls the movie: `1 + 1 = 2`.
const STOPPED_MOVIE_HOLD_TICKS: u8 = 2;

/// Fixed field ticks that the last frame of a movie that ends by itself stays
/// on screen.
///
/// The script continues in the tick after the end, for example with a fade
/// before a map jump (field `las4_42`). The held frame keeps the field scene
/// off screen until the commands of that tick show.
const COMPLETED_MOVIE_HOLD_TICKS: u8 = 1;

/// Clears movie messages and active state across field load boundaries.
pub(super) fn movie_clear_transient_messages(
    mut commands: Commands,
    mut audio_commands: MessageWriter<AudioCommandMessage>,
    mut play_messages: ResMut<Messages<FieldMoviePlayMessage>>,
    mut stop_messages: ResMut<Messages<FieldMovieStopMessage>>,
    mut completion_messages: ResMut<Messages<FieldMovieCompletionMessage>>,
    mut shown_frame: ResMut<FieldMovieShownFrame>,
    mut state: ResMut<FieldMovieState>,
    mut helper_state: ResMut<FieldHelperState>,
    mut movie_only: ResMut<FieldMovieOnly>,
) {
    movie_only.set_if_neq(FieldMovieOnly::default());

    play_messages.clear();
    stop_messages.clear();
    completion_messages.clear();
    shown_frame.value = 0;
    if let Some(active) = state.active.take() {
        movie_despawn_video_surface(&mut commands, active.video_surface);
    }
    if let Some(completed) = state.completed.take() {
        movie_despawn_video_surface(&mut commands, completed.video_surface);
    }
    helper_state.set_movie_helpers_suppressed(false);
    audio_commands.write(AudioCommandMessage::StopMovieAudio);
}

/// Stops the active movie on a request of the field script host.
///
/// Runs in [`FieldApply`](crate::FieldApply) before
/// [`movie_apply_play_messages`]. An active movie completes as a finished
/// one-shot movie does, and [`movie_notify_completion`] resumes the VM in the
/// next fixed frame. Its last frame stays on screen for
/// [`STOPPED_MOVIE_HOLD_TICKS`] ticks before [`movie_release_completed_visuals`]
/// restores the field camera and background. Without an active movie the VM
/// resumes at once.
pub(super) fn movie_apply_stop_messages(
    mut simulation: ResMut<FieldSimulation>,
    mut stop_messages: MessageReader<FieldMovieStopMessage>,
    mut completion_messages: MessageWriter<FieldMovieCompletionMessage>,
    shown_frame: Res<FieldMovieShownFrame>,
    mut state: ResMut<FieldMovieState>,
) {
    for _ in stop_messages.read() {
        if state.active.is_some() {
            movie_complete_active_playback(
                &mut state,
                &shown_frame,
                &mut completion_messages,
                STOPPED_MOVIE_HOLD_TICKS,
            );
        } else {
            simulation.signal(VmSignal::MovieComplete);
        }
    }
}

/// Starts movies requested by the field script host.
pub(super) fn movie_apply_play_messages(
    mut simulation: ResMut<FieldSimulation>,
    mut commands: Commands,
    mut play_messages: MessageReader<FieldMoviePlayMessage>,
    mut audio_commands: MessageWriter<AudioCommandMessage>,
    mut background_visibility: MessageWriter<FieldBackgroundMovieVisibilityMessage>,
    mut shown_frame: ResMut<FieldMovieShownFrame>,
    mut state: ResMut<FieldMovieState>,
    mut field_camera: ResMut<FieldCamera>,
    mut field_camera_query: Query<
        (Entity, &mut Transform, &mut Projection),
        With<FieldModelCamera>,
    >,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<MovieMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    vfs: Res<VFS>,
    mut helper_state: ResMut<FieldHelperState>,
) {
    for message in play_messages.read() {
        helper_state.set_movie_helpers_suppressed(true);

        if let Some(completed) = state.completed.take() {
            field_camera.set_current_position(completed.normal_camera);
            movie_despawn_video_surface(&mut commands, completed.video_surface);
            apply_current_field_camera(&mut field_camera, &mut field_camera_query);
        }
        if let Some(active) = state.active.take() {
            movie_despawn_video_surface(&mut commands, active.video_surface);
        }
        audio_commands.write(AudioCommandMessage::StopMovieAudio);

        let field_camera_entity = match field_camera_query.single_mut() {
            Ok((entity, _transform, _projection)) => Some(entity),
            Err(error) => {
                error!("Could not find the field camera entity for movie surface spawn: {error}");
                None
            }
        };
        let loaded_movie = load_movie(
            &vfs,
            &movie_path(&message.movie_name),
            movie_audio_playback(&message.playback),
        );
        let mut decoder = loaded_movie.decoder;
        // Frame 0 shows in the frame that starts the movie, so the movie
        // replaces the field at once: a script fade from black reveals the
        // movie and no field or black frame shows in between.
        let first_frame = match decoder.as_mut() {
            Some(decoder) => match decoder.wait_first_frame(MOVIE_FIRST_FRAME_WAIT) {
                Ok(frame) => frame,
                Err(error) => {
                    warn!(
                        "Could not decode the first frame of movie {}: {}",
                        message.movie_name, error
                    );
                    None
                }
            },
            None => None,
        };
        let video_surface = match (decoder.as_ref(), field_camera_entity) {
            (Some(decoder), Some(field_camera_entity)) => movie_spawn_video_surface(
                &mut commands,
                &mut images,
                &mut materials,
                &mut meshes,
                &field_camera,
                field_camera_entity,
                decoder,
                first_frame.is_some(),
            ),
            _ => None,
        };
        let mut shown_video_time = None;
        shown_frame.value = 0;
        if let (Some(surface), Some(frame)) = (video_surface.as_ref(), first_frame) {
            shown_frame.value = frame.number;
            shown_video_time = Some(frame.presentation_time);
            movie_upload_video_frame(surface, frame, &mut images, &mut materials);
        }

        let camera_timeline = load_movie_camera(&vfs, message.camera_name.as_deref());
        // One-shot movies replace the background tiles. When frame 0 was not
        // ready, the replacement waits for the first decoded frame, so the
        // field does not flash black while the decoder starts.
        let replaces_background = matches!(message.playback, MoviePlayback::Once);
        let frame_shown = shown_video_time.is_some();
        background_visibility.write(FieldBackgroundMovieVisibilityMessage {
            suppressed: replaces_background && (video_surface.is_none() || frame_shown),
        });

        if decoder.is_none()
            && camera_timeline.is_none()
            && matches!(message.playback, MoviePlayback::Once)
        {
            warn!(
                "One-shot movie {} has no decoder or active movie camera timeline; completing immediately",
                message.movie_name
            );
            background_visibility
                .write(FieldBackgroundMovieVisibilityMessage { suppressed: false });
            simulation.signal(VmSignal::MovieComplete);
            helper_state.set_movie_helpers_suppressed(false);
            state.active = None;
            shown_frame.value = 0;
            continue;
        }

        let video_surface_present = video_surface.is_some();
        info!(
            "Started field movie: movie_name={}, camera_name={:?}, playback={:?}",
            message.movie_name, message.camera_name, message.playback
        );
        let video_frame_duration = decoder
            .as_ref()
            .and_then(|decoder| decoder.metadata.video.frame_duration);
        let timed_by_audio =
            loaded_movie.audio_clip.is_some() && matches!(message.playback, MoviePlayback::Once);
        if let Some(clip) = loaded_movie.audio_clip {
            audio_commands.write(AudioCommandMessage::PlayMovieAudio { clip });
        }
        state.active = Some(ActiveFieldMovie {
            movie_name: message.movie_name.clone(),
            decoder,
            video_surface,
            playback: message.playback,
            camera_timeline,
            elapsed: Duration::ZERO,
            timed_by_audio,
            shown_video_time,
            video_frame_duration,
            background_pending: replaces_background && video_surface_present && !frame_shown,
            normal_camera: field_camera.current_position.clone(),
            projection_focal_length: field_camera.current_position.zoom,
        });
        apply_current_field_camera(&mut field_camera, &mut field_camera_query);
    }
}

/// Advances active movie playback and movie camera presentation during render frames.
///
/// Runs in [`Update`] after [`AudioUpdateSystems`](lifestream_media::audio::AudioUpdateSystems),
/// so [`MovieAudioClock`] holds the audio position of the current frame. Writes
/// [`FieldMovieShownFrame`] for the fixed-frame VM writeback and the movie
/// frame music trigger. Writes [`FieldCameraWindow::movie_center`] before the
/// camera-window update of the same frame reads it.
pub(super) fn movie_update_active_camera(
    mut commands: Commands,
    time: Res<Time>,
    movie_audio_clock: Res<MovieAudioClock>,
    mut audio_commands: MessageWriter<AudioCommandMessage>,
    mut completion_messages: MessageWriter<FieldMovieCompletionMessage>,
    mut shown_frame: ResMut<FieldMovieShownFrame>,
    mut state: ResMut<FieldMovieState>,
    mut field_camera: ResMut<FieldCamera>,
    mut camera_window: ResMut<FieldCameraWindow>,
    mut field_camera_query: Query<
        (Entity, &mut Transform, &mut Projection),
        With<FieldModelCamera>,
    >,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<MovieMaterial>>,
    mut background_visibility: MessageWriter<FieldBackgroundMovieVisibilityMessage>,
    mut visibilities: Query<&mut Visibility>,
) {
    if state.active.as_ref().is_some_and(active_movie_completed) {
        movie_complete_active_playback(
            &mut state,
            &shown_frame,
            &mut completion_messages,
            COMPLETED_MOVIE_HOLD_TICKS,
        );
        return;
    }

    let Some(active) = state.active.as_mut() else {
        return;
    };
    // A movie without a camera timeline leaves the camera window to the field.
    if active.camera_timeline.is_none() {
        camera_window.movie_center = None;
    }

    // The movie frame counter follows the audio position, so script and
    // music triggers on movie frames stay in step with the movie sound. The
    // time between the playback request and the audio start does not count.
    // When the audio ends or stops before the video, real frame time takes over.
    active.elapsed = match (active.timed_by_audio, movie_audio_clock.as_ref()) {
        (true, MovieAudioClock::Starting) => active.elapsed,
        (true, MovieAudioClock::Playing { position }) => active.elapsed.max(*position),
        _ => active.elapsed.saturating_add(time.delta()),
    };

    if let Some(decoder) = &mut active.decoder {
        let mut video_failed = false;
        match decoder.decode_due_frame(active.elapsed) {
            Ok(Some(frame)) => {
                shown_frame.value = frame.number;
                // Presentation times are whole milliseconds and late render
                // frames skip decoded frames, so the mean spacing since the
                // first frame gives the frame duration: `1000 / 15` ms at 15 fps.
                if frame.number > 0 && !frame.presentation_time.is_zero() {
                    active.video_frame_duration =
                        Some(frame.presentation_time / u32::from(frame.number));
                }
                active.shown_video_time = Some(frame.presentation_time);
                if let Some(surface) = &active.video_surface {
                    movie_upload_video_frame(surface, frame, &mut images, &mut materials);
                    movie_show_video_surface(surface, &mut visibilities);
                    if active.background_pending {
                        active.background_pending = false;
                        background_visibility
                            .write(FieldBackgroundMovieVisibilityMessage { suppressed: true });
                    }
                }
            }
            Ok(None) => {}
            Err(error) => {
                warn!(
                    "Stopping video decode for movie {} after decode error: {}",
                    active.movie_name, error
                );
                video_failed = true;
                shown_frame.value = 0;
            }
        }

        if video_failed {
            active.decoder = None;
            movie_despawn_video_surface(&mut commands, active.video_surface.take());
            audio_commands.write(AudioCommandMessage::StopMovieAudio);
        }

        if let Some(decoder) = &mut active.decoder {
            let mut loop_restart_failed = false;

            if matches!(active.playback, MoviePlayback::Loop) && decoder.is_finished() {
                match decoder.restart() {
                    Ok(()) => {
                        active.elapsed = Duration::ZERO;
                        active.shown_video_time = None;
                        active.video_frame_duration = decoder.metadata.video.frame_duration;
                        shown_frame.value = 0;
                    }
                    Err(error) => {
                        warn!(
                            "Could not restart looped movie {}: {}",
                            active.movie_name, error
                        );
                        loop_restart_failed = true;
                    }
                }
            }

            if loop_restart_failed {
                active.decoder = None;
                movie_despawn_video_surface(&mut commands, active.video_surface.take());
                shown_frame.value = 0;
                audio_commands.write(AudioCommandMessage::StopMovieAudio);
            }
        }

        if active.decoder.is_none()
            && active.camera_timeline.is_none()
            && matches!(active.playback, MoviePlayback::Once)
        {
            return;
        }
    }

    if let Some(timeline) = &active.camera_timeline {
        let camera_sample_time = camera_sample_time(active);

        if let Some(focal_length) = timeline.focal_length_at(camera_sample_time) {
            active.projection_focal_length = focal_length;
        }

        camera_window.movie_center = timeline.window_center_at(camera_sample_time);
        if let Some(position) = timeline.sample(camera_sample_time, active.projection_focal_length)
        {
            field_camera.set_current_position(position);
            apply_current_field_camera(&mut field_camera, &mut field_camera_query);
        }
        if active.decoder.is_none() {
            active.elapsed = active.elapsed.min(timeline.duration());
        }
    }

    if state.active.as_ref().is_some_and(active_movie_completed) {
        movie_complete_active_playback(
            &mut state,
            &shown_frame,
            &mut completion_messages,
            COMPLETED_MOVIE_HOLD_TICKS,
        );
    }
}

/// Holds movie audio paused while the field is suspended under another scene.
///
/// Runs in [`Update`] in every field phase. A battle or a menu suspends the
/// field: video and the movie clock stop with field gameplay, and this system
/// holds the sound so it does not run ahead. The hold ends when the field
/// runs again or stops being ready; leaving the field stops movie audio
/// through the field cleanup.
pub(super) fn movie_hold_while_suspended(
    phase: Option<Res<State<FieldPhase>>>,
    scene: Res<State<Scene>>,
    state: Res<FieldMovieState>,
    mut held: Local<bool>,
    mut audio_commands: MessageWriter<AudioCommandMessage>,
) {
    let hold = state.is_active()
        && phase
            .as_ref()
            .is_some_and(|phase| *phase.get() == FieldPhase::Ready)
        && *scene.get() != Scene::Field;
    if hold != *held {
        *held = hold;
        info!("Movie audio held: {hold}");
        audio_commands.write(AudioCommandMessage::PauseMovieAudio { paused: hold });
    }
}

/// Paces the fixed field frame by the video frame rate while a one-shot movie plays.
///
/// Runs in [`Update`] in every field phase, after the fixed loop of the frame,
/// so a change applies from the next frame on. While a one-shot movie with a
/// known video frame duration plays on a running field, the [`Time<Fixed>`] step
/// is one frame at the video frame rate rounded to whole frames per second.
/// Scripts, waits, offsets and model animations then advance once per movie
/// frame, for example at 15 Hz in the 15 fps `brgnvl` of field `mtnvl3`. Looping movies, suspended fields and the time without a movie keep
/// the 30 Hz [`FRAME`] step. The step returns to [`FRAME`] only while it still
/// holds the paced value, so a scene that sets its own step keeps it.
pub(super) fn movie_pace_fixed_clock(
    phase: Option<Res<State<FieldPhase>>>,
    scene: Res<State<Scene>>,
    state: Res<FieldMovieState>,
    mut time: ResMut<Time<Fixed>>,
    mut paced: Local<Option<Duration>>,
) {
    let movie_frame = state
        .active
        .as_ref()
        .filter(|active| matches!(active.playback, MoviePlayback::Once))
        .filter(|active| active.decoder.is_some())
        .and_then(|active| active.video_frame_duration)
        .filter(|duration| !duration.is_zero())
        // Stock movies run at whole frame rates, 15 or 30 fps. Rounding the
        // measured rate keeps the step fixed while the measurement settles.
        .map(|duration| (1.0 / duration.as_secs_f64()).round())
        .filter(|rate| *rate >= 1.0)
        .map(|rate| Duration::from_secs_f64(1.0 / rate))
        .filter(|_| {
            phase
                .as_ref()
                .is_some_and(|phase| *phase.get() == FieldPhase::Ready)
                && *scene.get() == Scene::Field
        });
    match (movie_frame, *paced) {
        (Some(step), _) if time.timestep() != step => {
            info!("Pacing the fixed field frame by the movie: step={step:?}");
            time.set_timestep(step);
            *paced = Some(step);
        }
        (None, Some(step)) => {
            if time.timestep() == step {
                time.set_timestep(FRAME);
            }
            *paced = None;
        }
        _ => {}
    }
}

/// Draws the movie without the field scene while a script instant black holds.
///
/// Runs in [`FieldUpdate`](crate::FieldUpdate) after movie playback while the
/// field runs. A one-shot movie counts once its first frame shows. While it
/// shows and the [`FadeLayer::FieldVm`] fade hides the scene, the field camera
/// draws only [`FIELD_MOVIE_LAYER`] and [`FieldMovieOnly`] is set, so the
/// application hides the script fade overlay.
///
/// The camera also draws only the movie while the shown movie's current camera
/// record has no usable pose, without setting [`FieldMovieOnly`]. The original
/// applies such a zero matrix as is, which collapses every model to a point;
/// all records of `setogake.cam` (field `seto1`) are zero. Otherwise the camera
/// draws the field scene and the movie.
pub(super) fn movie_show_movie_only(
    state: Res<FieldMovieState>,
    overlays: Query<&FadeOverlay>,
    mut movie_only: ResMut<FieldMovieOnly>,
    mut cameras: Query<&mut RenderLayers, With<FieldModelCamera>>,
) {
    let movie_shown = state.active.as_ref().is_some_and(|active| {
        matches!(active.playback, MoviePlayback::Once)
            && active.video_surface.is_some()
            && !active.background_pending
    });
    let scene_hidden = overlays
        .iter()
        .any(|overlay| overlay.layer == FadeLayer::FieldVm && overlay.state.hides_scene());
    let active = movie_shown && scene_hidden;
    if movie_only.active != active {
        info!("Field movie drawn without the field scene: {active}");
        movie_only.active = active;
    }
    let pose_missing = movie_shown
        && state.active.as_ref().is_some_and(|movie| {
            movie
                .camera_timeline
                .as_ref()
                .is_some_and(|timeline| !timeline.pose_usable_at(camera_sample_time(movie)))
        });
    let layers = if active || pose_missing {
        RenderLayers::layer(FIELD_MOVIE_LAYER)
    } else {
        RenderLayers::default().with(FIELD_MOVIE_LAYER)
    };
    for mut render_layers in &mut cameras {
        if *render_layers != layers {
            *render_layers = layers.clone();
        }
    }
}

/// Writes one-shot movie completion to the VM during the fixed field frame.
pub(super) fn movie_notify_completion(
    mut simulation: ResMut<FieldSimulation>,
    mut audio_commands: MessageWriter<AudioCommandMessage>,
    mut shown_frame: ResMut<FieldMovieShownFrame>,
    mut helper_state: ResMut<FieldHelperState>,
) {
    shown_frame.value = 0;
    simulation.signal(VmSignal::MovieComplete);
    helper_state.set_movie_helpers_suppressed(false);
    audio_commands.write(AudioCommandMessage::StopMovieAudio);
}

/// Counts down the hold of a completed movie's last frame and then restores normal field visuals.
///
/// Runs in the fixed field frame before the VM tick, so the frame of a
/// stopped movie stays for the two ticks after the stop and leaves in the
/// third. A field that a map jump leaves keeps the frame; the field load
/// removes it.
pub(super) fn movie_release_completed_visuals(
    mut commands: Commands,
    mut background_visibility: MessageWriter<FieldBackgroundMovieVisibilityMessage>,
    departure: Option<Res<FieldDeparture>>,
    mut state: ResMut<FieldMovieState>,
    mut field_camera: ResMut<FieldCamera>,
    mut camera_window: ResMut<FieldCameraWindow>,
    mut field_camera_query: Query<
        (Entity, &mut Transform, &mut Projection),
        With<FieldModelCamera>,
    >,
) {
    if departure.is_some_and(|departure| {
        matches!(
            *departure,
            FieldDeparture::Map { .. } | FieldDeparture::WorldFade { .. }
        )
    }) {
        return;
    }
    let Some(hold_ticks) = state
        .completed
        .as_mut()
        .map(|completed| &mut completed.hold_ticks)
    else {
        return;
    };
    if *hold_ticks > 0 {
        *hold_ticks -= 1;
        return;
    }
    restore_field_visuals(
        &mut commands,
        &mut background_visibility,
        &mut state,
        &mut field_camera,
        &mut camera_window,
        &mut field_camera_query,
    );
}

/// Removes the completed movie and restores the field camera and background tiles.
fn restore_field_visuals(
    commands: &mut Commands,
    background_visibility: &mut MessageWriter<FieldBackgroundMovieVisibilityMessage>,
    state: &mut FieldMovieState,
    field_camera: &mut FieldCamera,
    camera_window: &mut FieldCameraWindow,
    field_camera_query: &mut Query<
        (Entity, &mut Transform, &mut Projection),
        With<FieldModelCamera>,
    >,
) {
    let Some(completed_movie) = state.completed.take() else {
        return;
    };
    field_camera.set_current_position(completed_movie.normal_camera);
    camera_window.movie_center = None;
    apply_current_field_camera(field_camera, field_camera_query);
    movie_despawn_video_surface(commands, completed_movie.video_surface);
    background_visibility.write(FieldBackgroundMovieVisibilityMessage { suppressed: false });
}

/// Places the active or completed movie quad and its mask in the field camera's viewport.
///
/// Runs in [`PostUpdate`] after camera updates, so window resizes and field
/// camera viewport changes apply in the frame they happen. The movie moves by
/// the original camera-window center minus the rendered center, so it covers
/// the field part that the original view shows.
pub(super) fn movie_place_video_surfaces(
    state: Res<FieldMovieState>,
    camera_window: Option<Res<FieldCameraWindow>>,
    cameras: Query<&Camera, With<FieldModelCamera>>,
    mut materials: ResMut<Assets<MovieMaterial>>,
    mut transforms: Query<&mut Transform>,
) {
    let surfaces = [
        state
            .active
            .as_ref()
            .and_then(|active| active.video_surface.as_ref()),
        state
            .completed
            .as_ref()
            .and_then(|completed| completed.video_surface.as_ref()),
    ];
    // Frame pixels, Y down.
    let offset = camera_window.map_or(Vec2::ZERO, |window| {
        window.original - Vec2::new(window.x, window.y)
    });
    for camera in &cameras {
        for surface in surfaces.iter().flatten() {
            movie_place_video_surface(surface, camera, offset, &mut materials, &mut transforms);
        }
    }
}

/// Returns whether the active one-shot movie has reached its completion predicate.
fn active_movie_completed(active: &ActiveFieldMovie) -> bool {
    if !matches!(active.playback, MoviePlayback::Once) {
        return false;
    }

    if let Some(decoder) = &active.decoder {
        return decoder.is_finished();
    }

    match &active.camera_timeline {
        Some(timeline) => active.elapsed >= timeline.duration(),
        None => true,
    }
}

/// Moves the active movie into completed state and emits completion.
///
/// The last frame stays on screen for `hold_ticks` fixed field ticks:
/// [`STOPPED_MOVIE_HOLD_TICKS`] for a stopped movie and
/// [`COMPLETED_MOVIE_HOLD_TICKS`] for a movie that ends by itself.
fn movie_complete_active_playback(
    state: &mut FieldMovieState,
    shown_frame: &FieldMovieShownFrame,
    completion_messages: &mut MessageWriter<FieldMovieCompletionMessage>,
    hold_ticks: u8,
) {
    let Some(active) = state.active.take() else {
        return;
    };

    let decoder_finished = active
        .decoder
        .as_ref()
        .is_some_and(|decoder| decoder.is_finished());
    info!(
        "Completed field movie: movie_name={}, shown_frame={}, elapsed={:?}, decoder_finished={}",
        active.movie_name, shown_frame.value, active.elapsed, decoder_finished
    );
    state.completed = Some(CompletedFieldMovie {
        normal_camera: active.normal_camera,
        video_surface: active.video_surface,
        hold_ticks,
    });
    completion_messages.write(FieldMovieCompletionMessage);
}

/// Loaded movie decoder and audio clip.
struct LoadedMovie {
    /// Video decoder initialized from the movie WebM bytes.
    decoder: Option<MovieDecoder>,
    /// Movie audio clip, if the movie carries Vorbis audio.
    audio_clip: Option<MovieAudioClip>,
}

/// Loads the requested WebM movie data from the VFS.
fn load_movie(vfs: &VFS, movie_path: &str, audio_playback: MovieAudioPlayback) -> LoadedMovie {
    let bytes = match vfs.get(movie_path) {
        Ok(bytes) => Arc::<[u8]>::from(bytes),
        Err(error) => {
            warn!("Could not load movie file {}: {}", movie_path, error);
            return LoadedMovie {
                decoder: None,
                audio_clip: None,
            };
        }
    };

    let audio_clip = match MovieAudioClip::from_webm(bytes.clone(), audio_playback) {
        Ok(audio_clip) => audio_clip,
        Err(error) => {
            warn!("Could not open movie audio from {}: {}", movie_path, error);
            None
        }
    };

    let decoder = match MovieDecoder::open(bytes, movie_path) {
        Ok(decoder) => {
            info!(
                "Opened movie decoder: path={}, video_stream={}, size={}x{}",
                movie_path,
                decoder.metadata.video.stream_index,
                decoder.metadata.video.width,
                decoder.metadata.video.height
            );
            Some(decoder)
        }
        Err(error) => {
            warn!("Could not open movie decoder for {}: {}", movie_path, error);
            None
        }
    };

    LoadedMovie {
        decoder,
        audio_clip,
    }
}

/// Loads a movie camera timeline from the optional `.cam` filename.
fn load_movie_camera(vfs: &VFS, camera_name: Option<&str>) -> Option<MovieCameraTimeline> {
    let camera_name = camera_name?;

    let camera_path = format!("ff7/data/cd/{camera_name}");
    let camera = match vfs.get_parsed::<MovieCamera>(&camera_path) {
        Ok(camera) => camera,
        Err(error) => {
            error!(
                "Could not load movie camera file {}: {}",
                camera_path, error
            );
            return None;
        }
    };

    MovieCameraTimeline::from_camera(camera)
}

/// Returns the movie camera sample time clamped near the visible video frame.
fn camera_sample_time(active: &ActiveFieldMovie) -> Duration {
    let Some(shown_video_time) = active.shown_video_time else {
        return active.elapsed;
    };
    let Some(video_frame_duration) = active.video_frame_duration else {
        return active.elapsed;
    };

    active
        .elapsed
        .min(shown_video_time.saturating_add(video_frame_duration))
}

/// Converts field VM movie playback mode to audio playback mode.
fn movie_audio_playback(playback: &MoviePlayback) -> MovieAudioPlayback {
    match playback {
        MoviePlayback::Once => MovieAudioPlayback::Once,
        MoviePlayback::Loop => MovieAudioPlayback::Loop,
    }
}
