//! Writes and reads `skeleton.toml`, the HRC skeleton of a field model.
//!
//! | Key | Value |
//! | --- | --- |
//! | `name` | Skeleton name of the `:SKELETON` line |
//! | `joint[].name`, `parent` | Joint name and parent joint; `root` is the implicit root |
//! | `joint[].length` | Length in model units; a string when the file spells it differently from the shortest float form |
//! | `joint[].parts` | Parts attached to the joint: names in `parts/`, or `@<stem>` for a part in the catalog folder `parts/field/` |
//! | `joint[].comments_before_name`, `_parent`, `_length`, `_parts` | Comment lines of the file before each record line |
//! | `joint[].part_line_space` | Whether the part line ends with a space; default only for joints without parts |
//! | `file.crlf`, `file.final_newline`, `file.trailing_blank_lines` | Text layout; defaults `true`, `true`, 0 |
//!
//! The compiler derives `:HEADER_BLOCK 2` and the bone count: the number of
//! joints, or 0 for a skeleton whose only joint is `null` under `root`.

use crate::asset::field::models::quoted;
use crate::asset::reader::{parse, Reader};
use crate::project::CheckedFile;
use crate::source::SourceFile;

use anyhow::{ensure, Result};
use lifestream_formats::common::lines::TextLayout;
use lifestream_formats::{JointRecord, SkeletonFile};
use std::fmt::Write;
use toml_edit::Table;

/// Keys of the comment lists, by record line.
const COMMENT_KEYS: [&str; 4] = [
    "comments_before_name",
    "comments_before_parent",
    "comments_before_length",
    "comments_before_parts",
];

/// Returns the bone count that the `:BONES` line derives from the joints.
fn bone_count(joints: &[JointRecord]) -> u32 {
    match joints {
        [joint] if joint.name == "null" && joint.parent == "root" => 0,
        _ => joints.len() as u32,
    }
}

/// Returns the TOML array of strings.
fn string_list(values: &[String]) -> String {
    let items: Vec<String> = values.iter().map(|value| quoted(value)).collect();
    format!("[{}]", items.join(", "))
}

/// Returns the text of `skeleton.toml`; `parts` holds the part references of each joint.
///
/// Fails when the header or the bone count does not follow the field rules.
pub fn render(file: &SkeletonFile, parts: &[Vec<String>]) -> Result<String> {
    ensure!(
        file.header_blocks == 2,
        "the skeleton header block count is not 2"
    );
    ensure!(
        file.declared_bones == bone_count(&file.joints),
        "the declared bone count does not follow from the joints"
    );
    let mut out = String::from("schema_version = 1\n");
    let _ = writeln!(out, "name = {}", quoted(&file.name));
    let layout = &file.layout;
    if !layout.crlf || !layout.final_newline || file.trailing_blank_lines != 0 {
        let _ = writeln!(out, "\n[file]");
        if !layout.crlf {
            let _ = writeln!(out, "crlf = false");
        }
        if !layout.final_newline {
            let _ = writeln!(out, "final_newline = false");
        }
        if file.trailing_blank_lines != 0 {
            let _ = writeln!(out, "trailing_blank_lines = {}", file.trailing_blank_lines);
        }
    }
    for (joint, refs) in file.joints.iter().zip(parts) {
        let _ = writeln!(out, "\n[[joint]]");
        let _ = writeln!(out, "name = {}", quoted(&joint.name));
        let _ = writeln!(out, "parent = {}", quoted(&joint.parent));
        let shortest = joint
            .length
            .parse::<f32>()
            .ok()
            .map(|value| format!("{value:?}"));
        match shortest.as_deref() == Some(joint.length.as_str()) {
            true => {
                let _ = writeln!(out, "length = {}", joint.length);
            }
            false => {
                let _ = writeln!(out, "length = {}", quoted(&joint.length));
            }
        }
        let _ = writeln!(out, "parts = {}", string_list(refs));
        for (key, comments) in COMMENT_KEYS.iter().zip(&joint.comments) {
            if !comments.is_empty() {
                let _ = writeln!(out, "{key} = {}", string_list(comments));
            }
        }
        if joint.trailing_space != joint.parts.is_empty() {
            let _ = writeln!(out, "part_line_space = {}", joint.trailing_space);
        }
    }
    Ok(out)
}

/// Returns the strings of an optional string list key.
fn strings(reader: &mut Reader, table: &Table, key: &str) -> Vec<String> {
    let Some(item) = table.get(key) else {
        return Vec::new();
    };
    let values: Option<Vec<String>> = item.as_array().and_then(|array| {
        array
            .iter()
            .map(|value| value.as_str().map(str::to_string))
            .collect()
    });
    values.unwrap_or_else(|| {
        reader.error(
            Some(item),
            table,
            format!("`{key}` needs a list of strings"),
        );
        Vec::new()
    })
}

/// Returns the skeleton of `skeleton.toml`, with the part references of
/// `joint[].parts` in [`JointRecord::parts`]; the caller resolves them.
pub fn read(source: &SourceFile) -> Result<SkeletonFile, CheckedFile> {
    let document = parse(source)?;
    let root = document.as_table();
    let mut reader = Reader::new();
    reader.integer(root, "schema_version", 1, 1);
    reader.known_keys(root, &["schema_version", "name", "file", "joint"]);
    let name = reader.string(root, "name");
    let mut layout = TextLayout {
        crlf: true,
        final_newline: true,
    };
    let mut trailing_blank_lines = 0;
    if let Some(table) = reader.optional_table(root, "file") {
        reader.known_keys(table, &["crlf", "final_newline", "trailing_blank_lines"]);
        layout.crlf = reader.optional_bool(table, "crlf", true);
        layout.final_newline = reader.optional_bool(table, "final_newline", true);
        trailing_blank_lines =
            reader.optional_integer(table, "trailing_blank_lines", 0, 0xffff, 0) as u32;
    }
    let mut joints = Vec::new();
    for table in reader.tables(root, "joint") {
        let mut known = vec!["name", "parent", "length", "parts", "part_line_space"];
        known.extend(COMMENT_KEYS);
        reader.known_keys(table, &known);
        let length = match table.get("length") {
            Some(item) if item.is_str() => item.as_str().unwrap_or_default().to_string(),
            Some(item) => match item.as_float() {
                Some(value) => format!("{:?}", value as f32),
                None => {
                    reader.error(
                        Some(item),
                        table,
                        "`length` needs a number or a decimal string",
                    );
                    String::new()
                }
            },
            None => {
                reader.error(None, table, "a joint needs a `length`");
                String::new()
            }
        };
        let parts = strings(&mut reader, table, "parts");
        let comments = COMMENT_KEYS.map(|key| strings(&mut reader, table, key));
        let trailing_space = reader.optional_bool(table, "part_line_space", parts.is_empty());
        joints.push(JointRecord {
            name: reader.string(table, "name"),
            parent: reader.string(table, "parent"),
            length,
            parts,
            trailing_space,
            comments,
        });
    }
    let declared_bones = bone_count(&joints);
    match reader.finish(source) {
        None => Ok(SkeletonFile {
            header_blocks: 2,
            name,
            declared_bones,
            joints,
            trailing_blank_lines,
            layout,
        }),
        Some(file) => Err(file),
    }
}
