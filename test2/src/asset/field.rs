//! Decompiles and compiles the asset files of a field folder.
//!
//! The asset files hold field sections 1 to 8 and the container settings;
//! the field language owns section 0. Together they describe every byte of
//! a [`FieldFile`].
//!
//! | File | Module | Content |
//! | --- | --- | --- |
//! | `field.toml`, table `[file]` | this module | Container settings |
//! | `camera.toml` | [`camera`] | Section 1: camera records |
//! | `models.toml` | [`models`] | Section 2: model loader |
//! | `background/palettes.toml` | [`palettes`] | Section 3 and the transparency flags of section 8 |
//! | `walkmesh.walk` | [`walkmesh`] | Section 4: walkmesh |
//! | `background/legacy.tiles` | [`legacy`] | Section 5: legacy tile tables |
//! | `encounters.toml` | [`encounters`] | Section 6: encounter tables |
//! | `navigation.toml` | [`navigation`] | Section 7: map data, exits, triggers, arrows |
//! | `background/background.toml`, `tiles.tiles`, `pages/` | [`background`], [`tiles`] | Section 8: layers, tiles, and texture pages |
//!
//! # Container settings
//!
//! The `[file]` table of `field.toml` holds settings that only a few stock
//! fields use; every key is optional:
//!
//! | Key | Value |
//! | --- | --- |
//! | `script_length_excess` | Bytes that the section 0 length counts beyond the section |
//! | `background_length_excess` | Bytes that the section 8 length counts beyond the section |
//! | `script_padding` | Zero bytes after section 0 |
//! | `footer` | Text after the last section; default `FINAL FANTASY7` |
//! | `compression` | LZSS encoder of the archive member: `"reference"` (default) or `"hash"`, the encoder of six stock fields |

pub mod background;
pub mod camera;
pub mod encounters;
pub mod legacy;
pub mod models;
pub mod navigation;
pub mod palettes;
pub mod tiles;
pub mod walkmesh;

use crate::asset::names::Names;
use crate::asset::reader::{load, parse, Reader};
use crate::project::CheckedFile;
use crate::source::SourceFile;
use models::quoted;

use anyhow::Result;
use lifestream_formats::common::lzss::{compress_lzss, compress_lzss_hash, LzssEncoder};
use lifestream_formats::fld::FieldFile;
use std::fmt::Write;
use std::path::{Path, PathBuf};

/// Footer of almost every stock field file.
const DEFAULT_FOOTER: &str = "FINAL FANTASY7";

/// Returns the encoder that reproduces a stock compressed member from its decompressed bytes.
///
/// Returns the reference encoder when neither encoder reproduces the member;
/// the member then rebuilds as normalized.
pub fn stock_encoder(raw: &[u8], decompressed: &[u8]) -> Result<LzssEncoder> {
    if compress_lzss(decompressed)? != raw && compress_lzss_hash(decompressed)? == raw {
        return Ok(LzssEncoder::Hash);
    }
    Ok(LzssEncoder::Reference)
}

/// Returns the `[file]` table of `field.toml`, or an empty text when every setting has its default.
pub fn render_container(file: &FieldFile, encoder: &LzssEncoder) -> String {
    let mut out = String::new();
    if *encoder == LzssEncoder::Hash {
        out.push_str("compression = \"hash\"\n");
    }
    if file.background_length_excess != 0 {
        let _ = writeln!(
            out,
            "background_length_excess = {}",
            file.background_length_excess
        );
    }
    if file.script_length_excess != 0 {
        let _ = writeln!(out, "script_length_excess = {}", file.script_length_excess);
    }
    if file.script_padding != 0 {
        let _ = writeln!(out, "script_padding = {}", file.script_padding);
    }
    if file.footer != DEFAULT_FOOTER.as_bytes() {
        // Footers are ASCII text and zero bytes, which the TOML string escapes.
        let text: String = file.footer.iter().map(|byte| char::from(*byte)).collect();
        let _ = writeln!(out, "footer = {}", quoted(&text));
    }
    match out.is_empty() {
        true => out,
        false => format!("\n[file]\n{out}"),
    }
}

/// Returns the asset files of a field, by path relative to the field folder.
///
/// `folder` is the field folder name, `fields` the field names by ID,
/// `model_names` the script names of the models, and `names` the names of
/// the formation comments.
pub fn decompile(
    file: &FieldFile,
    folder: &str,
    fields: &[String],
    model_names: &[String],
    names: &Names,
) -> Result<Vec<(PathBuf, Vec<u8>)>> {
    let background = background::render(&file.background)?;
    let mut files = vec![
        (PathBuf::from("camera.toml"), camera::render(&file.camera)?),
        (
            PathBuf::from("models.toml"),
            models::render(&file.models, model_names),
        ),
        (
            PathBuf::from("walkmesh.walk"),
            walkmesh::render(&file.walkmesh)?,
        ),
        (
            PathBuf::from("encounters.toml"),
            encounters::render(&file.encounters, names),
        ),
        (
            PathBuf::from("navigation.toml"),
            navigation::render(&file.map, folder, fields),
        ),
        (
            PathBuf::from("background/palettes.toml"),
            palettes::render(&file.palettes, &file.background.transparency_flags),
        ),
        (
            PathBuf::from("background/legacy.tiles"),
            legacy::render(&file.legacy_tiles),
        ),
        (
            PathBuf::from("background/background.toml"),
            background.settings,
        ),
        (PathBuf::from("background/tiles.tiles"), background.tiles),
    ]
    .into_iter()
    .map(|(path, text)| (path, text.into_bytes()))
    .collect::<Vec<_>>();
    for (name, png) in background.pages {
        files.push((PathBuf::from("background/pages").join(name), png));
    }
    Ok(files)
}

/// Container settings of the `[file]` table of `field.toml`.
struct Container {
    /// Bytes that the section 0 length counts beyond the section.
    script_length_excess: u32,
    /// Bytes that the section 8 length counts beyond the section.
    background_length_excess: u32,
    /// Zero bytes after section 0.
    script_padding: u32,
    /// Bytes after the last section.
    footer: Vec<u8>,
    /// Encoder of the archive member.
    encoder: LzssEncoder,
}

/// Returns the container settings of `field.toml`.
fn read_container(source: &SourceFile) -> Result<Container, CheckedFile> {
    let document = parse(source)?;
    let mut reader = Reader::new();
    let mut container = Container {
        script_length_excess: 0,
        background_length_excess: 0,
        script_padding: 0,
        footer: DEFAULT_FOOTER.as_bytes().to_vec(),
        encoder: LzssEncoder::Reference,
    };
    if let Some(table) = reader.optional_table(document.as_table(), "file") {
        reader.known_keys(
            table,
            &[
                "script_length_excess",
                "background_length_excess",
                "script_padding",
                "footer",
                "compression",
            ],
        );
        if let Some(name) = reader.optional_string(table, "compression") {
            match name.as_str() {
                "reference" => container.encoder = LzssEncoder::Reference,
                "hash" => container.encoder = LzssEncoder::Hash,
                _ => reader.error(
                    table.get("compression"),
                    table,
                    "`compression` is `\"reference\"` or `\"hash\"`",
                ),
            }
        }
        container.script_length_excess =
            reader.optional_integer(table, "script_length_excess", 0, 0xffff, 0) as u32;
        container.background_length_excess =
            reader.optional_integer(table, "background_length_excess", 0, 0xffff, 0) as u32;
        container.script_padding =
            reader.optional_integer(table, "script_padding", 0, 0xffff, 0) as u32;
        if let Some(footer) = reader.optional_string(table, "footer") {
            match footer.is_ascii() {
                true => container.footer = footer.into_bytes(),
                false => reader.error(table.get("footer"), table, "`footer` needs ASCII text"),
            }
        }
        if container.script_length_excess != 0 && container.script_padding != 0 {
            reader.error(
                None,
                table,
                "`script_length_excess` and `script_padding` cannot both be set",
            );
        }
    }
    match reader.finish(source) {
        None => Ok(container),
        Some(file) => Err(file),
    }
}

/// Returns the value of `result`, or records its checked file in `failed`.
fn take<T>(failed: &mut Vec<CheckedFile>, result: Result<T, CheckedFile>) -> Option<T> {
    match result {
        Ok(value) => Some(value),
        Err(file) => {
            failed.push(file);
            None
        }
    }
}

/// Returns the field file of a field folder at `root` with the compiled script section, and the encoder of its archive member.
///
/// `folder` is the field folder name and `fields` the field names by ID.
pub fn compile(
    root: &Path,
    folder: &str,
    fields: &[String],
    script: Vec<u8>,
) -> Result<(FieldFile, LzssEncoder), Vec<CheckedFile>> {
    let mut failed = Vec::new();
    let background_folder = root.join("background");
    let container = take(
        &mut failed,
        load(root, "field.toml").and_then(|source| read_container(&source)),
    );
    let camera = take(
        &mut failed,
        load(root, "camera.toml").and_then(|source| camera::read(&source)),
    );
    let models = take(
        &mut failed,
        load(root, "models.toml").and_then(|source| models::read(&source)),
    );
    let palettes = take(
        &mut failed,
        load(&background_folder, "palettes.toml").and_then(|source| palettes::read(&source)),
    );
    let walkmesh = take(
        &mut failed,
        load(root, "walkmesh.walk").and_then(|source| walkmesh::read(&source)),
    );
    let legacy_tiles = take(
        &mut failed,
        load(&background_folder, "legacy.tiles").and_then(|source| legacy::read(&source)),
    );
    let encounters = take(
        &mut failed,
        load(root, "encounters.toml").and_then(|source| encounters::read(&source)),
    );
    let map = take(
        &mut failed,
        load(root, "navigation.toml").and_then(|source| navigation::read(&source, folder, fields)),
    );
    let background = match background::read(&background_folder) {
        Ok(background) => Some(background),
        Err(mut files) => {
            // The palette file reports its problems once, through `palettes`.
            files.retain(|file| !file.source.path.ends_with("palettes.toml"));
            failed.append(&mut files);
            None
        }
    };
    match (
        container,
        camera,
        models,
        palettes,
        walkmesh,
        legacy_tiles,
        encounters,
        map,
        background,
    ) {
        (
            Some(container),
            Some(camera),
            Some(models),
            Some((palettes, _)),
            Some(walkmesh),
            Some(legacy_tiles),
            Some(encounters),
            Some(map),
            Some(background),
        ) if failed.is_empty() => Ok((
            FieldFile {
                script,
                script_length_excess: container.script_length_excess,
                script_padding: container.script_padding,
                camera,
                models,
                palettes,
                walkmesh,
                legacy_tiles,
                encounters,
                map,
                background,
                background_length_excess: container.background_length_excess,
                footer: container.footer,
            },
            container.encoder,
        )),
        _ => Err(failed),
    }
}
