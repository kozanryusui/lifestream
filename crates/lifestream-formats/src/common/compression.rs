//! Compression helpers used by multiple FF7 formats.
//!
//! FF7 uses two compression schemes across its data files:
//!
//! - **Gzip** — standard deflate compression wrapped in a gzip container.
//!   Used by KERNEL.BIN sections, CO.BIN, and individual entries within
//!   `scene.bin` blocks. Decompressed and compressed via the `flate2` crate.
//!
//! - **LZSS** — a sliding-window compression scheme using a 4096-byte ring
//!   buffer. Used by FLD field files and KERNEL2.BIN. The compressed stream
//!   starts with a 4-byte payload length, followed by control bytes that
//!   alternate between literal copies and back-references into the ring
//!   buffer. The initial write position is `0xFEE` (matching the original
//!   game's implementation).
use anyhow::{bail, ensure, Context, Result};
use binrw::BinRead;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::{Compression, GzBuilder};
use log::{debug, error};
use std::io::{Cursor, Read, Write};

/// Operating system byte of every stock gzip member: Unix.
const GZIP_OS_UNIX: u8 = 3;

/// Decompresses gzip-compressed bytes into their raw form.
///
/// # Arguments
/// * `data` - The compressed byte buffer.
/// * `uncompressed_size_hint` - A hint for the resulting output size.
///
/// # Errors
/// Returns an error if the gzip stream is invalid or incomplete.
pub fn decompress_gzip(data: &[u8], uncompressed_size_hint: usize) -> Result<Vec<u8>> {
    debug!("GZip decompressing {} bytes", data.len());
    let mut output = Vec::<u8>::with_capacity(uncompressed_size_hint);
    let mut decoder = GzDecoder::<&[u8]>::new(data);

    decoder
        .read_to_end(&mut output)
        .inspect_err(|e| error!("failed to decompress: {}", e))?;

    output.shrink_to_fit();
    debug!("decompressed to {:?} bytes", output.len(),);
    Ok(output)
}

/// Compresses bytes into a gzip member that the PC game reads.
///
/// The header has no flags and no optional fields, timestamp 0, and OS byte
/// 3; the best compression level gives the extra-flags byte 2. These are the
/// header bytes of every stock `scene.bin` and `KERNEL.BIN` member. The
/// trailer holds the CRC32 and the decompressed size.
pub fn compress_gzip(data: &[u8]) -> Result<Vec<u8>> {
    let mut encoder: GzEncoder<Vec<u8>> = GzBuilder::new()
        .mtime(0)
        .operating_system(GZIP_OS_UNIX)
        .write(Vec::new(), Compression::best());
    encoder.write_all(data)?;
    Ok(encoder.finish()?)
}

/// Returns the sections of a gzip section file: type and decompressed payload.
///
/// `KERNEL.BIN` and `WINDOW.BIN` use this framing. Each section has a
/// 6-byte header (compressed length, decompressed length, type) and a gzip
/// member. A zero compressed length ends the file. Fails when the file ends
/// inside a section, a payload does not have its stated length, or bytes
/// follow the end word.
pub fn gzip_sections(data: &[u8]) -> Result<Vec<(u16, Vec<u8>)>> {
    let mut sections = Vec::new();
    let mut offset = 0usize;
    loop {
        let word = |at: usize| -> Result<u16> {
            let bytes = data
                .get(at..at + 2)
                .context("the file ends inside a section header")?;
            Ok(u16::from_le_bytes(bytes.try_into()?))
        };
        let compressed = usize::from(word(offset)?);
        if compressed == 0 {
            ensure!(
                offset + 2 == data.len(),
                "the file has bytes after its end word"
            );
            return Ok(sections);
        }
        let decoded = usize::from(word(offset + 2)?);
        let kind = word(offset + 4)?;
        let member = data
            .get(offset + 6..offset + 6 + compressed)
            .context("a section exceeds the file")?;
        let payload = decompress_gzip(member, decoded)?;
        ensure!(
            payload.len() == decoded,
            "a section decodes to {} bytes instead of {decoded}",
            payload.len()
        );
        sections.push((kind, payload));
        offset += 6 + compressed;
    }
}

/// Writes a gzip section file from section types and payloads.
///
/// Each payload becomes a [`compress_gzip`] member behind its 6-byte
/// header, and a zero word ends the file. Fails when a payload or its
/// member exceeds the 16-bit length fields (`0xffff` bytes).
pub fn pack_gzip_sections(sections: &[(u16, &[u8])]) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    for (kind, payload) in sections {
        let member = compress_gzip(payload)?;
        let compressed =
            u16::try_from(member.len()).context("a compressed section exceeds 0xffff bytes")?;
        let decoded =
            u16::try_from(payload.len()).context("a section payload exceeds 0xffff bytes")?;
        data.extend_from_slice(&compressed.to_le_bytes());
        data.extend_from_slice(&decoded.to_le_bytes());
        data.extend_from_slice(&kind.to_le_bytes());
        data.extend_from_slice(&member);
    }
    data.extend_from_slice(&0u16.to_le_bytes());
    Ok(data)
}

/// Decompresses an LZSS-compressed byte buffer.
///
/// Rejects short headers, payload-length mismatches, empty control groups, and
/// incomplete references. A final group may end between tokens regardless of
/// the values of its remaining control bits.
pub fn decompress_lzss(data: &[u8]) -> Result<Vec<u8>> {
    let mut buffer = RingBuffer::new();
    let payload = data.get(4..).context("LZSS header requires four bytes")?;
    let declared_length = u32::read_le(&mut Cursor::new(data))?;
    ensure!(
        u64::from(declared_length) == payload.len() as u64,
        "LZSS payload length mismatch: declared {declared_length}, actual {}",
        payload.len()
    );
    let mut input = payload.iter();
    let mut output = Vec::<u8>::with_capacity(payload.len());

    debug!("LZSS decompressing {} bytes", input.len(),);

    while let Some(control_byte) = input.next() {
        for i in 0..8 {
            let Some(first) = input.next() else {
                // Shipped fields such as blackbgb leave nonzero unused control bits.
                if i == 0 {
                    bail!("LZSS control group has no tokens");
                }
                break;
            };
            if control_byte & (1 << i) != 0 {
                output.push(*first);
                buffer.write(*first);
            } else {
                let second = input.next().context("LZSS reference requires two bytes")?;
                let offset = (*first as usize) | (((*second as usize) & 0xF0) << 4);
                let length = (*second & 0xF) + 3;
                buffer.set_read_position(offset);

                // Writing each byte before the next read preserves overlapping references.
                for _ in 0..length {
                    let referenced = buffer.read();
                    output.push(referenced);
                    buffer.write(referenced);
                }
            }
        }
    }

    output.shrink_to_fit();
    debug!("decompressed to {:?} bytes", output.len(),);
    Ok(output)
}

/// Number of decoded bytes addressable by a 12-bit ring reference.
const BUFFER_LENGTH: usize = 4096;
/// A circular buffer used for the LZSS algorithm.
///
/// The buffer has a fixed length of 4096 bytes.
/// The read and write positions wrap around when they reach the end of the buffer.
#[derive(Debug)]
struct RingBuffer {
    /// Decoded bytes owned by the decompressor's circular window.
    buffer: [u8; BUFFER_LENGTH],
    /// Next read position in ring-buffer bytes, always below [`BUFFER_LENGTH`].
    position_read: usize,
    /// Next write position in ring-buffer bytes, always below [`BUFFER_LENGTH`].
    position_write: usize,
}

impl RingBuffer {
    /// Creates a new ring buffer.
    fn new() -> Self {
        Self {
            buffer: [0; BUFFER_LENGTH],
            position_read: 0,
            position_write: 0xFEE,
        }
    }

    /// Sets the read position of the ring buffer.
    /// # Arguments
    /// * `position` - The new position of the read pointer.
    fn set_read_position(&mut self, position: usize) {
        self.position_read = position % BUFFER_LENGTH;
    }

    /// Reads a byte from the ring buffer.
    /// The read position is updated and wrapped around if necessary.
    /// # Returns
    /// The byte at the read position.
    fn read(&mut self) -> u8 {
        let out = self.buffer[self.position_read];
        self.position_read = (self.position_read + 1) % BUFFER_LENGTH;
        out
    }

    /// Writes a byte to the ring buffer.
    ///
    /// The write position is updated and wrapped around if necessary.
    ///
    /// # Arguments
    ///
    /// * `input` - The byte to write.
    fn write(&mut self, input: u8) {
        self.buffer[self.position_write] = input;
        self.position_write = (self.position_write + 1) % BUFFER_LENGTH;
    }
}
