//! Custom Bevy audio decoder for encoded BGM clips.

use std::io::{Error as IoError, ErrorKind};
use std::num::{NonZeroU16, NonZeroU32};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use bevy::audio::{Decodable, SeekError, Source};
use log::{debug, error, warn};
use symphonia::core::{
    codecs::audio::AudioDecoder as SymphoniaDecoder,
    errors::Error,
    formats::{FormatReader, SeekMode, SeekTo},
    units::{Time, TimeBase},
};

use super::{
    audio_stream::{open_audio_stream, OpenedAudioStream},
    clip::BgmClip,
};

/// Frames between the position that a seek requests and its target.
///
/// A Vorbis packet decodes only together with the packet before it. Two of the
/// longest packets, of 4096 frames each, give samples up to the target.
const SEEK_PREROLL_FRAMES: u64 = 8192;

/// Creates a Bevy seek error from a decoder failure message.
fn seek_error(message: impl Into<String>) -> SeekError {
    SeekError::Other(Arc::new(IoError::other(message.into())))
}

/// Returns a nonzero channel count for the Bevy audio source contract.
fn source_channel_count(channel_count: u16) -> NonZeroU16 {
    NonZeroU16::new(channel_count).unwrap_or(NonZeroU16::MIN)
}

/// Returns a nonzero sample rate for the Bevy audio source contract.
fn source_sample_rate(sample_rate: u32) -> NonZeroU32 {
    NonZeroU32::new(sample_rate).unwrap_or(NonZeroU32::MIN)
}

/// A playback cursor over an encoded [`BgmClip`].
pub struct BgmClipDecoder {
    clip: BgmClip,
    stream: Option<DecoderStream>,
}

/// Runtime packet decode state for an active BGM source.
struct DecoderStream {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn SymphoniaDecoder>,
    track_id: u32,
    time_base: TimeBase,
    sample_buffer: Vec<f32>,
    sample_index: usize,
    discard_frames: u64,
    /// Frame of a seek whose first packet with samples is not decoded yet.
    seek_target: Option<u64>,
    /// Clip frame after the last frame moved into `sample_buffer`.
    next_frame: u64,
}

impl BgmClipDecoder {
    /// Builds a decoder for the provided clip.
    pub fn new(clip: BgmClip) -> Self {
        debug!(
            "BGM decoder created: format={:?}, sample_rate={}, channels={}, duration={:?}, loop_start={:?}",
            clip.source_format, clip.sample_rate, clip.channel_count,
            clip.total_duration, clip.loop_start_frame
        );
        let extension_hint = match &clip.source_format {
            super::clip::BgmSourceFormat::Ogg => "ogg",
            super::clip::BgmSourceFormat::Wav => "wav",
        };
        let stream = match open_audio_stream(clip.encoded_bytes.clone(), extension_hint) {
            Ok(opened_stream) => {
                debug!("BGM decoder: audio stream opened successfully");
                Some(DecoderStream::from_opened_stream(opened_stream))
            }
            Err(error) => {
                error!("Failed to open BGM stream decoder: {}", error);
                None
            }
        };

        let start_frame = clip.start_frame;
        let mut decoder = Self { clip, stream };
        if start_frame > 0 {
            if let Err(error) = decoder.seek_to_frame(start_frame) {
                warn!("BGM decoder cannot start at frame {start_frame}: {error}");
            }
        }
        decoder
    }

    /// Converts a playback position to a sample frame index.
    fn frame_index_for_position(&self, position: Duration) -> u64 {
        Self::frame_index_for_position_with_sample_rate(position, self.clip.sample_rate)
    }

    /// Converts a playback position to the nearest sample frame index for a sample rate.
    ///
    /// Positions hold whole nanoseconds, so the position of a frame lies up to
    /// one nanosecond before it; the nearest index gives that frame again.
    fn frame_index_for_position_with_sample_rate(position: Duration, sample_rate: u32) -> u64 {
        let sample_rate = u128::from(sample_rate);
        if sample_rate == 0 {
            return 0;
        }

        let frame_index = position
            .as_nanos()
            .saturating_mul(sample_rate)
            .saturating_add(500_000_000)
            .checked_div(1_000_000_000)
            .unwrap_or(u128::from(u64::MAX));

        u64::try_from(frame_index).unwrap_or(u64::MAX)
    }

    /// Converts a sample frame index to a playback duration for a sample rate.
    fn position_for_frame_index_with_sample_rate(frame_index: u64, sample_rate: u32) -> Duration {
        let sample_rate = u128::from(sample_rate);
        if sample_rate == 0 {
            return Duration::ZERO;
        }

        let nanos = u128::from(frame_index).saturating_mul(1_000_000_000) / sample_rate;
        let seconds = nanos / 1_000_000_000;
        let subsec_nanos = nanos % 1_000_000_000;

        Duration::new(
            u64::try_from(seconds).unwrap_or(u64::MAX),
            u32::try_from(subsec_nanos).unwrap_or(999_999_999),
        )
    }

    /// Converts a standard duration to Symphonia time units.
    fn symphonia_time_for_position(position: Duration) -> Time {
        let seconds = i64::try_from(position.as_secs()).unwrap_or(i64::MAX);
        Time::try_new(seconds, position.subsec_nanos()).unwrap_or(Time::MAX)
    }

    /// Converts a Symphonia time value to a standard duration.
    fn position_from_symphonia_time(time: Time) -> Duration {
        let nanos = time.as_nanos();
        if nanos.is_negative() {
            return Duration::ZERO;
        }

        let nanos = u128::try_from(nanos).unwrap_or(u128::MAX);
        let seconds = nanos / 1_000_000_000;
        let subsec_nanos = nanos % 1_000_000_000;

        Duration::new(
            u64::try_from(seconds).unwrap_or(u64::MAX),
            u32::try_from(subsec_nanos).unwrap_or(999_999_999),
        )
    }

    /// Seeks the runtime decoder to an exact sample frame.
    fn seek_to_frame(&mut self, target_frame: u64) -> Result<(), SeekError> {
        let sample_rate = self.clip.sample_rate;
        let requested_position = Self::position_for_frame_index_with_sample_rate(
            target_frame.saturating_sub(SEEK_PREROLL_FRAMES),
            sample_rate,
        );
        let Some(stream) = &mut self.stream else {
            return Err(seek_error("BGM decoder is not available"));
        };

        stream
            .format
            .seek(
                SeekMode::Accurate,
                SeekTo::Time {
                    time: Self::symphonia_time_for_position(requested_position),
                    track_id: Some(stream.track_id),
                },
            )
            .map_err(|error| seek_error(format!("Failed to seek BGM stream: {}", error)))?;
        // Seeking lands on a packet boundary before the target. Reset the codec;
        // the first packet with samples then gives the frames to discard.
        stream.decoder.reset();
        stream.sample_buffer.clear();
        stream.sample_index = 0;
        stream.discard_frames = 0;
        stream.seek_target = Some(target_frame);
        stream.next_frame = target_frame;

        Ok(())
    }

    /// Refills the interleaved sample buffer with a decoded packet.
    fn refill_sample_buffer(&mut self) -> Result<bool, SeekError> {
        loop {
            let Some(stream) = &mut self.stream else {
                warn!("BGM decoder: refill called but stream is None");
                return Ok(false);
            };

            // The frames after a loop end hold the fade-out of the track and never play.
            if let (Some(loop_start_frame), Some(loop_end_frame)) =
                (self.clip.loop_start_frame, self.clip.loop_end_frame)
            {
                if stream.next_frame >= loop_end_frame {
                    debug!(
                        "BGM decoder: reached loop end {}, looping back to frame {}",
                        loop_end_frame, loop_start_frame
                    );
                    self.seek_to_frame(loop_start_frame)?;
                    continue;
                }
            }

            let packet = match stream.format.next_packet() {
                Ok(Some(packet)) => packet,
                Ok(None) => {
                    let Some(loop_start_frame) = self.clip.loop_start_frame else {
                        debug!("BGM decoder: reached EOF, no loop point, stopping");
                        return Ok(false);
                    };

                    // Looping is owned here instead of Bevy's repeat helpers
                    // because FF7 loop points can start in the middle of a file.
                    debug!(
                        "BGM decoder: reached EOF, looping back to frame {}",
                        loop_start_frame
                    );
                    self.seek_to_frame(loop_start_frame)?;
                    continue;
                }
                Err(Error::IoError(error)) if error.kind() == ErrorKind::UnexpectedEof => {
                    error!(
                        "BGM decoder: unexpected EOF from Symphonia reader: {}",
                        error
                    );
                    return Err(seek_error(format!(
                        "Unexpected EOF while reading BGM packet: {}",
                        error
                    )));
                }
                Err(Error::DecodeError(msg)) => {
                    warn!("BGM decoder: decode error reading packet: {}", msg);
                    // A single corrupted packet is harmless but a sequence of
                    // decode errors can spin the audio thread forever, so the
                    // warning log is kept to help diagnose runaway loops.
                    continue;
                }
                Err(error) => {
                    error!("BGM decoder: fatal packet read error: {}", error);
                    return Err(seek_error(format!(
                        "Failed to read the next BGM packet: {}",
                        error
                    )));
                }
            };

            if packet.track_id != stream.track_id {
                continue;
            }

            let decoded_audio = match stream.decoder.decode(&packet) {
                Ok(audio_buffer) => audio_buffer,
                Err(Error::DecodeError(msg)) => {
                    warn!("BGM decoder: decode error on packet data: {}", msg);
                    continue;
                }
                Err(Error::ResetRequired) => {
                    error!("BGM decoder: reset required (not implemented)");
                    return Err(seek_error(
                        "BGM decoder requested a reset that is not implemented",
                    ));
                }
                Err(error) => {
                    error!("BGM decoder: fatal decode error: {}", error);
                    return Err(seek_error(format!(
                        "Failed to decode a BGM packet: {}",
                        error
                    )));
                }
            };

            stream
                .sample_buffer
                .resize(decoded_audio.samples_interleaved(), 0.0);
            decoded_audio.copy_to_slice_interleaved::<f32, _>(&mut stream.sample_buffer);
            stream.sample_index = 0;
            // The first Vorbis packet after a reset has no samples, so the count
            // starts at the timestamp of the first packet with samples.
            if !stream.sample_buffer.is_empty() {
                if let Some(target_frame) = stream.seek_target.take() {
                    let packet_frame = Self::frame_index_for_position_with_sample_rate(
                        Self::position_from_symphonia_time(
                            stream.time_base.calc_time_saturating(packet.pts),
                        ),
                        self.clip.sample_rate,
                    );
                    stream.discard_frames = target_frame.saturating_sub(packet_frame);
                }
            }
            stream.apply_discard(self.clip.channel_count);
            stream.advance_frames(self.clip.channel_count, self.clip.loop_end_frame);

            if stream.remaining_samples() > 0 {
                return Ok(true);
            }
        }
    }
}

impl DecoderStream {
    /// Builds a runtime stream from freshly opened Symphonia state.
    fn from_opened_stream(opened_stream: OpenedAudioStream) -> Self {
        Self {
            format: opened_stream.format,
            decoder: opened_stream.decoder,
            track_id: opened_stream.track_id,
            time_base: opened_stream.time_base,
            sample_buffer: Vec::new(),
            sample_index: 0,
            discard_frames: 0,
            seek_target: None,
            next_frame: 0,
        }
    }

    /// Applies the exact frame discard requested after an accurate seek.
    fn apply_discard(&mut self, channel_count: u16) {
        if self.discard_frames == 0 {
            return;
        }

        let channel_count = usize::from(channel_count);
        if channel_count == 0 {
            self.discard_frames = 0;
            return;
        }

        let available_frames = self.sample_buffer.len() / channel_count;
        let discard_frames = usize::try_from(self.discard_frames)
            .unwrap_or(available_frames)
            .min(available_frames);

        // The iterator stays sample-based for rodio, so convert the frame
        // discard count back to an interleaved sample index here.
        self.sample_index = discard_frames.saturating_mul(channel_count);
        self.discard_frames = self
            .discard_frames
            .saturating_sub(u64::try_from(discard_frames).unwrap_or(u64::MAX));
    }

    /// Counts the unread frames of the current packet and drops those at or after the loop end.
    fn advance_frames(&mut self, channel_count: u16, loop_end_frame: Option<u64>) {
        let channel_count = usize::from(channel_count).max(1);
        let mut frames = (self.remaining_samples() / channel_count) as u64;
        if let Some(loop_end_frame) = loop_end_frame {
            frames = frames.min(loop_end_frame.saturating_sub(self.next_frame));
            self.sample_buffer
                .truncate(self.sample_index + frames as usize * channel_count);
        }
        self.next_frame += frames;
    }

    /// Returns the number of unread interleaved samples in the current packet buffer.
    fn remaining_samples(&self) -> usize {
        self.sample_buffer.len().saturating_sub(self.sample_index)
    }
}

impl Iterator for BgmClipDecoder {
    type Item = f32;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let stream = self.stream.as_ref()?;

            if stream.sample_index < stream.sample_buffer.len() {
                let sample = stream.sample_buffer[stream.sample_index];
                if let Some(stream) = &mut self.stream {
                    stream.sample_index = stream.sample_index.saturating_add(1);
                }
                return Some(
                    sample * f32::from(self.clip.user_volume.load(Ordering::Relaxed)) / 100.0,
                );
            }

            match self.refill_sample_buffer() {
                Ok(true) => {}
                Ok(false) => {
                    debug!("BGM decoder iterator: returning None (source exhausted)");
                    return None;
                }
                Err(error) => {
                    error!(
                        "BGM decoder iterator: returning None after decoder failure: {}",
                        error
                    );
                    self.stream = None;
                    return None;
                }
            }
        }
    }
}

impl Source for BgmClipDecoder {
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
        // Return None so rodio does not stop playback based on metadata
        // duration, which can be inaccurate for some codecs. The iterator
        // itself returns None at true EOF.
        None
    }

    fn try_seek(&mut self, position: Duration) -> Result<(), SeekError> {
        debug!("BGM decoder: try_seek to {:?}", position);
        let mut target_frame = self.frame_index_for_position(position);

        if let Some(total_duration) = self.clip.total_duration {
            let max_frame = self.frame_index_for_position(total_duration);
            if target_frame > max_frame {
                debug!(
                    "BGM decoder: clamping seek from frame {} to {} (total_duration={:?})",
                    target_frame, max_frame, total_duration
                );
            }
            target_frame = target_frame.min(max_frame);
        }

        self.seek_to_frame(target_frame)
    }
}

impl Decodable for BgmClip {
    type Decoder = BgmClipDecoder;

    fn decoder(&self) -> Self::Decoder {
        BgmClipDecoder::new(self.clone())
    }
}
