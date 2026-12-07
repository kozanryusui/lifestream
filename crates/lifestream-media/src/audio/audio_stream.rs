//! Symphonia stream opening for encoded audio assets.

use std::{io::Cursor, sync::Arc, time::Duration};

use anyhow::{anyhow, Result};
use symphonia::{
    core::{
        codecs::audio::{AudioDecoder, AudioDecoderOptions},
        formats::probe::Hint,
        formats::{FormatOptions, FormatReader, TrackType},
        io::MediaSourceStream,
        meta::MetadataOptions,
        units::{TimeBase, Timestamp},
    },
    default::{get_codecs, get_probe},
};

/// Runtime decoder state created from an encoded clip.
pub struct OpenedAudioStream {
    /// Format reader that yields encoded packets.
    pub format: Box<dyn FormatReader>,
    /// Codec decoder for the selected audio track.
    pub decoder: Box<dyn AudioDecoder>,
    /// Track id of the selected audio stream.
    pub track_id: u32,
    /// Time base used for packet timestamps and seeks.
    pub time_base: TimeBase,
    /// Number of channels in each decoded sample frame.
    pub channel_count: u16,
    /// Decoded sample rate in hertz.
    pub sample_rate: u32,
    /// Total playback duration reported by the selected track.
    pub total_duration: Option<Duration>,
}

/// Opens an encoded clip for runtime packet decoding.
///
/// `extension_hint` tells Symphonia which container format to expect
/// (e.g. `"wav"`, `"ogg"`), since it only sees an in-memory byte stream.
pub fn open_audio_stream(bytes: Arc<[u8]>, extension_hint: &str) -> Result<OpenedAudioStream> {
    let mut hint = Hint::new();
    // The input is already resolved by the VFS, but Symphonia still needs a
    // container hint because it only sees an in-memory byte stream here.
    hint.with_extension(extension_hint);

    let media_source = MediaSourceStream::new(Box::new(Cursor::new(bytes)), Default::default());
    let format = get_probe().probe(
        &hint,
        media_source,
        FormatOptions::default(),
        MetadataOptions::default(),
    )?;

    let (codec_params, track_id, time_base, channel_count, sample_rate, total_duration) = {
        let track = format
            .default_track(TrackType::Audio)
            .ok_or_else(|| anyhow!("audio stream does not contain an audio track"))?;
        let codec_params = track
            .codec_params
            .as_ref()
            .and_then(|codec_params| codec_params.audio())
            .ok_or_else(|| anyhow!("audio stream track does not contain audio codec parameters"))?;
        let sample_rate = codec_params
            .sample_rate
            .ok_or_else(|| anyhow!("audio stream is missing the sample rate"))?;
        let channel_count = codec_params
            .channels
            .as_ref()
            .ok_or_else(|| anyhow!("audio stream is missing channel information"))?
            .count();
        let channel_count = u16::try_from(channel_count)
            .map_err(|_| anyhow!("audio stream uses too many channels: {}", channel_count))?;
        if channel_count == 0 {
            return Err(anyhow!("audio stream uses zero channels"));
        }
        let time_base = track
            .time_base
            .or_else(|| TimeBase::try_from_recip(sample_rate))
            .ok_or_else(|| anyhow!("audio stream is missing its time base"))?;
        let total_duration = track
            .duration
            .and_then(|duration| {
                time_base.calc_time(Timestamp::new(i64::try_from(duration.get()).ok()?))
            })
            .and_then(|time| {
                let nanos = time.as_nanos();
                if nanos.is_negative() {
                    return None;
                }
                let nanos = u128::try_from(nanos).ok()?;
                let seconds = nanos / 1_000_000_000;
                let subsec_nanos = nanos % 1_000_000_000;

                Some(Duration::new(
                    u64::try_from(seconds).ok()?,
                    u32::try_from(subsec_nanos).ok()?,
                ))
            });

        (
            codec_params.clone(),
            track.id,
            time_base,
            channel_count,
            sample_rate,
            total_duration,
        )
    };

    Ok(OpenedAudioStream {
        format,
        decoder: get_codecs().make_audio_decoder(&codec_params, &AudioDecoderOptions::default())?,
        track_id,
        time_base,
        channel_count,
        sample_rate,
        total_duration,
    })
}
