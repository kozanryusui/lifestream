//! Movie audio clip decoding lives here.
//!
//! Field movie loading sends shared WebM bytes to the audio system. This
//! module owns the Bevy audio asset, the Symphonia movie-audio reader, and the
//! audio-owned entity state used to stop or replace active movie audio.

use std::{
    io::{Cursor, ErrorKind},
    num::{NonZeroU16, NonZeroU32},
    sync::{
        atomic::{AtomicU8, Ordering},
        Arc,
    },
    time::Duration,
};

use anyhow::{anyhow, Result};
use bevy::{
    asset::Asset,
    audio::{AudioPlayer, AudioSink, Decodable, PlaybackSettings, SeekError, Source, Volume},
    prelude::*,
    reflect::TypePath,
};
use log::{error, warn};
use symphonia::{
    core::{
        codecs::{
            audio::{
                well_known::CODEC_ID_VORBIS, AudioDecoder as SymphoniaDecoder, AudioDecoderOptions,
            },
            CodecParameters,
        },
        errors::Error,
        formats::probe::Hint,
        formats::{FormatOptions, FormatReader},
        io::{MediaSourceStream, ReadOnlySource},
        meta::MetadataOptions,
    },
    default::{get_codecs, get_probe},
};

/// Returns a nonzero channel count for the Bevy audio source contract.
fn source_channel_count(channel_count: u16) -> NonZeroU16 {
    NonZeroU16::new(channel_count).unwrap_or(NonZeroU16::MIN)
}

/// Returns a nonzero sample rate for the Bevy audio source contract.
fn source_sample_rate(sample_rate: u32) -> NonZeroU32 {
    NonZeroU32::new(sample_rate).unwrap_or(NonZeroU32::MIN)
}

/// Playback behavior for movie audio at end of stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MovieAudioPlayback {
    /// Stop playback when the selected audio track ends.
    Once,
    /// Restart the WebM reader when the selected audio track ends.
    Loop,
}

/// Movie WebM audio ready for Bevy playback.
#[derive(Asset, Clone, Debug, TypePath)]
pub struct MovieAudioClip {
    /// Shared movie WebM bytes loaded by the field movie runtime.
    bytes: Arc<[u8]>,
    /// Number of decoded audio channels.
    channel_count: u16,
    /// Decoded sample rate in hertz.
    sample_rate: u32,
    /// End-of-stream behavior for the selected audio track.
    playback: MovieAudioPlayback,
    /// Application sound-effect volume in percent, shared with the playing decoder.
    ///
    /// The original sets the movie sound buffer volume from the sound-effect
    /// volume when the movie starts.
    pub(super) user_volume: Arc<AtomicU8>,
}

impl MovieAudioClip {
    /// Builds a movie audio clip from WebM bytes when a Vorbis audio track exists.
    pub fn from_webm(bytes: Arc<[u8]>, playback: MovieAudioPlayback) -> Result<Option<Self>> {
        let Some(opened) = open_movie_audio_stream(bytes.clone())? else {
            return Ok(None);
        };

        Ok(Some(Self {
            bytes,
            channel_count: opened.channel_count,
            sample_rate: opened.sample_rate,
            playback,
            user_volume: Arc::new(AtomicU8::new(100)),
        }))
    }
}

/// Playback clock of the active movie audio.
///
/// [`update_movie_audio_clock`] writes it every frame in
/// [`AudioUpdateSystems`](super::AudioUpdateSystems). Field movie playback
/// reads it after that set to time the video and movie camera by the audio
/// position, so the picture and the movie frame counter stay in step with
/// the sound.
#[derive(Resource, Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum MovieAudioClock {
    /// No movie audio plays.
    #[default]
    Stopped,
    /// Movie audio is requested, but its audio sink has not started yet.
    Starting,
    /// Movie audio plays.
    Playing {
        /// Audio output time since the start of the clip.
        position: Duration,
    },
}

/// Marker for the entity that owns active movie audio playback.
#[derive(Component, Debug)]
pub(crate) struct MovieAudioPlaybackMarker;

/// Active movie audio playback owned by the shared audio system.
#[derive(Resource, Default, Debug)]
pub(crate) struct MovieAudioState {
    /// Entity and clip handle for currently playing movie audio.
    active: Option<ActiveMovieAudio>,
    /// Whether the movie scene holds its audio paused, for example under a battle.
    ///
    /// [`AudioCommandMessage::PauseMovieAudio`](super::AudioCommandMessage::PauseMovieAudio)
    /// sets it; it stays set for later movie audio until a release.
    pub(crate) held: bool,
    /// Whether a release still has to resume the movie audio sink.
    release_pending: bool,
}

impl MovieAudioState {
    /// Holds or releases the movie audio.
    pub(crate) fn hold(&mut self, held: bool) {
        self.release_pending = self.held && !held;
        self.held = held;
    }

    /// Returns whether `entity` plays the held movie audio.
    pub(crate) fn holds(&self, entity: Entity) -> bool {
        self.held
            && self
                .active
                .as_ref()
                .is_some_and(|active| active.entity == entity)
    }
}

/// Audio-owned state for a spawned movie audio player.
#[derive(Debug)]
struct ActiveMovieAudio {
    /// Entity that owns the Bevy audio player and sink.
    entity: Entity,
    /// Asset handle removed when playback stops.
    clip: Handle<MovieAudioClip>,
}

/// Starts movie audio at the sound-effect volume, replacing any active movie audio.
pub(crate) fn play_movie_audio(
    commands: &mut Commands,
    clips: &mut Assets<MovieAudioClip>,
    state: &mut MovieAudioState,
    clip: MovieAudioClip,
) {
    stop_movie_audio(commands, clips, state);

    let handle = clips.add(clip);
    let entity = commands
        .spawn((
            MovieAudioPlaybackMarker,
            AudioPlayer(handle.clone()),
            PlaybackSettings::ONCE.with_volume(Volume::Linear(1.0)),
        ))
        .id();
    state.active = Some(ActiveMovieAudio {
        entity,
        clip: handle,
    });
}

/// Stops active movie audio and releases its clip asset.
pub(crate) fn stop_movie_audio(
    commands: &mut Commands,
    clips: &mut Assets<MovieAudioClip>,
    state: &mut MovieAudioState,
) {
    let Some(active) = state.active.take() else {
        return;
    };

    commands.entity(active.entity).despawn();
    clips.remove(&active.clip);
}

/// Removes finished one-shot movie audio playback.
pub(crate) fn cleanup_finished_movie_audio(
    mut commands: Commands,
    mut clips: ResMut<Assets<MovieAudioClip>>,
    mut state: ResMut<MovieAudioState>,
    sinks: Query<&AudioSink, With<MovieAudioPlaybackMarker>>,
) {
    let Some(active) = &state.active else {
        return;
    };
    let Ok(sink) = sinks.get(active.entity) else {
        return;
    };

    if !sink.empty() {
        return;
    }

    stop_movie_audio(&mut commands, &mut clips, &mut state);
}

/// Pauses the movie audio sink while the movie scene holds it and resumes it
/// once on release.
///
/// Runs in [`Update`] after the global audio pause, so a held movie stays
/// paused, including a sink that starts while held.
pub(crate) fn apply_movie_audio_hold(
    mut state: ResMut<MovieAudioState>,
    sinks: Query<&AudioSink, With<MovieAudioPlaybackMarker>>,
) {
    let Some(sink) = state
        .active
        .as_ref()
        .and_then(|active| sinks.get(active.entity).ok())
    else {
        return;
    };
    if state.held {
        if !sink.is_paused() {
            sink.pause();
        }
    } else if state.release_pending {
        sink.play();
        state.release_pending = false;
    }
}

/// Updates [`MovieAudioClock`] from the active movie audio sink.
///
/// Runs in [`Update`] after audio commands and finished-clip cleanup, so the
/// clock reports [`MovieAudioClock::Starting`] in the frame that requests
/// movie audio and [`MovieAudioClock::Stopped`] in the frame that stops it.
pub(crate) fn update_movie_audio_clock(
    state: Res<MovieAudioState>,
    sinks: Query<&AudioSink, With<MovieAudioPlaybackMarker>>,
    mut clock: ResMut<MovieAudioClock>,
) {
    let next = match &state.active {
        None => MovieAudioClock::Stopped,
        Some(active) => match sinks.get(active.entity) {
            Ok(sink) => MovieAudioClock::Playing {
                position: sink.position(),
            },
            Err(_) => MovieAudioClock::Starting,
        },
    };
    clock.set_if_neq(next);
}

/// Playback cursor for a [`MovieAudioClip`].
pub struct MovieAudioDecoder {
    /// Clip data and playback mode used by this source.
    clip: MovieAudioClip,
    /// Symphonia WebM reader and Vorbis decoder for the active playback cursor.
    stream: Option<MovieAudioStream>,
    /// Interleaved decoded sample buffer for the current packet.
    sample_buffer: Vec<f32>,
    /// Current interleaved sample index inside [`MovieAudioDecoder::sample_buffer`].
    sample_index: usize,
}

impl MovieAudioDecoder {
    /// Builds a decoder for the provided movie audio clip.
    fn new(clip: MovieAudioClip) -> Self {
        let stream = match open_movie_audio_stream(clip.bytes.clone()) {
            Ok(stream) => stream.map(|opened| opened.stream),
            Err(error) => {
                error!("Could not initialize movie audio stream: {error}");
                None
            }
        };

        Self {
            clip,
            stream,
            sample_buffer: Vec::new(),
            sample_index: 0,
        }
    }

    /// Refills the decoded sample buffer from the next movie audio packet.
    fn refill_sample_buffer(&mut self) -> bool {
        let mut restarted = false;

        loop {
            let Some(stream) = &mut self.stream else {
                return false;
            };

            let packet = match stream.format.next_packet() {
                Ok(Some(packet)) => packet,
                Ok(None) => {
                    if self.restart_after_end_of_stream(&mut restarted) {
                        continue;
                    } else {
                        return false;
                    }
                }
                Err(Error::IoError(error)) if error.kind() == ErrorKind::UnexpectedEof => {
                    if self.restart_after_end_of_stream(&mut restarted) {
                        continue;
                    } else {
                        return false;
                    }
                }
                Err(Error::DecodeError(error)) => {
                    warn!("Skipping movie audio packet after read error: {error}");
                    continue;
                }
                Err(error) => {
                    error!("Stopping movie audio after packet read error: {error}");
                    self.stream = None;
                    return false;
                }
            };

            if packet.track_id != stream.track_id {
                continue;
            }

            let decoded_audio = match stream.decoder.decode(&packet) {
                Ok(decoded_audio) => decoded_audio,
                Err(Error::DecodeError(error)) => {
                    warn!("Skipping movie audio packet after decode error: {error}");
                    continue;
                }
                Err(error) => {
                    error!("Stopping movie audio after decode error: {error}");
                    self.stream = None;
                    return false;
                }
            };

            self.sample_buffer
                .resize(decoded_audio.samples_interleaved(), 0.0);
            decoded_audio.copy_to_slice_interleaved::<f32, _>(&mut self.sample_buffer);
            self.sample_index = 0;
            if !self.sample_buffer.is_empty() {
                return true;
            }
        }
    }

    /// Restarts looped movie audio after the stream ends.
    fn restart_after_end_of_stream(&mut self, restarted: &mut bool) -> bool {
        if self.clip.playback != MovieAudioPlayback::Loop || *restarted {
            return false;
        }

        match open_movie_audio_stream(self.clip.bytes.clone()) {
            Ok(Some(opened)) => {
                self.stream = Some(opened.stream);
                self.sample_buffer.clear();
                self.sample_index = 0;
                *restarted = true;
                true
            }
            Ok(None) => {
                error!("Movie audio loop restart found no Vorbis audio track");
                self.stream = None;
                false
            }
            Err(error) => {
                error!("Could not restart movie audio stream: {error}");
                self.stream = None;
                false
            }
        }
    }
}

impl Iterator for MovieAudioDecoder {
    type Item = f32;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let Some(sample) = self.sample_buffer.get(self.sample_index) {
                self.sample_index = self.sample_index.saturating_add(1);
                return Some(
                    sample * f32::from(self.clip.user_volume.load(Ordering::Relaxed)) / 100.0,
                );
            }

            if !self.refill_sample_buffer() {
                return None;
            }
        }
    }
}

impl Source for MovieAudioDecoder {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> NonZeroU16 {
        source_channel_count(self.clip.channel_count)
    }

    fn sample_rate(&self) -> NonZeroU32 {
        source_sample_rate(self.clip.sample_rate)
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }

    fn try_seek(&mut self, _position: Duration) -> Result<(), SeekError> {
        self.stream = match open_movie_audio_stream(self.clip.bytes.clone()) {
            Ok(stream) => stream.map(|opened| opened.stream),
            Err(error) => {
                error!("Could not seek movie audio stream: {error}");
                None
            }
        };
        self.sample_buffer.clear();
        self.sample_index = 0;
        Ok(())
    }
}

impl Decodable for MovieAudioClip {
    type Decoder = MovieAudioDecoder;

    fn decoder(&self) -> Self::Decoder {
        MovieAudioDecoder::new(self.clone())
    }
}

/// Opened Symphonia movie audio state plus the Bevy source metadata.
struct OpenedMovieAudioStream {
    /// Runtime packet reader and decoder.
    stream: MovieAudioStream,
    /// Decoded channel count for the Bevy [`Source`] contract.
    channel_count: u16,
    /// Decoded sample rate in hertz for the Bevy [`Source`] contract.
    sample_rate: u32,
}

/// Runtime Symphonia stream state for one movie audio cursor.
struct MovieAudioStream {
    /// WebM format reader that yields interleaved movie packets.
    format: Box<dyn FormatReader>,
    /// Vorbis decoder for the selected audio track.
    decoder: Box<dyn SymphoniaDecoder>,
    /// Track id selected for movie audio packets.
    track_id: u32,
}

/// Opens the movie WebM bytes and selects the Vorbis audio track, if present.
fn open_movie_audio_stream(bytes: Arc<[u8]>) -> Result<Option<OpenedMovieAudioStream>> {
    let mut hint = Hint::new();
    hint.with_extension("webm");

    let media_source = MediaSourceStream::new(
        Box::new(ReadOnlySource::new(Cursor::new(bytes))),
        Default::default(),
    );
    let format = get_probe().probe(
        &hint,
        media_source,
        FormatOptions::default(),
        MetadataOptions::default(),
    )?;

    let Some((track, codec_params)) = format
        .tracks()
        .iter()
        .filter_map(|track| {
            let codec_params = track.codec_params.as_ref()?;
            let CodecParameters::Audio(audio_params) = codec_params else {
                return None;
            };

            if audio_params.codec == CODEC_ID_VORBIS {
                Some((track, audio_params))
            } else {
                None
            }
        })
        .next()
    else {
        return Ok(None);
    };

    let sample_rate = codec_params
        .sample_rate
        .ok_or_else(|| anyhow!("Movie Vorbis audio did not report a sample rate"))?;
    let channels = track
        .codec_params
        .as_ref()
        .and_then(|codec_params| codec_params.audio())
        .and_then(|codec_params| codec_params.channels.as_ref())
        .ok_or_else(|| anyhow!("Movie Vorbis audio did not report channels"))?;
    let channel_count = u16::try_from(channels.count())
        .map_err(|error| anyhow!("Movie Vorbis channel count is invalid: {error}"))?;
    if channel_count == 0 {
        return Err(anyhow!("Movie Vorbis audio uses zero channels"));
    }

    let codec_params = codec_params.clone();
    let track_id = track.id;
    let decoder =
        get_codecs().make_audio_decoder(&codec_params, &AudioDecoderOptions::default())?;

    Ok(Some(OpenedMovieAudioStream {
        stream: MovieAudioStream {
            format,
            decoder,
            track_id,
        },
        channel_count,
        sample_rate,
    }))
}
