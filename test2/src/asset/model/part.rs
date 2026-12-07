//! Writes and reads `<part>.toml`, the RSD resource descriptor of a part.
//!
//! | Key | Value |
//! | --- | --- |
//! | `native` | RSD member stem in `char.lgp` |
//! | `mesh` | P member stem of the part's mesh; the mesh is `<part>.mesh` next to this file |
//! | `textures` | Texture slots in order: stems in the model's `textures/`, or `@<stem>` for the catalog folder `textures/field/` |
//! | `creator_comment` | Comment line after the version line, including `#` |
//! | `texture_comment` | Comment line before the texture count, including `#` |
//! | `file.final_newline` | Whether the last line ends with a line ending; default `true` |
//!
//! The compiler writes `@RSD940102`, `PLY=`, `MAT=`, and `GRP=` with the
//! uppercase mesh stem, `NTEX=` with the slot count, and a `TEX[n]=` line per
//! slot with the uppercase texture stem, all with CRLF line endings.

use crate::asset::field::models::quoted;
use crate::asset::reader::{parse, Reader};
use crate::project::CheckedFile;
use crate::source::SourceFile;

use anyhow::{bail, ensure, Context, Result};
use lifestream_formats::common::lines::TextLayout;
use lifestream_formats::{ResourceFile, ResourceLine};
use std::fmt::Write;
use std::iter::Peekable;
use std::slice::Iter;

/// Version line of every field RSD.
const VERSION: &str = "@RSD940102";

/// RSD content that the source describes.
pub struct Part {
    /// Lowercase P member stem.
    pub mesh: String,
    /// Lowercase texture member stems in slot order.
    pub textures: Vec<String>,
    /// Comment after the version line.
    pub creator_comment: Option<String>,
    /// Comment before the texture count.
    pub texture_comment: Option<String>,
    /// Whether the last line ends with a line ending.
    pub final_newline: bool,
}

/// Returns the entry value of the next line when it has `key`.
fn entry<'a>(lines: &mut Peekable<Iter<'a, ResourceLine>>, key: &str) -> Option<&'a str> {
    match lines.peek() {
        Some(ResourceLine::Entry { key: found, value }) if found == key => {
            lines.next();
            Some(value.as_str())
        }
        _ => None,
    }
}

/// Returns the comment of the next line, if it is one.
fn comment(lines: &mut Peekable<Iter<'_, ResourceLine>>) -> Option<String> {
    match lines.peek() {
        Some(ResourceLine::Comment(text)) => {
            let text = text.clone();
            lines.next();
            Some(text)
        }
        _ => None,
    }
}

/// Returns the part content of an RSD file.
///
/// Fails when the file does not follow the field layout, because the source
/// files could not rebuild it.
pub fn parse_resource(file: &ResourceFile) -> Result<Part> {
    ensure!(file.layout.crlf, "the RSD does not use CRLF line endings");
    let mut lines = file.lines.iter().peekable();
    ensure!(
        lines.next() == Some(&ResourceLine::Header(VERSION.to_string())),
        "the RSD does not start with {VERSION}"
    );
    let creator_comment = comment(&mut lines);
    let ply = entry(&mut lines, "PLY").context("the RSD has no PLY line")?;
    let mesh = ply
        .strip_suffix(".PLY")
        .context("the PLY line does not end with .PLY")?;
    ensure!(
        entry(&mut lines, "MAT") == Some(format!("{mesh}.MAT").as_str())
            && entry(&mut lines, "GRP") == Some(format!("{mesh}.GRP").as_str()),
        "the MAT and GRP lines do not use the PLY stem"
    );
    let texture_comment = comment(&mut lines);
    let count: usize = entry(&mut lines, "NTEX")
        .context("the RSD has no NTEX line")?
        .parse()
        .context("invalid NTEX count")?;
    let mut textures = Vec::with_capacity(count);
    for index in 0..count {
        let value = entry(&mut lines, &format!("TEX[{index}]"))
            .with_context(|| format!("the RSD has no TEX[{index}] line"))?;
        let stem = value
            .strip_suffix(".TIM")
            .context("a TEX line does not end with .TIM")?;
        ensure!(stem == stem.to_uppercase(), "a TEX stem is not uppercase");
        textures.push(stem.to_lowercase());
    }
    if lines.next().is_some() {
        bail!("the RSD has lines after its texture list");
    }
    ensure!(mesh == mesh.to_uppercase(), "the PLY stem is not uppercase");
    Ok(Part {
        mesh: mesh.to_lowercase(),
        textures,
        creator_comment,
        texture_comment,
        final_newline: file.layout.final_newline,
    })
}

/// Returns the RSD file of a part.
pub fn build(part: &Part) -> ResourceFile {
    let mesh = part.mesh.to_uppercase();
    let mut lines = vec![ResourceLine::Header(VERSION.to_string())];
    lines.extend(part.creator_comment.clone().map(ResourceLine::Comment));
    for (key, suffix) in [("PLY", "PLY"), ("MAT", "MAT"), ("GRP", "GRP")] {
        lines.push(ResourceLine::Entry {
            key: key.to_string(),
            value: format!("{mesh}.{suffix}"),
        });
    }
    lines.extend(part.texture_comment.clone().map(ResourceLine::Comment));
    lines.push(ResourceLine::Entry {
        key: "NTEX".to_string(),
        value: part.textures.len().to_string(),
    });
    for (index, texture) in part.textures.iter().enumerate() {
        lines.push(ResourceLine::Entry {
            key: format!("TEX[{index}]"),
            value: format!("{}.TIM", texture.to_uppercase()),
        });
    }
    ResourceFile {
        lines,
        layout: TextLayout {
            crlf: true,
            final_newline: part.final_newline,
        },
    }
}

/// Returns the text of `<part>.toml`; `refs` holds the texture references of the slots.
pub fn render(native: &str, part: &Part, refs: &[String]) -> String {
    let mut out = String::from("schema_version = 1\n");
    let _ = writeln!(out, "native = {}", quoted(native));
    let _ = writeln!(out, "mesh = {}", quoted(&part.mesh));
    let items: Vec<String> = refs.iter().map(|value| quoted(value)).collect();
    let _ = writeln!(out, "textures = [{}]", items.join(", "));
    if let Some(text) = &part.creator_comment {
        let _ = writeln!(out, "creator_comment = {}", quoted(text));
    }
    if let Some(text) = &part.texture_comment {
        let _ = writeln!(out, "texture_comment = {}", quoted(text));
    }
    if !part.final_newline {
        let _ = writeln!(out, "\n[file]\nfinal_newline = false");
    }
    out
}

/// Returns the native RSD stem, the part content, and the texture references of `<part>.toml`.
pub fn read(source: &SourceFile) -> Result<(String, Part, Vec<String>), CheckedFile> {
    let document = parse(source)?;
    let root = document.as_table();
    let mut reader = Reader::new();
    reader.integer(root, "schema_version", 1, 1);
    reader.known_keys(
        root,
        &[
            "schema_version",
            "native",
            "mesh",
            "textures",
            "creator_comment",
            "texture_comment",
            "file",
        ],
    );
    let native = reader.string(root, "native");
    let mesh = reader.string(root, "mesh");
    let refs: Vec<String> = match root.get("textures").and_then(|item| item.as_array()) {
        Some(array) => array
            .iter()
            .filter_map(|value| value.as_str().map(str::to_string))
            .collect(),
        None => {
            reader.error(
                root.get("textures"),
                root,
                "`textures` needs a list of texture names",
            );
            Vec::new()
        }
    };
    let comment = |reader: &mut Reader, key: &str| {
        let text = reader.optional_string(root, key);
        if text.as_ref().is_some_and(|text| !text.starts_with('#')) {
            reader.error(
                root.get(key),
                root,
                format!("`{key}` needs a line that starts with `#`"),
            );
        }
        text
    };
    let creator_comment = comment(&mut reader, "creator_comment");
    let texture_comment = comment(&mut reader, "texture_comment");
    let final_newline = match reader.optional_table(root, "file") {
        Some(table) => {
            reader.known_keys(table, &["final_newline"]);
            reader.optional_bool(table, "final_newline", true)
        }
        None => true,
    };
    let part = Part {
        mesh,
        textures: refs
            .iter()
            .map(|reference| reference.trim_start_matches('@').to_string())
            .collect(),
        creator_comment,
        texture_comment,
        final_newline,
    };
    match reader.finish(source) {
        None => Ok((native, part, refs)),
        Some(file) => Err(file),
    }
}
