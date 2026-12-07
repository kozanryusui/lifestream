//! Writes and reads `camera.toml`, the camera records of field section 1.
//!
//! | Key | Value |
//! | --- | --- |
//! | `camera[].axis_x`, `axis_y`, `axis_z` | Camera basis vectors, in units of 1/4096 |
//! | `camera[].position` | Camera origin, in field units |
//! | `camera[].screen_offset` | Logical screen offset from the centered `320x240` projection, in pixels |
//! | `camera[].focal_length` | Projection focal length |
//!
//! The PC game uses only the first record; the list order is the native record order.
//! The unused word of a record is a copy of `axis_z[2]`.

use crate::asset::reader::{parse, Reader};
use crate::project::CheckedFile;
use crate::source::SourceFile;

use anyhow::{bail, Result};
use lifestream_formats::common::geometry::{VectorI16, VectorI32};
use lifestream_formats::fld::{Camera, CameraSection};
use std::fmt::Write;

/// Range of a signed 16-bit word.
const I16: (i64, i64) = (i16::MIN as i64, i16::MAX as i64);

/// Range of a signed 32-bit word.
const I32: (i64, i64) = (i32::MIN as i64, i32::MAX as i64);

/// Returns the text of `camera.toml`.
///
/// Fails when the unused word of a record is not a copy of `axis_z.z`.
pub fn render(section: &CameraSection) -> Result<String> {
    let mut out = String::from("schema_version = 1\n");
    for camera in &section.cameras {
        if camera.unused_0x12 != camera.axis_z.z {
            bail!("the unused camera word is not a copy of axis_z.z");
        }
        let vector = |v: &VectorI16| format!("[{}, {}, {}]", v.x, v.y, v.z);
        let _ = writeln!(out, "\n[[camera]]");
        let _ = writeln!(out, "axis_x = {}", vector(&camera.axis_x));
        let _ = writeln!(out, "axis_y = {}", vector(&camera.axis_y));
        let _ = writeln!(out, "axis_z = {}", vector(&camera.axis_z));
        let p = &camera.position;
        let _ = writeln!(out, "position = [{}, {}, {}]", p.x, p.y, p.z);
        let _ = writeln!(
            out,
            "screen_offset = [{}, {}]",
            camera.screen_x, camera.screen_y
        );
        let _ = writeln!(out, "focal_length = {}", camera.focal_length);
    }
    Ok(out)
}

/// Returns the camera section of `camera.toml`.
pub fn read(source: &SourceFile) -> Result<CameraSection, CheckedFile> {
    let document = parse(source)?;
    let root = document.as_table();
    let mut reader = Reader::new();
    reader.integer(root, "schema_version", 1, 1);
    reader.known_keys(root, &["schema_version", "camera"]);
    let mut cameras = Vec::new();
    for table in reader.tables(root, "camera") {
        reader.known_keys(
            table,
            &[
                "axis_x",
                "axis_y",
                "axis_z",
                "position",
                "screen_offset",
                "focal_length",
            ],
        );
        let mut vector = |key: &str| {
            let [x, y, z] = reader.integers::<3>(table, key, I16.0, I16.1);
            VectorI16 {
                x: x as i16,
                y: y as i16,
                z: z as i16,
            }
        };
        let (axis_x, axis_y, axis_z) = (vector("axis_x"), vector("axis_y"), vector("axis_z"));
        let [x, y, z] = reader.integers::<3>(table, "position", I32.0, I32.1);
        let [screen_x, screen_y] = reader.integers::<2>(table, "screen_offset", I16.0, I16.1);
        cameras.push(Camera {
            axis_x,
            axis_y,
            unused_0x12: axis_z.z,
            axis_z,
            position: VectorI32 {
                x: x as i32,
                y: y as i32,
                z: z as i32,
            },
            screen_x: screen_x as i16,
            screen_y: screen_y as i16,
            focal_length: reader.integer(table, "focal_length", I16.0, I16.1) as i16,
        });
    }
    if cameras.is_empty() {
        reader.error(
            None,
            root,
            "`camera.toml` needs at least one `[[camera]]` record",
        );
    }
    match reader.finish(source) {
        None => Ok(CameraSection { cameras }),
        Some(file) => Err(file),
    }
}
