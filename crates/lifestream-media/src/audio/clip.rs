//! Encoded background music clip data.

use std::sync::atomic::AtomicU8;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use bevy::{asset::Asset, reflect::TypePath};
use lifestream_formats::media::{OggVorbisInfo, WavInfo};

use super::audio_stream::open_audio_stream;
use super::sfx_clip::decode_all_samples;

/// An encoded BGM source format supported by the shared audio backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BgmSourceFormat {
    /// OGG container with Vorbis audio data.
    Ogg,
    /// WAV container with FF7 ADPCM audio data; the clip holds it as PCM.
    Wav,
}

/// An encoded background music clip plus the metadata needed for playback control.
#[derive(Asset, Debug, Clone, TypePath)]
pub struct BgmClip {
    /// Application gain in percent, updated by the audio consumer for all decoders.
    pub(super) user_volume: Arc<AtomicU8>,
    /// Encoded audio file bytes stored in memory.
    ///
    /// Keeping the compressed bytes avoids the startup delay and memory cost of
    /// pre-decoding the whole track to PCM before playback starts.
    pub encoded_bytes: Arc<[u8]>,
    /// Original encoded source format.
    pub source_format: BgmSourceFormat,
    /// Number of channels per sample frame.
    pub channel_count: u16,
    /// Sample rate in Hertz.
    pub sample_rate: u32,
    /// Total clip duration if the container reports it.
    pub total_duration: Option<Duration>,
    /// Optional loop start in sample frames.
    pub loop_start_frame: Option<u64>,
    /// Frame after the last looped frame; absent clips loop at the end of the stream.
    ///
    /// Tracks can hold a fade-out after this frame, which a looping playback never reaches.
    pub loop_end_frame: Option<u64>,
    /// Sample frame where playback starts; `0` plays from the beginning.
    pub start_frame: u64,
}

impl BgmClip {
    /// Builds a clip from encoded bytes and probes the metadata needed for playback.
    pub fn from_encoded_bytes(
        encoded_bytes: Arc<[u8]>,
        source_format: BgmSourceFormat,
    ) -> Result<Self> {
        // A track loops only when its file states a loop.
        let track_loop = match source_format {
            BgmSourceFormat::Ogg => OggVorbisInfo::from_bytes(&encoded_bytes)?.track_loop()?,
            BgmSourceFormat::Wav => WavInfo::from_bytes(&encoded_bytes)?.track_loop(),
        };

        let encoded_bytes = match source_format {
            BgmSourceFormat::Ogg => encoded_bytes,
            BgmSourceFormat::Wav => pcm_wav(encoded_bytes)?,
        };
        let (channel_count, sample_rate, total_duration) =
            probe_audio_stream(encoded_bytes.clone(), &source_format)?;

        Ok(Self {
            user_volume: Arc::new(AtomicU8::new(100)),
            encoded_bytes,
            source_format,
            channel_count,
            sample_rate,
            total_duration,
            loop_start_frame: track_loop.map(|track_loop| track_loop.start),
            loop_end_frame: track_loop.map(|track_loop| track_loop.end),
            start_frame: 0,
        })
    }

    /// Returns the size of the encoded audio file in bytes.
    pub fn encoded_byte_len(&self) -> usize {
        self.encoded_bytes.len()
    }
}

/// Returns a WAV file with the audio of `wav` as 16-bit PCM.
///
/// Symphonia seeks to a wrong position in ADPCM data, so a loop or a resume
/// needs PCM data. The longest music WAV has 31 seconds.
fn pcm_wav(wav: Arc<[u8]>) -> Result<Arc<[u8]>> {
    let stream = open_audio_stream(wav, "wav")?;
    let (channels, sample_rate) = (stream.channel_count, stream.sample_rate);
    let samples = decode_all_samples(stream.format, stream.decoder, stream.track_id)?;
    let block = channels.saturating_mul(2);
    let length = u32::try_from(samples.len().saturating_mul(2))?;

    let mut pcm = Vec::with_capacity(44 + samples.len() * 2);
    pcm.extend_from_slice(b"RIFF");
    pcm.extend_from_slice(&length.saturating_add(36).to_le_bytes());
    pcm.extend_from_slice(b"WAVEfmt ");
    pcm.extend_from_slice(&16u32.to_le_bytes());
    pcm.extend_from_slice(&1u16.to_le_bytes());
    pcm.extend_from_slice(&channels.to_le_bytes());
    pcm.extend_from_slice(&sample_rate.to_le_bytes());
    pcm.extend_from_slice(&sample_rate.saturating_mul(u32::from(block)).to_le_bytes());
    pcm.extend_from_slice(&block.to_le_bytes());
    pcm.extend_from_slice(&16u16.to_le_bytes());
    pcm.extend_from_slice(b"data");
    pcm.extend_from_slice(&length.to_le_bytes());
    for sample in samples {
        // The conversion to an integer clamps to the range of the type.
        pcm.extend_from_slice(&((sample * 32768.0) as i16).to_le_bytes());
    }
    Ok(pcm.into())
}

/// Probes an encoded clip and returns the stream properties needed for [`BgmClip`].
fn probe_audio_stream(
    bytes: Arc<[u8]>,
    source_format: &BgmSourceFormat,
) -> Result<(u16, u32, Option<Duration>)> {
    let extension_hint = match source_format {
        BgmSourceFormat::Ogg => "ogg",
        BgmSourceFormat::Wav => "wav",
    };
    let opened_stream = open_audio_stream(bytes, extension_hint)?;

    // The clip stores these values eagerly so the Bevy source can report them
    // without reopening the container just to answer metadata queries.
    Ok((
        opened_stream.channel_count,
        opened_stream.sample_rate,
        opened_stream.total_duration,
    ))
}
