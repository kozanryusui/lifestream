//! Writes and reads `world/texture_animation/`: `animation.toml` with the `wm.ta` sequences, and a PNG per legacy frame.
//!
//! | Key | Value |
//! | --- | --- |
//! | `sequence[].divisor` | Timer callbacks per frame, 1 to 255 |
//! | `sequence[].vram` | Destination `[x, y]` of the frames: X in 16-bit words, Y in rows |
//! | `sequence[].frames` | PNG stems in this folder, in playback order; 1 to 255 frames |
//! | `event_directory` | `[key, word]` records: the copy of the first `wm0.ev` directory records that the file ends with |
//!
//! A frame PNG is a 32 by 32 8-bit grayscale image whose gray values are the
//! 4-bit palette indexes, 0 to 15. The file has no palette. The PC game
//! reads only the frame counts and divisors; it loads the frame textures
//! from the TEX members. The sequence order matches the animated entries of
//! the terrain texture registry, so a sequence comment names its frames.

use crate::asset::reader::{parse, Reader};
use crate::project::CheckedFile;
use crate::source::SourceFile;

use anyhow::{Context, Result};
use image::{GrayImage, ImageFormat};
use lifestream_formats::world::animation_frames::{LegacyFrameSequence, FRAME_PIXEL_BYTES};
use lifestream_formats::world::terrain_textures::{self, TerrainTextureSource};
use lifestream_formats::world::WorldTextureAnimationFile;
use std::fmt::Write;
use std::fs;
use std::io::Cursor;
use std::num::NonZeroU8;
use std::path::Path;
use toml_edit::{Item, Value};

/// Frame image side in pixels.
const SIDE: u32 = 32;

/// Returns the frame stems of each surface registry sequence, by `wm.ta` sequence index.
fn sequence_frames() -> Vec<(usize, u16, &'static [&'static str])> {
    terrain_textures::SURFACE
        .iter()
        .flat_map(|part| part.iter())
        .enumerate()
        .filter_map(|(id, (source, _))| match source {
            TerrainTextureSource::Animated {
                timing_index,
                frames,
            } => Some((*timing_index, id as u16, *frames)),
            TerrainTextureSource::Static(_) => None,
        })
        .collect()
}

/// Returns the settings text and the frame PNGs by stem.
pub fn render(file: &WorldTextureAnimationFile) -> Result<(String, Vec<(String, Vec<u8>)>)> {
    let registry = sequence_frames();
    let mut out = String::from("schema_version = 1\n");
    // The root key comes before the `[[sequence]]` tables, which would otherwise own it.
    let records: Vec<String> = file
        .event_directory
        .iter()
        .map(|[key, word]| format!("[{key}, {word}]"))
        .collect();
    let _ = writeln!(out, "\nevent_directory = [");
    for line in records.chunks(8) {
        let _ = writeln!(out, "    {},", line.join(", "));
    }
    let _ = writeln!(out, "]");
    let mut images = Vec::new();
    for (index, sequence) in file.sequences.iter().enumerate() {
        let names = registry
            .iter()
            .find(|(timing, ..)| *timing == index)
            .filter(|(.., frames)| frames.len() == sequence.frames.len());
        let _ = match names {
            Some((_, id, frames)) => writeln!(
                out,
                "\n[[sequence]] # surface texture {id}, {} to {}",
                frames.first().unwrap_or(&""),
                frames.last().unwrap_or(&"")
            ),
            None => writeln!(out, "\n[[sequence]]"),
        };
        let _ = writeln!(out, "divisor = {}", sequence.clock_divisor);
        let _ = writeln!(out, "vram = [{}, {}]", sequence.vram_x, sequence.vram_y);
        let mut stems = Vec::new();
        for (frame_index, pixels) in sequence.frames.iter().enumerate() {
            let stem = match names.and_then(|(.., frames)| frames.get(frame_index)) {
                Some(name) => name.trim_end_matches(".tex").to_string(),
                None => format!("sequence{index}_{frame_index}"),
            };
            let expanded: Vec<u8> = pixels
                .iter()
                .flat_map(|byte| [byte & 0x0f, byte >> 4])
                .collect();
            let gray = GrayImage::from_raw(SIDE, SIDE, expanded)
                .context("a legacy frame does not fill 32 by 32 pixels")?;
            let mut png = Cursor::new(Vec::new());
            gray.write_to(&mut png, ImageFormat::Png)?;
            stems.push(format!("\"{stem}\""));
            images.push((stem, png.into_inner()));
        }
        let _ = writeln!(out, "frames = [{}]", stems.join(", "));
    }
    Ok((out, images))
}

/// Returns the `wm.ta` file of `animation.toml` in `folder` and its frame PNGs.
pub fn read(source: &SourceFile, folder: &Path) -> Result<WorldTextureAnimationFile, CheckedFile> {
    let document = parse(source)?;
    let root = document.as_table();
    let mut reader = Reader::new();
    reader.integer(root, "schema_version", 1, 1);
    reader.known_keys(root, &["schema_version", "sequence", "event_directory"]);
    let short = i64::from(u16::MAX);
    let mut sequences = Vec::new();
    for table in reader.tables(root, "sequence") {
        reader.known_keys(table, &["divisor", "vram", "frames"]);
        let divisor = NonZeroU8::new(reader.integer(table, "divisor", 1, 255) as u8)
            .unwrap_or(NonZeroU8::MIN);
        let [vram_x, vram_y] = reader
            .integers::<2>(table, "vram", 0, short)
            .map(|value| value as u16);
        let stems: Option<Vec<&str>> = table
            .get("frames")
            .and_then(Item::as_array)
            .and_then(|array| array.iter().map(Value::as_str).collect());
        let stems = stems.unwrap_or_default();
        if stems.is_empty() || stems.len() > 255 {
            reader.error(
                table.get("frames"),
                table,
                "`frames` needs 1 to 255 PNG stems",
            );
        }
        let mut frames = Vec::new();
        for stem in stems {
            let path = folder.join(format!("{stem}.png"));
            let pixels = fs::read(&path)
                .map_err(|error| format!("cannot read {}: {error}", path.display()))
                .and_then(|bytes| {
                    image::load_from_memory_with_format(&bytes, ImageFormat::Png)
                        .map_err(|error| format!("{} cannot be read: {error}", path.display()))
                })
                .and_then(|image| {
                    let gray = image.as_luma8().ok_or_else(|| {
                        format!("{} needs 8-bit grayscale indexes", path.display())
                    })?;
                    if gray.dimensions() != (SIDE, SIDE) {
                        return Err(format!("{} needs 32 by 32 pixels", path.display()));
                    }
                    if gray.as_raw().iter().any(|index| *index > 15) {
                        return Err(format!("{} uses indexes above 15", path.display()));
                    }
                    let mut packed = [0u8; FRAME_PIXEL_BYTES];
                    for (byte, pair) in packed.iter_mut().zip(gray.as_raw().chunks_exact(2)) {
                        let low = pair.first().copied().unwrap_or(0);
                        let high = pair.get(1).copied().unwrap_or(0);
                        *byte = low | high << 4;
                    }
                    Ok(packed)
                });
            match pixels {
                Ok(packed) => frames.push(packed),
                Err(message) => reader.error(table.get("frames"), table, message),
            }
        }
        sequences.push(LegacyFrameSequence {
            clock_divisor: divisor,
            vram_x,
            vram_y,
            frames,
        });
    }
    let records: Option<Vec<[u16; 2]>> = root
        .get("event_directory")
        .and_then(Item::as_array)
        .and_then(|array| {
            array
                .iter()
                .map(|record| {
                    let pair = record.as_array()?;
                    let mut values = pair.iter().map(|value| {
                        value
                            .as_integer()
                            .filter(|value| (0..=short).contains(value))
                            .map(|value| value as u16)
                    });
                    let record = [values.next()??, values.next()??];
                    values.next().is_none().then_some(record)
                })
                .collect()
        });
    let event_directory = records.unwrap_or_else(|| {
        reader.error(
            root.get("event_directory"),
            root,
            "`event_directory` needs `[key, word]` records of integers from 0 to 65535",
        );
        Vec::new()
    });
    match reader.finish(source) {
        None => Ok(WorldTextureAnimationFile {
            sequences,
            event_directory,
        }),
        Some(file) => Err(file),
    }
}
