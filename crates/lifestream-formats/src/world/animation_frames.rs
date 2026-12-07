//! Reads and writes `wm.ta` without loss: the animation timing, the legacy frame images, and the copied event directory.
//!
//! [`WorldTextureAnimations`](super::WorldTextureAnimations) is the consumer
//! view that the runtime reads. This module covers every byte, so that the
//! file can be rebuilt from typed values.
//!
//! # Layout
//!
//! | Part | Content |
//! | --- | --- |
//! | Header | `u32` sequence count |
//! | Descriptors | Per sequence: `u32` file offset of the first frame, `u16` frame stride `0x210`, `u8` frame count, `u8` clock divisor |
//! | Gap | 16 zero bytes |
//! | Frames | Per frame: `u32` block length `0x20c`, `u16` VRAM X in 16-bit words, `u16` VRAM Y in rows, `u16` width 8, `u16` height 32, 512 bytes of 4-bit indexes, `u32` zero |
//! | Directory | `[u16; 2]` records: a copy of the first event directory records of `wm0.ev` |
//!
//! The sequences follow each other without gaps. The PC executable reads
//! only the count, frame counts, and divisors; the frame images are a legacy
//! payload.

use anyhow::{ensure, Context, Result};
use binrw::{BinRead, BinWrite};
use std::io::Cursor;
use std::num::NonZeroU8;

/// Bytes between the descriptors and the first frame.
const GAP_BYTES: usize = 16;
/// Bytes of a frame record.
const FRAME_STRIDE: u16 = 0x210;
/// Byte length of the image block of a frame: header and pixels.
const IMAGE_BLOCK: u32 = 0x20c;
/// Image width in 16-bit VRAM words; four 4-bit pixels fill a word.
const WIDTH_WORDS: u16 = 8;
/// Image height in rows.
const HEIGHT: u16 = 32;
/// Bytes of the 4-bit indexes of a frame: 32 by 32 pixels, two per byte.
pub const FRAME_PIXEL_BYTES: usize = 512;

/// Holds a sequence of legacy frames with its timing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacyFrameSequence {
    /// Timer callbacks per frame.
    pub clock_divisor: NonZeroU8,
    /// Destination VRAM X of every frame, in 16-bit words.
    pub vram_x: u16,
    /// Destination VRAM Y of every frame, in rows.
    pub vram_y: u16,
    /// Frames of 32 by 32 4-bit palette indexes, row after row, low nibble first; 1 to 255 frames.
    pub frames: Vec<[u8; FRAME_PIXEL_BYTES]>,
}

/// Holds every value of `wm.ta`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorldTextureAnimationFile {
    /// Sequences in descriptor order.
    pub sequences: Vec<LegacyFrameSequence>,
    /// Event key and code word index of each copied event directory record.
    pub event_directory: Vec<[u16; 2]>,
}

/// Describes a sequence in the descriptor table.
#[derive(BinRead, BinWrite)]
struct Descriptor {
    /// File offset of the first frame.
    offset: u32,
    /// Bytes per frame record.
    stride: u16,
    /// Frames of the sequence.
    frame_count: u8,
    /// Timer callbacks per frame.
    clock_divisor: u8,
}

/// Describes a frame record.
#[derive(BinRead, BinWrite)]
struct Frame {
    /// Byte length of the image block.
    length: u32,
    /// Destination VRAM X in 16-bit words.
    x: u16,
    /// Destination VRAM Y in rows.
    y: u16,
    /// Width in 16-bit words.
    width: u16,
    /// Height in rows.
    height: u16,
    /// 4-bit indexes.
    pixels: [u8; FRAME_PIXEL_BYTES],
    /// Trailing word.
    trailer: u32,
}

impl WorldTextureAnimationFile {
    /// Reads the file and checks every derived value.
    ///
    /// Fails when a byte differs from the layout that [`Self::to_bytes`] writes.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let mut reader = Cursor::new(bytes);
        let count = u32::read_le(&mut reader).context("wm.ta count")?;
        let mut descriptors = Vec::new();
        for _ in 0..count {
            descriptors.push(Descriptor::read_le(&mut reader).context("wm.ta descriptor")?);
        }
        let gap = <[u8; GAP_BYTES]>::read_le(&mut reader).context("wm.ta gap")?;
        ensure!(gap.iter().all(|byte| *byte == 0), "the wm.ta gap is not 0");
        let mut sequences = Vec::with_capacity(descriptors.len());
        for (index, descriptor) in descriptors.iter().enumerate() {
            ensure!(
                u64::from(descriptor.offset) == reader.position(),
                "wm.ta sequence {index} does not follow the previous one"
            );
            ensure!(
                descriptor.stride == FRAME_STRIDE,
                "wm.ta sequence {index} frame stride is not {FRAME_STRIDE:#x}"
            );
            let clock_divisor = NonZeroU8::new(descriptor.clock_divisor)
                .with_context(|| format!("wm.ta sequence {index} has a zero divisor"))?;
            ensure!(
                descriptor.frame_count > 0,
                "wm.ta sequence {index} has no frames"
            );
            let mut frames = Vec::with_capacity(usize::from(descriptor.frame_count));
            let mut position = None;
            for frame_index in 0..descriptor.frame_count {
                let frame = Frame::read_le(&mut reader)
                    .with_context(|| format!("wm.ta sequence {index} frame {frame_index}"))?;
                ensure!(
                    frame.length == IMAGE_BLOCK
                        && frame.width == WIDTH_WORDS
                        && frame.height == HEIGHT
                        && frame.trailer == 0,
                    "wm.ta sequence {index} frame {frame_index} is not a 32 by 32 4-bit image"
                );
                let found = (frame.x, frame.y);
                ensure!(
                    position.is_none_or(|first| first == found),
                    "wm.ta sequence {index} frames use different VRAM positions"
                );
                position = Some(found);
                frames.push(frame.pixels);
            }
            let (vram_x, vram_y) = position.unwrap_or_default();
            sequences.push(LegacyFrameSequence {
                clock_divisor,
                vram_x,
                vram_y,
                frames,
            });
        }
        let start = usize::try_from(reader.position())?;
        let rest = bytes.get(start..).unwrap_or_default();
        ensure!(
            rest.len() % 4 == 0,
            "the wm.ta event directory copy is not a whole number of records"
        );
        let event_directory = rest
            .chunks_exact(4)
            .map(|record| {
                let key = u16::from_le_bytes([record[0], record[1]]);
                let word = u16::from_le_bytes([record[2], record[3]]);
                [key, word]
            })
            .collect();
        Ok(Self {
            sequences,
            event_directory,
        })
    }

    /// Returns the file bytes.
    ///
    /// Fails when a sequence has no frames or more than 255 frames.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut writer = Cursor::new(Vec::new());
        let count = u32::try_from(self.sequences.len()).context("too many wm.ta sequences")?;
        count.write_le(&mut writer)?;
        let mut offset = 4 + 8 * self.sequences.len() + GAP_BYTES;
        for (index, sequence) in self.sequences.iter().enumerate() {
            let frame_count = u8::try_from(sequence.frames.len())
                .ok()
                .filter(|count| *count > 0)
                .with_context(|| format!("wm.ta sequence {index} needs 1 to 255 frames"))?;
            Descriptor {
                offset: u32::try_from(offset)?,
                stride: FRAME_STRIDE,
                frame_count,
                clock_divisor: sequence.clock_divisor.get(),
            }
            .write_le(&mut writer)?;
            offset += sequence.frames.len() * usize::from(FRAME_STRIDE);
        }
        [0u8; GAP_BYTES].write_le(&mut writer)?;
        for sequence in &self.sequences {
            for pixels in &sequence.frames {
                Frame {
                    length: IMAGE_BLOCK,
                    x: sequence.vram_x,
                    y: sequence.vram_y,
                    width: WIDTH_WORDS,
                    height: HEIGHT,
                    pixels: *pixels,
                    trailer: 0,
                }
                .write_le(&mut writer)?;
            }
        }
        for record in &self.event_directory {
            record.write_le(&mut writer)?;
        }
        Ok(writer.into_inner())
    }
}
