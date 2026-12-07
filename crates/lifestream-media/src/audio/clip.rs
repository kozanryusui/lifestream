//! Encoded background music clip data.

use std::sync::atomic::AtomicU8;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use bevy::{asset::Asset, reflect::TypePath};
use lifestream_formats::media::{OggVorbisInfo, TrackLoop};

use super::audio_stream::open_audio_stream;

/// An encoded BGM source format supported by the shared audio backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BgmSourceFormat {
    /// OGG container with Vorbis audio data.
    Ogg,
    /// WAV container with FF7 ADPCM audio data.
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
        let (channel_count, sample_rate, total_duration) =
            probe_audio_stream(encoded_bytes.clone(), &source_format)?;

        // WAV field music loops from the beginning. OGG files loop only when
        // their Vorbis comments state a loop start.
        let (loop_start_frame, loop_end_frame) = match source_format {
            BgmSourceFormat::Ogg => {
                match OggVorbisInfo::from_bytes(&encoded_bytes)?.track_loop()? {
                    Some(TrackLoop { start, end }) => (Some(start), Some(end)),
                    None => (None, None),
                }
            }
            BgmSourceFormat::Wav => (Some(0), None),
        };

        Ok(Self {
            user_volume: Arc::new(AtomicU8::new(100)),
            encoded_bytes,
            source_format,
            channel_count,
            sample_rate,
            total_duration,
            loop_start_frame,
            loop_end_frame,
            start_frame: 0,
        })
    }

    /// Returns the size of the encoded audio file in bytes.
    pub fn encoded_byte_len(&self) -> usize {
        self.encoded_bytes.len()
    }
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
