//! Reads the stream properties and loop comments of an Ogg Vorbis file.
//!
//! The reader walks the Ogg pages, reads the Vorbis identification and
//! comment headers, and takes the sample-frame count from the granule
//! position of the last page. It does not decode audio.
//!
//! # Loop comments
//!
//! The music player reads `LOOPSTART=` or `LoopStart=` as the loop start,
//! `LOOPLENGTH=` as the loop length, and `LoopEnd=` as the loop end, all in
//! sample frames per channel. Without a length or end, the loop ends at the
//! last frame.

use anyhow::{bail, ensure, Context, Result};
use binrw::BinRead;
use std::io::Cursor;
use std::mem;

/// Header of an Ogg page before its segment table.
#[derive(BinRead)]
#[br(little, magic = b"OggS")]
struct PageHeader {
    /// Stream structure version; always 0.
    version: u8,
    /// Continuation, first-page, and last-page flags.
    _flags: u8,
    /// Absolute granule position: for Vorbis, the sample frames decoded at the page end.
    granule: u64,
    /// Serial number of the logical stream.
    _serial: u32,
    /// Page sequence number.
    _sequence: u32,
    /// Page checksum.
    _checksum: u32,
    /// Entries of the segment table.
    segments: u8,
}

/// Stream properties and comments of an Ogg Vorbis file.
#[derive(Clone, Debug)]
pub struct OggVorbisInfo {
    /// Audio channels.
    pub channels: u8,
    /// Sample frames per second.
    pub sample_rate: u32,
    /// Decoded sample frames per channel.
    pub frames: u64,
    /// Comments as `(key, value)` pairs in file order.
    pub comments: Vec<(String, String)>,
}

/// Loop of a track in sample frames per channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrackLoop {
    /// First frame of the loop.
    pub start: u64,
    /// Frame after the last frame of the loop.
    pub end: u64,
}

impl OggVorbisInfo {
    /// Reads the properties of an Ogg Vorbis file.
    ///
    /// Fails when the pages or the first two Vorbis headers are malformed.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let mut cursor = Cursor::new(bytes);
        let mut packets: Vec<Vec<u8>> = Vec::new();
        let mut current = Vec::new();
        let mut frames = 0;
        while (cursor.position() as usize) < bytes.len() {
            let page = PageHeader::read(&mut cursor).context("Ogg page header")?;
            ensure!(
                page.version == 0,
                "unsupported Ogg page version {}",
                page.version
            );
            let start = cursor.position() as usize;
            let table = bytes
                .get(start..start + usize::from(page.segments))
                .context("Ogg segment table exceeds the file")?;
            let mut offset = start + table.len();
            for lacing in table {
                let segment = bytes
                    .get(offset..offset + usize::from(*lacing))
                    .context("Ogg segment exceeds the file")?;
                offset += segment.len();
                // Only the header packets are kept; audio packets are counted by the granule.
                if packets.len() < 2 {
                    current.extend_from_slice(segment);
                    if *lacing < 255 {
                        packets.push(mem::take(&mut current));
                    }
                }
            }
            if page.granule != u64::MAX {
                frames = page.granule;
            }
            cursor.set_position(offset as u64);
        }
        let identification = packets.first().context("Ogg file without Vorbis headers")?;
        ensure!(
            identification.get(..7) == Some(b"\x01vorbis"),
            "the first Ogg packet is not a Vorbis identification header"
        );
        let channels = *identification
            .get(11)
            .context("short Vorbis identification header")?;
        let rate = identification
            .get(12..16)
            .context("short Vorbis identification header")?;
        let sample_rate = u32::from_le_bytes([rate[0], rate[1], rate[2], rate[3]]);
        let comment = packets
            .get(1)
            .context("Ogg file without a Vorbis comment header")?;
        ensure!(
            comment.get(..7) == Some(b"\x03vorbis"),
            "the second Ogg packet is not a Vorbis comment header"
        );
        let mut reader = Cursor::new(comment.get(7..).unwrap_or_default());
        let vendor = u32::read_le(&mut reader).context("Vorbis vendor length")?;
        reader.set_position(4 + u64::from(vendor));
        let count = u32::read_le(&mut reader).context("Vorbis comment count")?;
        let mut comments = Vec::new();
        for _ in 0..count {
            let length = u32::read_le(&mut reader).context("Vorbis comment length")? as usize;
            let start = reader.position() as usize;
            let text = reader
                .get_ref()
                .get(start..start + length)
                .context("Vorbis comment exceeds its header")?;
            reader.set_position((start + length) as u64);
            let text = String::from_utf8_lossy(text);
            match text.split_once('=') {
                Some((key, value)) => comments.push((key.to_string(), value.to_string())),
                None => bail!("Vorbis comment `{text}` has no `=`"),
            }
        }
        Ok(Self {
            channels,
            sample_rate,
            frames,
            comments,
        })
    }

    /// Returns the loop of the track as the music player reads it, or `None` for a track without a loop start.
    ///
    /// Fails when a loop value is not a number or the loop is empty.
    pub fn track_loop(&self) -> Result<Option<TrackLoop>> {
        let value = |keys: &[&str]| -> Result<Option<u64>> {
            match self
                .comments
                .iter()
                .find(|(key, _)| keys.contains(&key.as_str()))
            {
                Some((key, value)) => {
                    Ok(Some(value.trim().parse().with_context(|| {
                        format!("`{key}` is not a frame number")
                    })?))
                }
                None => Ok(None),
            }
        };
        let Some(start) = value(&["LOOPSTART", "LoopStart"])? else {
            return Ok(None);
        };
        let end = match (value(&["LOOPLENGTH"])?, value(&["LoopEnd"])?) {
            (Some(length), _) => start.saturating_add(length),
            (None, Some(end)) => end,
            (None, None) => self.frames,
        };
        // The player clamps an end beyond the last frame.
        let end = end.min(self.frames);
        ensure!(
            start < end,
            "the loop starts at frame {start}, at or after its end {end}"
        );
        Ok(Some(TrackLoop { start, end }))
    }
}
