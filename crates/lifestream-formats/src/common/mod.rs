//! Shared helpers and types used by multiple format parsers.
//!
//! This module collects cross-cutting concerns that are not specific to any
//! single file format:
//!
//! - [`compression`] — gzip (via `flate2`) and LZSS decompression used by
//!   FLD fields, KERNEL.BIN, KERNEL2.BIN, CO.BIN, and `scene.bin`
//! - [`geometry`] — vector, rotation, coordinate, and triangle primitives
//!   used throughout model, camera, walkmesh, and trigger data
//! - [`image`] — color representation (`Color` in BGRA order),
//!   [`PixelFormat`](image::PixelFormat), encoded [`PixelData`](image::PixelData),
//!   and decoded [`RgbaImage`](image::RgbaImage) for texture conversion
//! - [`lines`] — line splitting and joining with the original line endings,
//!   for the lossless text layers
//! - [`text`] — FF7's custom character encoding and control code parser for
//!   both field dialog and battle text contexts
pub mod compression;
pub mod geometry;
pub mod image;
pub mod lines;
pub mod lzss;
pub mod text;
