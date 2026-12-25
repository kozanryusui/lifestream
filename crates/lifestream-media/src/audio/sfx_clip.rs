//! Sound effect clip with loop point support.
//!
//! [`SfxClip`] stores pre-decoded interleaved f32 samples and carries
//! optional loop metadata. The entire WAV is decoded at load time since
//! sound effects are short. This avoids runtime Symphonia seeking which
//! does not reliably handle looped WAV playback.
//!
//! Non-looping sounds play through the sample buffer once. Looping sounds
//! reset the read position to `loop_start_sample` when `loop_end_sample`
//! (or the end of the buffer) is reached. Playback applies
//! [`SFX_START_RAMP_SAMPLE_FRAMES`] decoded sample frames of startup ramping
//! to avoid clicks from decoded sound effects that begin away from zero.

use std::io::ErrorKind;
use std::num::{NonZeroU16, NonZeroU32};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, Result};
use bevy::{asset::Asset, audio::Decodable, audio::SeekError, audio::Source, reflect::TypePath};
use log::warn;
use symphonia::core::{codecs::audio::AudioDecoder, errors::Error};

use super::audio_stream::open_audio_stream;

/// Number of decoded sample frames used for the SFX startup ramp.
const SFX_START_RAMP_SAMPLE_FRAMES: usize = 1024;

/// Returns a nonzero channel count for the Bevy audio source contract.
fn source_channel_count(channel_count: u16) -> NonZeroU16 {
    NonZeroU16::new(channel_count).unwrap_or(NonZeroU16::MIN)
}

/// Returns a nonzero sample rate for the Bevy audio source contract.
fn source_sample_rate(sample_rate: u32) -> NonZeroU32 {
    NonZeroU32::new(sample_rate).unwrap_or(NonZeroU32::MIN)
}

/// A sound effect clip with optional loop start and end points.
///
/// The WAV is fully decoded to interleaved f32 samples at construction
/// time. Loop points are stored as indices into the interleaved sample
/// buffer (frame index * channel count).
#[derive(Asset, Debug, Clone, TypePath)]
pub struct SfxClip {
    /// Application gain in percent, shared with active decoder cursors.
    pub(super) user_volume: Arc<AtomicU8>,
    /// Pre-decoded interleaved f32 samples.
    samples: Arc<[f32]>,
    /// Number of audio channels.
    pub channel_count: u16,
    /// Sample rate in Hz.
    pub sample_rate: u32,
    /// Total clip duration.
    pub total_duration: Option<Duration>,
    /// Loop start as an index into the interleaved sample buffer.
    /// [`None`] for one-shot sounds.
    loop_start_sample: Option<usize>,
    /// Loop end as an index into the interleaved sample buffer.
    /// [`None`] means loop at the end of the buffer.
    loop_end_sample: Option<usize>,
    /// Restart period as an interleaved sample count, for clips built by [`SfxClip::repeating`].
    repeat_period_sample: Option<usize>,
    /// Release flag shared with active decoders; once set, a repeating clip plays to its end.
    released: Arc<AtomicBool>,
}

impl SfxClip {
    /// Builds a clip by fully decoding WAV bytes to interleaved f32 samples.
    ///
    /// `loop_start_frame` and `loop_end_frame` are in sample frames (not
    /// interleaved sample indices). They are converted to buffer indices
    /// internally by multiplying by the channel count. The clip is mono;
    /// several channels mix to their mean.
    pub fn from_wav_bytes(
        wav_bytes: Arc<[u8]>,
        loop_start_frame: Option<u64>,
        loop_end_frame: Option<u64>,
    ) -> Result<Self> {
        let opened = open_audio_stream(wav_bytes, "wav")?;

        let channel_count = opened.channel_count;
        let sample_rate = opened.sample_rate;
        let total_duration = opened.total_duration;

        // Decode the entire WAV to interleaved f32 samples.
        let samples = decode_all_samples(opened.format, opened.decoder, opened.track_id)?;

        // Panned playback adds the channels of a source without dividing by
        // their count, so a stereo sound plays too loud and can clip. The mean
        // of the channels keeps its volume.
        let samples: Vec<f32> = samples
            .chunks(usize::from(channel_count.max(1)))
            .map(|frame| frame.iter().sum::<f32>() / frame.len() as f32)
            .collect();
        let channel_count = 1;
        let channels = usize::from(channel_count);
        let loop_start_sample = loop_start_frame.map(|f| {
            usize::try_from(f)
                .unwrap_or(usize::MAX)
                .saturating_mul(channels)
        });
        let loop_end_sample = loop_end_frame.map(|f| {
            usize::try_from(f)
                .unwrap_or(usize::MAX)
                .saturating_mul(channels)
        });

        Ok(Self {
            user_volume: Arc::new(AtomicU8::new(100)),
            samples: Arc::from(samples),
            channel_count,
            sample_rate,
            total_duration,
            loop_start_sample,
            loop_end_sample,
            repeat_period_sample: None,
            released: Arc::new(AtomicBool::new(false)),
        })
    }

    /// Converts this clip into finite playback of its entire decoded sample buffer.
    ///
    /// Duration uses decoded sample frames and sample rate, so backend cleanup can
    /// bound playback independently of container duration metadata. Decoded samples
    /// and application gain remain shared with existing decoders.
    pub(super) fn into_one_shot(mut self) -> Self {
        self.loop_start_sample = None;
        self.loop_end_sample = None;
        let frames = self.samples.len() / usize::from(self.channel_count.max(1));
        self.total_duration =
            Duration::try_from_secs_f64(frames as f64 / f64::from(self.sample_rate.max(1))).ok();
        self
    }

    /// Converts this clip into playback that restarts it every `period` until released.
    ///
    /// Each repetition starts on a sample-exact boundary regardless of when the
    /// engine frame runs; a restart cuts the previous repetition, and a clip shorter
    /// than the period is followed by silence. After [`SfxClip::release`], the
    /// current repetition plays to the end of the clip and playback finishes.
    pub(super) fn repeating(&self, period: Duration) -> Self {
        let channels = usize::from(self.channel_count.max(1));
        let frames = (period.as_secs_f64() * f64::from(self.sample_rate.max(1))).round() as usize;
        Self {
            user_volume: self.user_volume.clone(),
            samples: self.samples.clone(),
            channel_count: self.channel_count,
            sample_rate: self.sample_rate,
            total_duration: None,
            loop_start_sample: None,
            loop_end_sample: None,
            repeat_period_sample: Some(frames.max(1).saturating_mul(channels)),
            released: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Lets a repeating clip finish its current repetition at full length.
    pub(super) fn release(&self) {
        self.released.store(true, Ordering::Relaxed);
    }

    /// Returns whether the clip loops when it reaches the end marker.
    pub fn loops(&self) -> bool {
        self.loop_start_sample.is_some()
    }
}

/// Decodes every packet from the format reader into a flat f32 sample vector.
pub(super) fn decode_all_samples(
    mut format: Box<dyn symphonia::core::formats::FormatReader>,
    mut decoder: Box<dyn AudioDecoder>,
    track_id: u32,
) -> Result<Vec<f32>> {
    let mut all_samples = Vec::new();
    let mut sample_buf = Vec::new();

    loop {
        let packet = match format.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) => break,
            Err(Error::IoError(e)) if e.kind() == ErrorKind::UnexpectedEof => break,
            Err(Error::DecodeError(msg)) => {
                warn!("SFX pre-decode: skipping corrupt packet: {}", msg);
                continue;
            }
            Err(e) => return Err(anyhow!("Failed to read SFX packet: {}", e)),
        };

        if packet.track_id != track_id {
            continue;
        }

        let decoded = match decoder.decode(&packet) {
            Ok(buf) => buf,
            Err(Error::DecodeError(msg)) => {
                warn!("SFX pre-decode: skipping decode error: {}", msg);
                continue;
            }
            Err(e) => return Err(anyhow!("Failed to decode SFX packet: {}", e)),
        };

        sample_buf.resize(decoded.samples_interleaved(), 0.0);
        decoded.copy_to_slice_interleaved::<f32, _>(&mut sample_buf);
        all_samples.extend_from_slice(&sample_buf);
    }

    Ok(all_samples)
}

/// Playback cursor over a pre-decoded [`SfxClip`].
///
/// Iterates through the interleaved sample buffer. Looping sounds
/// reset the read position to `loop_start_sample` when reaching
/// `loop_end_sample` or the end of the buffer.
pub struct SfxClipDecoder {
    /// Sound effect clip that owns the decoded sample buffer.
    clip: SfxClip,
    /// Current read position in the interleaved sample buffer.
    position: usize,
    /// Number of decoded sample frames emitted since decoder creation or seek.
    playback_frame: usize,
}

impl SfxClipDecoder {
    /// Builds a decoder for the provided clip.
    fn new(clip: SfxClip) -> Self {
        Self {
            clip,
            position: 0,
            playback_frame: 0,
        }
    }
}

impl Iterator for SfxClipDecoder {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if let Some(period) = self.clip.repeat_period_sample {
            let released = self.clip.released.load(Ordering::Relaxed);
            if !released && self.position >= period {
                self.position = 0;
            }
            if self.position >= self.clip.samples.len() {
                if released {
                    return None;
                }
                // A clip shorter than its period waits in silence for the next restart.
                self.position += 1;
                return Some(0.0);
            }
        }
        // Check loop-end boundary. When a loop end is defined, wrap
        // back to loop start before reaching it. When no explicit end
        // is set but a loop start exists, wrap at the buffer end.
        if let Some(loop_end) = self.clip.loop_end_sample {
            if self.position >= loop_end {
                self.position = self.clip.loop_start_sample.unwrap_or(0);
            }
        }

        if self.position >= self.clip.samples.len() {
            {
                let loop_start = self.clip.loop_start_sample?;
                self.position = loop_start;
            }
        }

        let channels = usize::from(self.clip.channel_count).max(1);
        let ramp = if SFX_START_RAMP_SAMPLE_FRAMES == 0
            || self.playback_frame >= SFX_START_RAMP_SAMPLE_FRAMES
        {
            1.0
        } else {
            self.playback_frame as f32 / SFX_START_RAMP_SAMPLE_FRAMES as f32
        };
        let sample = self.clip.samples[self.position] * ramp;
        self.position += 1;
        if self.position.is_multiple_of(channels) {
            self.playback_frame = self.playback_frame.saturating_add(1);
        }
        Some(sample * f32::from(self.clip.user_volume.load(Ordering::Relaxed)) / 100.0)
    }
}

impl Source for SfxClipDecoder {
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
        // Looping and repeating clips have no finite duration. Returning Some() for
        // them can cause rodio/Bevy to treat the source as finished
        // based on metadata while the iterator still yields samples.
        if self.clip.loop_start_sample.is_some() || self.clip.repeat_period_sample.is_some() {
            return None;
        }
        self.clip.total_duration
    }

    fn try_seek(&mut self, position: Duration) -> Result<(), SeekError> {
        let rate = u128::from(self.clip.sample_rate);
        if rate == 0 {
            return Ok(());
        }
        let frame = position.as_nanos().saturating_mul(rate) / 1_000_000_000;
        let frame = usize::try_from(frame).unwrap_or(usize::MAX);
        let channels = usize::from(self.clip.channel_count).max(1);
        self.position = frame.saturating_mul(channels).min(self.clip.samples.len());
        self.playback_frame = frame.min(SFX_START_RAMP_SAMPLE_FRAMES);
        Ok(())
    }
}

impl Decodable for SfxClip {
    type Decoder = SfxClipDecoder;

    fn decoder(&self) -> Self::Decoder {
        SfxClipDecoder::new(self.clone())
    }
}
