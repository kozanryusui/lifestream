//! Reads and writes movie camera packet files (`.cam`).
//!
//! Movie camera files are flat streams of `0x28`-byte camera records. Field
//! movie playback samples one record for the current movie frame and applies it
//! to the same live camera state used by normal field cameras.
//!
//! # Coordinate Space
//!
//! Axis vectors use FF7's raw camera basis scale of `1/4096`. Positions are
//! FF7 field coordinates. Screen anchors are logical FF7 screen pixels in the
//! `320x240` viewport.
use crate::common::geometry::{VectorI16, VectorI32};
use crate::Parsable;
use anyhow::{ensure, Result};
use binrw::{BinRead, BinWrite};
use std::io::{Cursor, Read, Seek};

/// Byte length of one movie camera record.
const MOVIE_CAMERA_RECORD_SIZE: usize = 0x28;

/// Movie camera packet stream.
#[derive(Debug)]
pub struct MovieCamera {
    /// Camera records in frame order.
    pub records: Vec<MovieCameraRecord>,
}

/// Movie camera packet for one movie frame.
///
/// The record is `0x28` bytes. Its layout matches the active movie camera
/// scratch record consumed by the original PC field runtime.
#[derive(BinRead, BinWrite, Clone, Debug)]
pub struct MovieCameraRecord {
    /// Camera X axis in the raw FF7 camera basis at `1/4096` scale.
    pub axis_x: VectorI16,
    /// Camera Y axis in the raw FF7 camera basis at `1/4096` scale.
    pub axis_y: VectorI16,
    /// Camera Z axis in the raw FF7 camera basis at `1/4096` scale.
    pub axis_z: VectorI16,
    /// Unknown word at record offset `0x12`. The PC movie path does not consume it.
    pub unused_0x12: i16,
    /// Camera origin in FF7 field coordinates.
    pub position: VectorI32,
    /// Logical screen X anchor in FF7 screen pixels relative to the `320x240` viewport.
    pub screen_x: i16,
    /// Logical screen Y anchor in FF7 screen pixels relative to the `320x240` viewport.
    pub screen_y: i16,
    /// Projection focal length. A value of `0` preserves the active field projection.
    pub focal_length: i16,
    /// Word at record offset `0x26`; 0 or 1 in stock data.
    ///
    /// The game copies the word with the record but does not read its value.
    pub unused_0x26: i16,
}

impl MovieCamera {
    /// Returns the file bytes: the records in order.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut writer = Cursor::new(Vec::with_capacity(
            self.records.len() * MOVIE_CAMERA_RECORD_SIZE,
        ));
        for record in &self.records {
            record.write_le(&mut writer)?;
        }
        Ok(writer.into_inner())
    }
}

impl Parsable for MovieCamera {
    fn is_supported_file_extension(ext: &str) -> bool {
        ext.eq_ignore_ascii_case("cam")
    }

    fn from_reader<R: Read + Seek>(reader: &mut R) -> Result<Self> {
        let mut data = Vec::new();
        reader.read_to_end(&mut data)?;

        ensure!(
            data.len() % MOVIE_CAMERA_RECORD_SIZE == 0,
            "movie camera file length {} is not divisible by {}",
            data.len(),
            MOVIE_CAMERA_RECORD_SIZE
        );

        let mut cursor = Cursor::new(data);
        let record_count = cursor.get_ref().len() / MOVIE_CAMERA_RECORD_SIZE;
        let mut records = Vec::with_capacity(record_count);

        for _ in 0..record_count {
            records.push(MovieCameraRecord::read_le(&mut cursor)?);
        }

        Ok(Self { records })
    }
}
