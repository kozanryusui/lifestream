//! Reads the Microsoft ADPCM format of a sound effect and counts its decoded frames.
//!
//! The format is a WAVEFORMATEX with tag 2 followed by its codec extra
//! bytes: samples per block, the coefficient count, and the coefficient
//! pairs. The game passes the format unchanged to the Windows ACM decoder,
//! so this module reads it for validation only.
//!
//! # Block layout
//!
//! A block starts with a header of 7 bytes per channel: the predictor
//! index (1 byte), the delta (2 bytes), and two samples (2 bytes each).
//! The predictor indices come first, one byte per channel. The rest of the
//! block holds two 4-bit samples per byte.

use anyhow::{ensure, Context, Result};
use binrw::BinRead;
use std::io::Cursor;

/// Microsoft ADPCM format tag.
pub const WAVE_FORMAT_ADPCM: u16 = 2;

/// Coefficient pairs of the standard Microsoft ADPCM table, used by every stock sound.
pub const STANDARD_COEFFICIENTS: [(i16, i16); 7] = [
    (256, 0),
    (512, -256),
    (0, 0),
    (192, 64),
    (240, 0),
    (460, -208),
    (392, -232),
];

/// Header bytes per channel at the start of a block.
const BLOCK_HEADER_PER_CHANNEL: usize = 7;

/// WAVEFORMATEX fields and codec extra bytes of a Microsoft ADPCM format.
#[derive(BinRead, Clone, Debug)]
#[br(little)]
struct AdpcmFormatReader {
    format_tag: u16,
    /// Audio channels.
    channels: u16,
    /// Sample frames per second.
    sample_rate: u32,
    /// Average bytes per second.
    _average_byte_rate: u32,
    /// Bytes per block.
    block_align: u16,
    bits_per_sample: u16,
    /// Byte count of the codec extra bytes.
    extra_bytes: u16,
    /// Sample frames per block.
    samples_per_block: u16,
    /// Coefficient pairs that follow.
    coefficient_count: u16,
    /// Coefficient pairs of the predictor table.
    #[br(count = coefficient_count)]
    coefficients: Vec<(i16, i16)>,
}

/// Microsoft ADPCM format of a sound.
#[derive(Clone, Debug)]
pub struct AdpcmFormat {
    /// Audio channels.
    pub channels: u16,
    /// Sample frames per second.
    pub sample_rate: u32,
    /// Bytes per block.
    pub block_align: u16,
    /// Bits per sample; 4 for Microsoft ADPCM.
    pub bits_per_sample: u16,
    /// Sample frames per full block.
    pub samples_per_block: u16,
    /// Coefficient pairs of the predictor table.
    pub coefficients: Vec<(i16, i16)>,
}

impl AdpcmFormat {
    /// Reads a format: a WAVEFORMATEX with tag 2 and its codec extra bytes.
    ///
    /// Fails when the tag is not 2, the bytes are short, or `cbSize` does
    /// not equal the size of the extra bytes that the coefficient count needs.
    pub fn from_bytes(format: &[u8]) -> Result<Self> {
        let reader = AdpcmFormatReader::read(&mut Cursor::new(format))
            .context("the ADPCM format is short")?;
        ensure!(
            reader.format_tag == WAVE_FORMAT_ADPCM,
            "format tag {} is not Microsoft ADPCM (2)",
            reader.format_tag
        );
        let extra = 4 + 4 * usize::from(reader.coefficient_count);
        ensure!(
            usize::from(reader.extra_bytes) == extra && format.len() == 18 + extra,
            "cbSize {} and the format length {} do not match {} coefficient pairs",
            reader.extra_bytes,
            format.len(),
            reader.coefficient_count
        );
        Ok(Self {
            channels: reader.channels,
            sample_rate: reader.sample_rate,
            block_align: reader.block_align,
            bits_per_sample: reader.bits_per_sample,
            samples_per_block: reader.samples_per_block,
            coefficients: reader.coefficients,
        })
    }

    /// Returns the header bytes at the start of each block: 7 per channel.
    pub fn block_header(&self) -> usize {
        BLOCK_HEADER_PER_CHANNEL * usize::from(self.channels)
    }

    /// Returns the sample frames that a block of `bytes` bytes decodes to.
    ///
    /// The header holds two frames; each further byte holds two 4-bit
    /// samples. Returns `None` when the block is shorter than its header
    /// or the format has no channels.
    pub fn block_frames(&self, bytes: usize) -> Option<usize> {
        let channels = usize::from(self.channels);
        let samples = bytes.checked_sub(self.block_header())?.checked_mul(2)?;
        Some(samples.checked_div(channels)? + 2)
    }

    /// Returns the sample frames that `data_length` bytes of encoded data decode to.
    ///
    /// A final partial block counts with its own frames. Returns `None`
    /// when the block size is 0, a block is shorter than its header, or
    /// the count exceeds `u32`.
    pub fn frames(&self, data_length: usize) -> Option<u32> {
        let block = usize::from(self.block_align);
        let full = data_length.checked_div(block)?;
        let rest = data_length % block;
        let mut frames = full.checked_mul(self.block_frames(block)?)?;
        if rest > 0 {
            frames = frames.checked_add(self.block_frames(rest)?)?;
        }
        u32::try_from(frames).ok()
    }

    /// Returns the predictor index of every block of `data` that is out of the coefficient table, with its block index.
    pub fn bad_predictors(&self, data: &[u8]) -> Vec<(usize, u8)> {
        let block = usize::from(self.block_align).max(1);
        let channels = usize::from(self.channels);
        data.chunks(block)
            .enumerate()
            .flat_map(|(index, chunk)| {
                chunk
                    .iter()
                    .take(channels)
                    .filter(|predictor| usize::from(**predictor) >= self.coefficients.len())
                    .map(move |predictor| (index, *predictor))
            })
            .collect()
    }
}
