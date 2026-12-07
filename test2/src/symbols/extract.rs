//! Writes a symbols file from the names of an edited catalog.
//!
//! [`extract`] maps each descriptive name back to the generated name that
//! the decompiler writes for the same item:
//!
//! | Source | Generated name |
//! | --- | --- |
//! | `.var`, `.flag`, `.status` declarations | From area, byte, type, and bit: `bank1_24w`, `temp_4u`, `local_4w`, `status_34_bit0` |
//! | Wide variables | `wide_` and the parts: `wide_temp_8_temp_10` |
//! | `.event name = N` in world files | `eventN` |
//! | `name[N]` entry headers | `<file>.slotN` in field files, `kindN` in battle AI files, `streamN` in actor files |
//! | Text blocks of field and battle AI owners (`fields/`, `battle/`) | `dialog_N` and `textN`, from the block position |
//!
//! Labels are not extracted, because their generated names come from code
//! positions. The owner of a file is the nearest folder above it, below the
//! catalog root, that holds a `definitions` file or a TOML file.

use crate::lang::entry_names;
use crate::project::{collect, read as read_file, SCRIPT_EXTENSIONS};
use crate::structure;
use crate::syntax::declaration::{self, Part, Place};
use crate::syntax::{self, text, Node};

use anyhow::Result;
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;
use std::fs;
use std::path::Path;

/// Lists the areas whose generated names use the battle AI width suffixes.
const BATTLE_AREAS: [&str; 3] = ["local", "battle", "status"];

/// Holds the extracted symbols: `[saved]` and each owner, by generated name.
#[derive(Default)]
struct Extracted {
    /// Saved memory names by generated name.
    saved: BTreeMap<String, String>,
    /// Owner names by owner folder, then by key.
    owners: BTreeMap<String, BTreeMap<String, String>>,
}

impl Extracted {
    /// Records a name when it differs from the generated name.
    fn add(&mut self, owner: Option<&str>, generated: String, name: &str) {
        if generated == name {
            return;
        }
        let names = match owner {
            Some(owner) => self.owners.entry(owner.to_string()).or_default(),
            None => &mut self.saved,
        };
        names.insert(generated, name.to_string());
    }
}

/// Returns the text of a symbols file with the descriptive names of a catalog.
pub fn extract(catalog: &Path) -> Result<String> {
    let mut paths = Vec::new();
    collect(catalog, &mut paths)?;
    paths.sort();
    let mut extracted = Extracted::default();
    for path in &paths {
        let extension = path
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or("");
        if extension != "fftext" && !SCRIPT_EXTENSIONS.contains(&extension) {
            continue;
        }
        let owner = owner_of(catalog, path);
        let source = read_file(path)?;
        match extension {
            "fftext" => {
                let (file, _) = text::parse(&source);
                let folder = owner.as_deref().unwrap_or("");
                let prefix = match file.domain.as_deref() {
                    Some("field") if folder.starts_with("fields/") => "dialog_",
                    Some("battle") if folder.starts_with("battle/") => "text",
                    _ => continue,
                };
                for (index, block) in file.blocks.iter().enumerate() {
                    extracted.add(owner.as_deref(), format!("{prefix}{index}"), &block.name);
                }
            }
            _ => {
                let stem = path
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .unwrap_or("");
                script(&source, extension, stem, owner.as_deref(), &mut extracted);
            }
        }
    }
    Ok(render(&extracted))
}

/// Returns the owner folder of a file, relative to the catalog.
fn owner_of(catalog: &Path, path: &Path) -> Option<String> {
    let mut folder = path.parent();
    while let Some(current) = folder {
        if current == catalog || !current.starts_with(catalog) {
            return None;
        }
        let owns = fs::read_dir(current).is_ok_and(|entries| {
            entries.filter_map(|entry| entry.ok()).any(|entry| {
                let path = entry.path();
                path.is_file()
                    && (path.file_stem().is_some_and(|stem| stem == "definitions")
                        || path
                            .extension()
                            .is_some_and(|extension| extension == "toml"))
            })
        });
        if owns {
            let relative = current.strip_prefix(catalog).ok()?;
            return Some(relative.to_string_lossy().replace('\\', "/"));
        }
        folder = current.parent();
    }
    None
}

/// Records the declarations and the `name[N]` entry names of a script file.
fn script(
    source: &str,
    extension: &str,
    stem: &str,
    owner: Option<&str>,
    extracted: &mut Extracted,
) {
    let (file, _) = syntax::parse(source);
    // Places of the indexed declarations, for flags of a named variable.
    let mut places: HashMap<String, (String, i64)> = HashMap::new();
    for node in &file.nodes {
        match node {
            Node::Declaration(line) => {
                let Ok(declaration) = declaration::parse(&file, source, line) else {
                    continue;
                };
                if declaration.keyword == "event" && extension == "wmasm" {
                    if let Some(number) = declaration.value {
                        extracted.add(owner, format!("event{number}"), &declaration.name);
                    }
                    continue;
                }
                let (area, generated) = match &declaration.place {
                    Some(Place::Indexed { area, index }) => {
                        places.insert(declaration.name.clone(), (area.clone(), *index));
                        let generated = memory_name(
                            area,
                            *index,
                            declaration.width.as_deref(),
                            declaration.bit,
                        );
                        (area.clone(), generated)
                    }
                    Some(Place::Name(variable)) => {
                        let Some((area, index)) = places.get(variable).cloned() else {
                            continue;
                        };
                        let generated = memory_name(&area, index, None, declaration.bit);
                        (area, generated)
                    }
                    Some(Place::Parts(parts)) => {
                        let words: Vec<String> = parts
                            .iter()
                            .map(|part| match part {
                                Part::Indexed { area, index } => format!("{area}_{index}"),
                                Part::Constant(value) => value.to_string(),
                            })
                            .collect();
                        extracted.add(
                            owner,
                            format!("wide_{}", words.join("_")),
                            &declaration.name,
                        );
                        continue;
                    }
                    None => continue,
                };
                let scope = match area.starts_with("bank") {
                    true => None,
                    false => owner,
                };
                extracted.add(scope, generated, &declaration.name);
            }
            Node::Block { head, .. } => {
                let words = structure::tokens(&file, source, head);
                if words.first().map(|(word, _)| *word) != Some("entry") {
                    continue;
                }
                let names = words
                    .get(1..words.len().saturating_sub(1))
                    .and_then(entry_names)
                    .unwrap_or_default();
                for name in names {
                    let Some(number) = name.number else {
                        continue;
                    };
                    let generated = match extension {
                        "fasm" => format!("{stem}.slot{number}"),
                        "aiasm" => format!("kind{number}"),
                        "basm" => format!("stream{number}"),
                        _ => continue,
                    };
                    extracted.add(owner, generated, name.name);
                }
            }
            _ => {}
        }
    }
}

/// Returns the generated name of memory from its area, byte, type, and bit.
///
/// Battle AI areas use `w` for `u16` and `d` for `u32`, and hexadecimal
/// status offsets. Saved and temporary memory use `w` for `i16` and `u` for
/// `u16`.
fn memory_name(area: &str, index: i64, width: Option<&str>, bit: Option<i64>) -> String {
    let base = match area {
        "status" => format!("status_{index:02x}"),
        area => format!("{area}_{index}"),
    };
    if let Some(bit) = bit {
        return format!("{base}_bit{bit}");
    }
    let suffix = match (BATTLE_AREAS.contains(&area), width) {
        (true, Some("u16")) => "w",
        (true, Some("u32")) => "d",
        (false, Some("i16")) => "w",
        (false, Some("u16")) => "u",
        _ => "",
    };
    format!("{base}{suffix}")
}

/// Returns the TOML text of the extracted symbols.
fn render(extracted: &Extracted) -> String {
    let mut out = String::from("schema_version = 1\n");
    let key = |key: &str| match key.contains('.') {
        true => format!("\"{key}\""),
        false => key.to_string(),
    };
    if !extracted.saved.is_empty() {
        out.push_str("\n[saved]\n");
        for (generated, name) in &extracted.saved {
            let _ = writeln!(out, "{} = \"{name}\"", key(generated));
        }
    }
    for (owner, names) in &extracted.owners {
        let _ = writeln!(out, "\n[owner.\"{owner}\"]");
        for (generated, name) in names {
            let _ = writeln!(out, "{} = \"{name}\"", key(generated));
        }
    }
    out
}
