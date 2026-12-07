//! Shared color and pixel format helpers for FF7 texture data.
//!
//! This module provides the building blocks for all texture and background
//! handling in the formats crate:
//!
//! - [`Color`] — a single pixel in BGRA channel order (the native byte order
//!   used by FF7 texture files). Includes helpers for converting from 16-bit
//!   BGR555 and RGB555 packed formats.
//!
//! - [`PixelFormat`] — an enum describing how pixel bytes are stored. Used as
//!   a discriminant when reading TEX files and FLD background textures.
//!
//! - [`PixelData`] — wraps a raw byte buffer together with its pixel format.
//!   Provides validation, indexed pixel expansion, and conversion to
//!   [`RgbaImage`] via [`PixelData::decode_rgba`].
//!
//! - [`RgbaImage`] — decoded RGBA8 pixel data with validated dimensions.
//!
//! - [`PixelDataError`] — error type for conversion and validation failures.
//!
//! # Channel order convention
//!
//! On-disk data and the [`Color`] struct use **BGRA** order. The
//! [`PixelData::decode_rgba`] method swaps channels to **RGBA** order.
use binrw::{BinRead, BinWrite};
use std::error::Error;
use std::fmt::{Display, Formatter};

/// A color stored in BGRA channel order.
#[derive(BinRead, BinWrite, Debug, Default, Clone, Copy, Eq, PartialEq)]
pub struct Color {
    /// Blue channel.
    pub b: u8,
    /// Green channel.
    pub g: u8,
    /// Red channel.
    pub r: u8,
    /// Alpha channel.
    pub a: u8,
}

impl Color {
    /// Converts a 16-bit BGR555 pixel to BGRA8888.
    pub fn from_bgr555(data: u16) -> Self {
        if data == 0 {
            return Color {
                r: 0,
                g: 0,
                b: 0,
                a: 0,
            };
        }

        let b = data & 31;
        let g = (data >> 6) & 31;
        let r = (data >> 11) & 31;

        Color {
            r: ((r << 3) + (r >> 2)) as u8,
            g: ((g << 3) + (g >> 2)) as u8,
            b: ((b << 3) + (b >> 2)) as u8,
            a: 255,
        }
    }

    /// Converts a 16-bit RGB555 pixel to BGRA8888.
    pub fn from_rgb555(data: u16) -> Self {
        if data == 0 {
            return Color {
                r: 0,
                g: 0,
                b: 0,
                a: 0,
            };
        }

        let r = data & 31;
        let g = (data >> 5) & 31;
        let b = (data >> 10) & 31;

        Color {
            r: ((r << 3) + (r >> 2)) as u8,
            g: ((g << 3) + (g >> 2)) as u8,
            b: ((b << 3) + (b >> 2)) as u8,
            a: 255,
        }
    }
}

/// Pixel storage formats used in FF7 texture data.
#[derive(BinRead, BinWrite, Default, Debug, Clone, Copy, PartialEq, Eq)]
#[brw(repr(u16))]
pub enum PixelFormat {
    /// 4-bit paletted pixels packed two per byte.
    PalettedHalfWidth = 0,
    /// 8-bit paletted pixels stored one per byte.
    Paletted = 1,
    /// 16-bit BGR555 pixels.
    BGR555 = 2,
    /// 24-bit BGR888 pixels.
    BGR888 = 3,
    /// 32-bit BGRA8888 pixels.
    #[default]
    BGRA8888 = 4,
}

impl PixelFormat {
    /// Returns the number of bytes required for `pixel_count` pixels.
    pub fn required_space(pixel_count: usize, format: &PixelFormat) -> usize {
        match format {
            PixelFormat::PalettedHalfWidth => pixel_count.div_ceil(2),
            PixelFormat::Paletted => pixel_count,
            PixelFormat::BGR555 => match pixel_count.checked_mul(2) {
                Some(required_space) => required_space,
                None => usize::MAX,
            },
            PixelFormat::BGR888 => match pixel_count.checked_mul(3) {
                Some(required_space) => required_space,
                None => usize::MAX,
            },
            PixelFormat::BGRA8888 => match pixel_count.checked_mul(4) {
                Some(required_space) => required_space,
                None => usize::MAX,
            },
        }
    }
}

/// Error type used for pixel buffer validation and conversion failures.
#[derive(Debug, Clone, Eq, PartialEq)]
pub enum PixelDataError {
    /// Integer overflow occurred during size calculations.
    SizeOverflow {
        /// Width used in the calculation.
        width: usize,
        /// Height used in the calculation.
        height: usize,
        /// Pixel format used in the calculation.
        format: PixelFormat,
    },
    /// The provided byte buffer does not match the expected size.
    InvalidBufferLength {
        /// Pixel format used for validation.
        format: PixelFormat,
        /// Expected number of bytes.
        expected: usize,
        /// Actual number of bytes.
        actual: usize,
    },
    /// Palette data is required for indexed formats but was not provided.
    MissingPalette {
        /// Pixel format that requires a palette.
        format: PixelFormat,
    },
    /// Palette index is out of range.
    PaletteIndexOutOfRange {
        /// Palette index that was requested by the pixel data.
        index: usize,
        /// Number of colors in the provided palette.
        palette_len: usize,
    },
}

impl Display for PixelDataError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            PixelDataError::SizeOverflow {
                width,
                height,
                format,
            } => write!(
                f,
                "pixel size overflow for dimensions ({}, {}) in format {:?}",
                width, height, format
            ),
            PixelDataError::InvalidBufferLength {
                format,
                expected,
                actual,
            } => write!(
                f,
                "invalid pixel buffer length for {:?}: expected {}, got {}",
                format, expected, actual
            ),
            PixelDataError::MissingPalette { format } => {
                write!(f, "missing palette for indexed format {:?}", format)
            }
            PixelDataError::PaletteIndexOutOfRange { index, palette_len } => write!(
                f,
                "palette index {} out of range for palette length {}",
                index, palette_len
            ),
        }
    }
}

impl Error for PixelDataError {}

/// Decoded image data in RGBA8 channel order.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct RgbaImage {
    /// Width in pixels.
    pub width: usize,
    /// Height in pixels.
    pub height: usize,
    /// Raw RGBA8 bytes.
    pub data: Vec<u8>,
}

impl RgbaImage {
    /// Creates a validated RGBA image container.
    pub fn new(width: usize, height: usize, data: Vec<u8>) -> Result<Self, PixelDataError> {
        let pixel_count = width
            .checked_mul(height)
            .ok_or(PixelDataError::SizeOverflow {
                width,
                height,
                format: PixelFormat::BGRA8888,
            })?;
        let expected_len = pixel_count
            .checked_mul(4)
            .ok_or(PixelDataError::SizeOverflow {
                width,
                height,
                format: PixelFormat::BGRA8888,
            })?;

        if data.len() != expected_len {
            return Err(PixelDataError::InvalidBufferLength {
                format: PixelFormat::BGRA8888,
                expected: expected_len,
                actual: data.len(),
            });
        }

        Ok(Self {
            width,
            height,
            data,
        })
    }

    /// Consumes the image and returns the inner byte vector.
    pub fn into_vec(self) -> Vec<u8> {
        self.data
    }
}

/// Enum representing different pixel formats and their associated pixel data.
///
/// Each variant of the enum corresponds to a different pixel format and contains
/// the pixel data encoded in that format.
#[derive(Debug)]
pub enum PixelData {
    /// Pixel data encoded in half-width paletted format.
    ///
    /// This format uses 4 bits per pixel, resulting in half the storage space
    /// compared to full-width paletted format.
    PalettedHalfWidth(Vec<u8>),
    /// Pixel data encoded in full-width paletted format.
    ///
    /// This format uses 8 bits per pixel, resulting in the same storage space
    /// as any other indexed color format.
    Paletted(Vec<u8>),
    /// Pixel data encoded in BGR555 format.
    ///
    /// This format uses 16 bits per pixel, with 5 bits for each color component.
    BGR555(Vec<u8>),
    /// Pixel data encoded in BGR888 format.
    ///
    /// This format uses 24 bits per pixel, with 8 bits for each color component.
    BGR888(Vec<u8>),
    /// Pixel data encoded in BGRA8888 format.
    ///
    /// This format uses 32 bits per pixel, with 8 bits for each color component
    /// plus an alpha channel.
    BGRA8888(Vec<u8>),
}

impl Default for PixelData {
    fn default() -> Self {
        Self::BGRA8888(Vec::new())
    }
}

impl PixelData {
    /// Wraps raw pixel bytes in the requested `PixelFormat`.
    pub fn from_vec(data: Vec<u8>, format: &PixelFormat) -> Self {
        match format {
            PixelFormat::PalettedHalfWidth => Self::PalettedHalfWidth(data),
            PixelFormat::Paletted => Self::Paletted(data),
            PixelFormat::BGR555 => Self::BGR555(data),
            PixelFormat::BGR888 => Self::BGR888(data),
            PixelFormat::BGRA8888 => Self::BGRA8888(data),
        }
    }

    /// Returns the format represented by this pixel buffer.
    pub fn format(&self) -> PixelFormat {
        match self {
            PixelData::PalettedHalfWidth(_) => PixelFormat::PalettedHalfWidth,
            PixelData::Paletted(_) => PixelFormat::Paletted,
            PixelData::BGR555(_) => PixelFormat::BGR555,
            PixelData::BGR888(_) => PixelFormat::BGR888,
            PixelData::BGRA8888(_) => PixelFormat::BGRA8888,
        }
    }

    /// Returns a shared view of the underlying encoded byte buffer.
    pub fn bytes(&self) -> &[u8] {
        match self {
            PixelData::PalettedHalfWidth(data) => data,
            PixelData::Paletted(data) => data,
            PixelData::BGR555(data) => data,
            PixelData::BGR888(data) => data,
            PixelData::BGRA8888(data) => data,
        }
    }

    /// Validates that the encoded buffer length matches `width` and `height`.
    pub fn validate_length(&self, width: usize, height: usize) -> Result<(), PixelDataError> {
        let pixel_count = width
            .checked_mul(height)
            .ok_or(PixelDataError::SizeOverflow {
                width,
                height,
                format: self.format(),
            })?;

        let expected = PixelFormat::required_space(pixel_count, &self.format());
        let actual = self.bytes().len();

        if expected == usize::MAX {
            return Err(PixelDataError::SizeOverflow {
                width,
                height,
                format: self.format(),
            });
        }

        if actual != expected {
            return Err(PixelDataError::InvalidBufferLength {
                format: self.format(),
                expected,
                actual,
            });
        }

        Ok(())
    }

    /// Expands indexed formats into one index byte per pixel.
    pub fn expand_indices(&self, width: usize, height: usize) -> Result<Vec<u8>, PixelDataError> {
        self.validate_length(width, height)?;

        let pixel_count = width
            .checked_mul(height)
            .ok_or(PixelDataError::SizeOverflow {
                width,
                height,
                format: self.format(),
            })?;

        match self {
            PixelData::PalettedHalfWidth(data) => {
                let mut out = Vec::<u8>::with_capacity(pixel_count);
                for byte in data {
                    out.push(*byte & 0xF);
                    if out.len() == pixel_count {
                        break;
                    }
                    out.push(*byte >> 4);
                    if out.len() == pixel_count {
                        break;
                    }
                }
                Ok(out)
            }
            PixelData::Paletted(data) => Ok(data.clone()),
            _ => Err(PixelDataError::MissingPalette {
                format: self.format(),
            }),
        }
    }

    /// Decodes encoded pixel bytes into RGBA8.
    ///
    /// For indexed formats, `palette` must be provided.
    pub fn decode_rgba(
        &self,
        width: usize,
        height: usize,
        palette: Option<&[Color]>,
    ) -> Result<RgbaImage, PixelDataError> {
        self.validate_length(width, height)?;

        let pixel_count = width
            .checked_mul(height)
            .ok_or(PixelDataError::SizeOverflow {
                width,
                height,
                format: self.format(),
            })?;
        let out_len = pixel_count
            .checked_mul(4)
            .ok_or(PixelDataError::SizeOverflow {
                width,
                height,
                format: PixelFormat::BGRA8888,
            })?;
        let mut out = vec![0; out_len];

        match self {
            PixelData::PalettedHalfWidth(_) | PixelData::Paletted(_) => {
                let Some(palette) = palette else {
                    return Err(PixelDataError::MissingPalette {
                        format: self.format(),
                    });
                };
                let indices = self.expand_indices(width, height)?;
                for i in 0..indices.len() {
                    let palette_index = indices[i] as usize;
                    let Some(color) = palette.get(palette_index) else {
                        return Err(PixelDataError::PaletteIndexOutOfRange {
                            index: palette_index,
                            palette_len: palette.len(),
                        });
                    };

                    out[4 * i] = color.r;
                    out[4 * i + 1] = color.g;
                    out[4 * i + 2] = color.b;
                    out[4 * i + 3] = color.a;
                }
            }
            PixelData::BGR555(data) => {
                for i in 0..pixel_count {
                    let low = data[2 * i] as u16;
                    let high = data[2 * i + 1] as u16;
                    let pixel = (high << 8) | low;
                    let color = Color::from_bgr555(pixel);

                    out[4 * i] = color.r;
                    out[4 * i + 1] = color.g;
                    out[4 * i + 2] = color.b;
                    out[4 * i + 3] = color.a;
                }
            }
            PixelData::BGR888(data) => {
                for i in 0..pixel_count {
                    out[4 * i] = data[3 * i + 2];
                    out[4 * i + 1] = data[3 * i + 1];
                    out[4 * i + 2] = data[3 * i];
                    out[4 * i + 3] = 255;
                }
            }
            PixelData::BGRA8888(data) => {
                for i in 0..pixel_count {
                    out[4 * i] = data[4 * i + 2];
                    out[4 * i + 1] = data[4 * i + 1];
                    out[4 * i + 2] = data[4 * i];
                    out[4 * i + 3] = data[4 * i + 3];
                }
            }
        }

        Ok(RgbaImage {
            width,
            height,
            data: out,
        })
    }

    /// Returns the underlying raw byte buffer for the active pixel format.
    pub fn into_inner(self) -> Vec<u8> {
        match self {
            PixelData::PalettedHalfWidth(vec) => vec,
            PixelData::Paletted(vec) => vec,
            PixelData::BGR555(vec) => vec,
            PixelData::BGR888(vec) => vec,
            PixelData::BGRA8888(vec) => vec,
        }
    }
}
