//! Parser for the FF7 sound effect atlas (`audio.fmt` + `audio.dat`).
//!
//! The game stores all sound effects in two files under `sound/`:
//!
//! - **audio.fmt** — A flat array of 750 entries. Each entry contains a
//!   24-byte header followed by a WAVEFORMATEX structure and optional
//!   codec-specific extra data (ADPCM coefficients).
//!
//! - **audio.dat** — Raw concatenated audio data. Each entry in audio.fmt
//!   specifies an offset and length into this file.
//!
//! Sound IDs are 1-based (1..=750). Unused slots have a format tag of
//! `0xCDCD` and zero data length.
//!
//! ## Entry layout in audio.fmt
//!
//! | Offset | Size | Field |
//! |--------|------|-------|
//! | 0x00 | 4 | data_length — byte count of audio data in audio.dat |
//! | 0x04 | 4 | data_offset — byte offset into audio.dat |
//! | 0x08 | 4 | loop_flag — 0 = one-shot, 1 = looping |
//! | 0x0C | 4 | _padding (always 0) |
//! | 0x10 | 4 | loop_start — loop start in decoded PCM bytes |
//! | 0x14 | 4 | loop_end — loop end in decoded PCM bytes |
//! | 0x18 | 18 | WAVEFORMATEX header |
//! | 0x2A | cb_size | ADPCM extra data (coefficients) |
//!
//! The WAVEFORMATEX structure is the standard Microsoft format:
//!
//! | Offset | Size | Field |
//! |--------|------|-------|
//! | 0x00 | 2 | format_tag (2 = MS-ADPCM) |
//! | 0x02 | 2 | channels |
//! | 0x04 | 4 | sample_rate |
//! | 0x08 | 4 | avg_bytes_per_sec |
//! | 0x0C | 2 | block_align |
//! | 0x0E | 2 | bits_per_sample |
//! | 0x10 | 2 | cb_size — byte count of extra data |
//!
use super::adpcm::{AdpcmFormat, WAVE_FORMAT_ADPCM};
use crate::Parsable;

use anyhow::{bail, ensure, Context, Result};
use binrw::BinWrite;
use log::debug;
use std::io::{Cursor, Read, Seek, SeekFrom, Write};

/// Total number of sound effect slots in audio.fmt.
pub const SOUND_SLOTS: usize = 750;

/// Size of the per-entry header before the WAVEFORMATEX data.
const HEADER_SIZE: usize = 24;

/// Size of the WAVEFORMATEX structure (without extra data).
const WAVEFORMATEX_SIZE: usize = 18;

/// Sound effect entry from `audio.fmt`.
///
/// Contains the location and format metadata for a single sound. The raw
/// audio bytes live in audio.dat at [`data_offset`](SoundEntry::data_offset)
/// and can be retrieved via [`SoundAtlas::read_wav`].
#[derive(Debug)]
pub struct SoundEntry {
    /// Byte count of the audio data in audio.dat.
    pub data_length: u32,
    /// Byte offset into audio.dat where this sound's data begins.
    pub data_offset: u32,
    /// Whether this sound loops during playback.
    pub loops: bool,
    /// Loop start position in decoded PCM bytes (0 if non-looping).
    pub loop_start: u32,
    /// Loop end position in decoded PCM bytes (0 if non-looping).
    pub loop_end: u32,
    /// Number of audio channels (1 = mono, 2 = stereo).
    pub channels: u16,
    /// Sample rate in Hz (typically 44100).
    pub sample_rate: u32,
    /// WAVEFORMATEX bytes with the codec extra bytes, as in a WAV `fmt ` chunk.
    pub format: Vec<u8>,
}

/// Loop region of a sound in decoded PCM bytes.
///
/// The bytes are frames times 2 times the channel count, because the game
/// decodes to 16-bit PCM.
#[derive(Clone, Copy, Debug)]
pub struct SoundLoop {
    /// First looped byte of the decoded PCM data.
    pub start: u32,
    /// End of the loop in decoded PCM bytes.
    pub end: u32,
}

/// Sound of a slot for [`SoundAtlas::write`].
#[derive(Clone, Debug)]
pub struct SoundSource {
    /// WAVEFORMATEX bytes with the codec extra bytes, as in a WAV `fmt ` chunk.
    ///
    /// A Microsoft ADPCM format (tag 2) carries exactly `cbSize` extra
    /// bytes; another format carries none, because the reader of
    /// `audio.fmt` reads the extra bytes only for tag 2.
    pub format: Vec<u8>,
    /// Encoded audio bytes for `audio.dat`.
    pub data: Vec<u8>,
    /// Loop region; `None` for a one-shot sound.
    pub sound_loop: Option<SoundLoop>,
}

/// Header of an `audio.fmt` entry before the WAVEFORMATEX.
#[derive(BinWrite)]
#[bw(little)]
struct EntryHeader {
    /// Byte count of the audio data.
    data_length: u32,
    /// Byte offset of the audio data in `audio.dat`.
    data_offset: u32,
    /// 1 for a looping sound, 0 for a one-shot sound.
    loop_flag: u32,
    /// Reserved word, 0 in every stock entry.
    reserved: u32,
    /// Loop start in decoded PCM bytes.
    loop_start: u32,
    /// Loop end in decoded PCM bytes.
    loop_end: u32,
}

/// Collection of all 750 sound effect entries from `audio.fmt`.
///
/// Provides lookup by 1-based sound ID and WAV construction from audio.dat.
#[derive(Debug)]
pub struct SoundAtlas {
    /// Entries indexed by 0-based position. `None` for unused slots.
    entries: Vec<Option<SoundEntry>>,
}

impl SoundAtlas {
    /// Returns the entry for a 1-based sound ID, or `None` if the slot is
    /// unused or the ID is out of range.
    pub fn get(&self, id: u16) -> Option<&SoundEntry> {
        if id == 0 {
            return None;
        }
        self.entries.get((id - 1) as usize).and_then(Option::as_ref)
    }

    /// Iterates the populated entries with their 1-based sound IDs, in ID order.
    pub fn entries(&self) -> impl Iterator<Item = (u16, &SoundEntry)> {
        self.entries
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| {
                let id = u16::try_from(index + 1).ok()?;
                Some((id, entry.as_ref()?))
            })
    }

    /// Returns the number of populated (non-empty) entries.
    pub fn len(&self) -> usize {
        self.entries.iter().filter(|e| e.is_some()).count()
    }

    /// Returns true if the atlas contains no populated entries.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Writes `audio.fmt` and `audio.dat` from the sounds of the 750 slots in sound ID order.
    ///
    /// The audio data follows in slot order without gaps, so the data
    /// offsets derive. An unused slot (`None`) gets the stock form: length
    /// 0, the running data offset, zero loop words, and a WAVEFORMATEX
    /// filled with `0xcd`. Returns `(audio.fmt, audio.dat)`.
    ///
    /// Fails when the slot count is not [`SOUND_SLOTS`], a format is
    /// shorter than a WAVEFORMATEX, its extra bytes disagree with its
    /// format tag and `cbSize`, or the audio data exceeds 4 GiB.
    pub fn write(sounds: &[Option<SoundSource>]) -> Result<(Vec<u8>, Vec<u8>)> {
        ensure!(
            sounds.len() == SOUND_SLOTS,
            "the atlas needs {SOUND_SLOTS} slots, not {}",
            sounds.len()
        );
        let mut fmt = Cursor::new(Vec::new());
        let mut dat = Vec::new();
        for (index, sound) in sounds.iter().enumerate() {
            let id = index + 1;
            let data_offset = u32::try_from(dat.len()).context("audio.dat exceeds 4 GiB")?;
            let Some(sound) = sound else {
                EntryHeader {
                    data_length: 0,
                    data_offset,
                    loop_flag: 0,
                    reserved: 0,
                    loop_start: 0,
                    loop_end: 0,
                }
                .write(&mut fmt)?;
                fmt.write_all(&[0xcd; WAVEFORMATEX_SIZE])?;
                continue;
            };
            let header = sound
                .format
                .get(..WAVEFORMATEX_SIZE)
                .with_context(|| format!("sound {id}: the format is shorter than 18 bytes"))?;
            let format_tag = u16::from_le_bytes([header[0], header[1]]);
            let cb_size = usize::from(u16::from_le_bytes([header[16], header[17]]));
            let extra = match format_tag {
                WAVE_FORMAT_ADPCM => cb_size,
                _ => 0,
            };
            ensure!(
                sound.format.len() == WAVEFORMATEX_SIZE + extra,
                "sound {id}: format tag {format_tag:#x} needs {extra} extra format bytes, not {}",
                sound.format.len() - WAVEFORMATEX_SIZE
            );
            let (loop_flag, loop_start, loop_end) = match &sound.sound_loop {
                Some(sound_loop) => (1, sound_loop.start, sound_loop.end),
                None => (0, 0, 0),
            };
            EntryHeader {
                data_length: u32::try_from(sound.data.len())
                    .with_context(|| format!("sound {id}: the audio data exceeds 4 GiB"))?,
                data_offset,
                loop_flag,
                reserved: 0,
                loop_start,
                loop_end,
            }
            .write(&mut fmt)?;
            fmt.write_all(&sound.format)?;
            dat.extend_from_slice(&sound.data);
        }
        u32::try_from(dat.len()).context("audio.dat exceeds 4 GiB")?;
        Ok((fmt.into_inner(), dat))
    }

    /// Returns the sounds of the 750 slots with their audio data from `audio.dat`, for [`SoundAtlas::write`].
    ///
    /// Fails when an entry's data range exceeds `dat`.
    pub fn sources(&self, dat: &[u8]) -> Result<Vec<Option<SoundSource>>> {
        self.entries
            .iter()
            .enumerate()
            .map(|(index, entry)| {
                let Some(entry) = entry else {
                    return Ok(None);
                };
                let start = entry.data_offset as usize;
                let data = dat
                    .get(start..start + entry.data_length as usize)
                    .with_context(|| format!("sound {}: the data exceeds audio.dat", index + 1))?;
                Ok(Some(SoundSource {
                    format: entry.format.clone(),
                    data: data.to_vec(),
                    sound_loop: entry.loops.then_some(SoundLoop {
                        start: entry.loop_start,
                        end: entry.loop_end,
                    }),
                }))
            })
            .collect()
    }

    /// Reads the raw audio data for `id` from `dat_reader` and wraps it in
    /// a complete WAV file that can be decoded by any standard audio player.
    ///
    /// The WAV contains:
    /// - RIFF header
    /// - "fmt " chunk with the original WAVEFORMATEX (including ADPCM
    ///   coefficients when present)
    /// - "fact" chunk with the decoded sample count
    /// - "data" chunk with the raw audio bytes from audio.dat
    pub fn read_wav<R: Read + Seek>(&self, id: u16, dat_reader: &mut R) -> Result<Vec<u8>> {
        let entry = match self.get(id) {
            Some(e) => e,
            None => bail!("sound ID {} is unused or out of range", id),
        };
        if entry.data_length == 0 {
            bail!("sound ID {} has zero-length data", id);
        }

        // Read raw audio data from audio.dat.
        dat_reader.seek(SeekFrom::Start(entry.data_offset as u64))?;
        let mut audio_data = vec![0u8; entry.data_length as usize];
        dat_reader.read_exact(&mut audio_data)?;

        // Build WAV file in memory.
        let fmt_chunk_size = entry.format.len() as u32;
        // "fact" chunk: 4 bytes chunk id + 4 bytes size + 4 bytes sample count.
        let fact_chunk_size: u32 = 4;
        // Total RIFF payload: "WAVE" + fmt chunk + fact chunk + data chunk.
        let riff_payload =
            4 + (8 + fmt_chunk_size) + (8 + fact_chunk_size) + (8 + entry.data_length);

        let total_size =
            12 + (8 + fmt_chunk_size) + (8 + fact_chunk_size) + (8 + entry.data_length);
        let mut wav = Vec::with_capacity(total_size as usize);

        // RIFF header.
        wav.write_all(b"RIFF")?;
        wav.write_all(&riff_payload.to_le_bytes())?;
        wav.write_all(b"WAVE")?;

        // fmt chunk.
        wav.write_all(b"fmt ")?;
        wav.write_all(&fmt_chunk_size.to_le_bytes())?;
        wav.write_all(&entry.format)?;

        // fact chunk — decoded sample count.
        // For ADPCM the decoder needs to know the total number of samples.
        wav.write_all(b"fact")?;
        wav.write_all(&fact_chunk_size.to_le_bytes())?;
        let sample_count = AdpcmFormat::from_bytes(&entry.format)
            .ok()
            .and_then(|format| format.frames(entry.data_length as usize))
            .unwrap_or(0);
        wav.write_all(&sample_count.to_le_bytes())?;

        // data chunk.
        wav.write_all(b"data")?;
        wav.write_all(&entry.data_length.to_le_bytes())?;
        wav.write_all(&audio_data)?;

        Ok(wav)
    }
}

impl Parsable for SoundAtlas {
    fn is_supported_file_name(filename: &str) -> bool {
        filename.eq_ignore_ascii_case("audio.fmt")
    }

    fn from_reader<R: Read + Seek>(reader: &mut R) -> Result<Self> {
        let mut entries = Vec::with_capacity(SOUND_SLOTS);

        for i in 0..SOUND_SLOTS {
            // Read the 24-byte header.
            let mut header_buf = [0u8; HEADER_SIZE];
            reader.read_exact(&mut header_buf)?;

            let data_length =
                u32::from_le_bytes([header_buf[0], header_buf[1], header_buf[2], header_buf[3]]);
            let data_offset =
                u32::from_le_bytes([header_buf[4], header_buf[5], header_buf[6], header_buf[7]]);
            let loop_flag =
                u32::from_le_bytes([header_buf[8], header_buf[9], header_buf[10], header_buf[11]]);
            // header_buf[12..16] is unused padding.
            let loop_start = u32::from_le_bytes([
                header_buf[16],
                header_buf[17],
                header_buf[18],
                header_buf[19],
            ]);
            let loop_end = u32::from_le_bytes([
                header_buf[20],
                header_buf[21],
                header_buf[22],
                header_buf[23],
            ]);

            // Read the 18-byte WAVEFORMATEX.
            let mut wfx_buf = [0u8; WAVEFORMATEX_SIZE];
            reader.read_exact(&mut wfx_buf)?;

            let format_tag = u16::from_le_bytes([wfx_buf[0], wfx_buf[1]]);
            let channels = u16::from_le_bytes([wfx_buf[2], wfx_buf[3]]);
            let sample_rate = u32::from_le_bytes([wfx_buf[4], wfx_buf[5], wfx_buf[6], wfx_buf[7]]);
            let cb_size = u16::from_le_bytes([wfx_buf[16], wfx_buf[17]]);

            // Read codec-specific extra data (ADPCM coefficients).
            let extra_size = if format_tag == WAVE_FORMAT_ADPCM {
                cb_size as usize
            } else {
                0
            };

            let mut extra_buf = vec![0u8; extra_size];
            if extra_size > 0 {
                reader.read_exact(&mut extra_buf)?;
            }

            // Skip unused slots.
            if format_tag != WAVE_FORMAT_ADPCM || data_length == 0 {
                entries.push(None);
                continue;
            }

            // Assemble full WAVEFORMATEX blob (header + extra data).
            let mut format = Vec::with_capacity(WAVEFORMATEX_SIZE + extra_size);
            format.extend_from_slice(&wfx_buf);
            format.extend_from_slice(&extra_buf);

            entries.push(Some(SoundEntry {
                data_length,
                data_offset,
                loops: loop_flag != 0,
                loop_start,
                loop_end,
                channels,
                sample_rate,
                format,
            }));

            debug!(
                "sound entry {}: {} bytes at offset {}, {}Hz {}ch{}",
                i + 1,
                data_length,
                data_offset,
                sample_rate,
                channels,
                if loop_flag != 0 { " (loop)" } else { "" }
            );
        }

        let populated = entries.iter().filter(|e| e.is_some()).count();
        debug!(
            "loaded {} sound entries from audio.fmt ({} slots total)",
            populated, SOUND_SLOTS
        );

        Ok(SoundAtlas { entries })
    }
}
