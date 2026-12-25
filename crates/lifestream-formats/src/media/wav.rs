//! Reads the format, length, and loop of a RIFF/WAVE file.
//!
//! The reader walks the RIFF chunks and keeps the `fmt `, `fact`, `data`,
//! and `smpl` values that the music player and the sound effect compiler
//! use. It does not decode audio.
//! The player accepts format tags 1 (PCM) and 2 (Microsoft ADPCM) and loops
//! a track with a `smpl` chunk from its first loop's start to its end. A track
//! without a loop plays once.

use super::TrackLoop;

use anyhow::{ensure, Context, Result};
use binrw::BinRead;
use std::io::Cursor;
use std::ops::Range;

/// Format and loop of a WAVE file.
#[derive(Clone, Debug)]
pub struct WavInfo {
    /// Format tag: 1 for PCM, 2 for Microsoft ADPCM.
    pub format: u16,
    /// Audio channels.
    pub channels: u16,
    /// Sample frames per second.
    pub sample_rate: u32,
    /// Sample frames per channel, from the `fact` chunk or the PCM data length.
    pub frames: Option<u32>,
    /// First loop of the `smpl` chunk: start frame and last frame.
    pub sampler_loop: Option<(u32, u32)>,
    /// Body of the `fmt ` chunk: the WAVEFORMATEX with its codec extra bytes.
    pub fmt_chunk: Vec<u8>,
    /// Byte range of the `data` chunk body in the file.
    pub data: Range<usize>,
}

impl WavInfo {
    /// Reads the chunks of a WAVE file.
    ///
    /// Fails when the RIFF structure is malformed or `fmt ` or `data` is missing.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        ensure!(
            bytes.get(..4) == Some(b"RIFF") && bytes.get(8..12) == Some(b"WAVE"),
            "the file is not RIFF/WAVE"
        );
        let mut offset = 12;
        let mut format = None;
        let mut fmt_chunk = Vec::new();
        let mut fact = None;
        let mut data = None;
        let mut sampler_loop = None;
        while offset + 8 <= bytes.len() {
            let mut header = Cursor::new(&bytes[offset..offset + 8]);
            let id = <[u8; 4]>::read_le(&mut header)?;
            let length = u32::read_le(&mut header)? as usize;
            let body = bytes
                .get(offset + 8..offset + 8 + length)
                .with_context(|| format!("chunk at {offset:#x} exceeds the file"))?;
            let mut reader = Cursor::new(body);
            match &id {
                b"fmt " => {
                    let tag = u16::read_le(&mut reader).context("short fmt chunk")?;
                    let channels = u16::read_le(&mut reader).context("short fmt chunk")?;
                    let rate = u32::read_le(&mut reader).context("short fmt chunk")?;
                    let _bytes_per_second = u32::read_le(&mut reader).context("short fmt chunk")?;
                    let block_align = u16::read_le(&mut reader).context("short fmt chunk")?;
                    format = Some((tag, channels, rate, block_align));
                    fmt_chunk = body.to_vec();
                }
                b"fact" => fact = Some(u32::read_le(&mut reader).context("short fact chunk")?),
                b"data" => data = Some(offset + 8..offset + 8 + length),
                b"smpl" => {
                    // The loop count is at 0x1c; the first loop's start and end are at 0x2c and 0x30.
                    reader.set_position(0x1c);
                    let loops = u32::read_le(&mut reader).context("short smpl chunk")?;
                    if loops > 0 {
                        reader.set_position(0x2c);
                        let start = u32::read_le(&mut reader).context("short smpl loop")?;
                        let end = u32::read_le(&mut reader).context("short smpl loop")?;
                        sampler_loop = Some((start, end));
                    }
                }
                _ => {}
            }
            // Chunks are padded to an even length.
            offset += 8 + length + length % 2;
        }
        let (format, channels, sample_rate, block_align) =
            format.context("the file has no fmt chunk")?;
        let data = data.context("the file has no data chunk")?;
        let data_length = data.len();
        let frames = match (fact, format) {
            (Some(frames), _) => Some(frames),
            (None, 1) if block_align > 0 => {
                u32::try_from(data_length / usize::from(block_align)).ok()
            }
            _ => None,
        };
        Ok(Self {
            format,
            channels,
            sample_rate,
            frames,
            sampler_loop,
            fmt_chunk,
            data,
        })
    }
}

impl WavInfo {
    /// Returns the loop of the track as the music player reads it, or `None`
    /// for a track that plays once.
    ///
    /// The player goes back to the start at the stored last frame, so this
    /// frame does not play.
    pub fn track_loop(&self) -> Option<TrackLoop> {
        self.sampler_loop
            .map(|(start, last)| TrackLoop {
                start: u64::from(start),
                end: u64::from(last),
            })
            .filter(|track_loop| track_loop.start < track_loop.end)
    }

    /// Checks that the music player can play the track: PCM or Microsoft
    /// ADPCM, and a loop inside the track.
    pub fn validate(&self) -> Result<()> {
        ensure!(
            matches!(self.format, 1 | 2),
            "format tag {} is not PCM (1) or Microsoft ADPCM (2)",
            self.format
        );
        if let (Some((start, end)), Some(frames)) = (self.sampler_loop, self.frames) {
            ensure!(
                start <= end && end < frames,
                "the smpl loop {start} to {end} does not fit the {frames} frames of the track"
            );
        }
        Ok(())
    }
}
