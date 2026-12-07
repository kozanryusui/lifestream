//! Camera section parsing for FF7 field files.
//!
//! Each record stores one raw field camera packet from section 1 of the FLD.
//! The packet layout is close to the PC movie `.cam` layout, but it is shorter
//! by one trailing 16-bit word.
//!
//! The section has no explicit count. Records are parsed until the section
//! payload ends; the field container rejects a partial trailing record.
//! The section writes back every record without change.
//!
use crate::common::geometry::{VectorI16, VectorI32};
use binrw::{BinRead, BinResult, BinWrite};

/// List of field cameras.
#[derive(BinRead, BinWrite, Debug)]
pub struct CameraSection {
    /// Camera records.
    #[br(parse_with = parse_cameras)]
    pub cameras: Vec<Camera>,
}

/// Raw field camera record.
///
/// The record is `0x26` bytes. The axis vectors use the original camera basis
/// scale of `1/4096`. The screen fields are signed logical-pixel offsets from
/// the centered `320x240` projection.
#[derive(BinRead, BinWrite, Debug)]
pub struct Camera {
    /// Camera X axis in the raw FF7 camera basis at `1/4096` scale.
    pub axis_x: VectorI16,
    /// Camera Y axis in the raw FF7 camera basis at `1/4096` scale.
    pub axis_y: VectorI16,
    /// Camera Z axis in the raw FF7 camera basis at `1/4096` scale.
    pub axis_z: VectorI16,
    /// Unused word after the axes. Every stock record stores a copy of
    /// `axis_z.z`; the PC field and movie paths do not consume it.
    pub unused_0x12: i16,
    /// Camera origin in FF7 field coordinates.
    pub position: VectorI32,
    /// Logical screen X offset in pixels relative to the centered `320x240` projection.
    pub screen_x: i16,
    /// Logical screen Y offset in pixels relative to the centered `320x240` projection.
    pub screen_y: i16,
    /// Projection focal length as the signed `i16` word passed to the original PC camera code.
    pub focal_length: i16,
}

/// Parses camera records until the camera-section payload ends.
#[binrw::parser(reader, endian)]
fn parse_cameras() -> BinResult<Vec<Camera>> {
    let mut cameras = Vec::new();

    while let Ok(camera) = Camera::read_options(reader, endian, ()) {
        cameras.push(camera);
    }

    Ok(cameras)
}
