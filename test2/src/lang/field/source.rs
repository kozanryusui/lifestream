//! Converts a field script section to the source files of a field and back.
//!
//! | File | Content |
//! | --- | --- |
//! | `field.toml` | Field name, creator, scale, the `[[music]]` slots, and the `[[entity]]` list |
//! | `models.toml` | The `[[model]]` records with the model names, in model order |
//! | `definitions.fasm` | Memory that only this field uses |
//! | `entities/<entity>.fasm` | The entries of an entity |
//! | `en.fftext` | Dialog texts in text order |
//! | `tutorial.tasm`, `tutorial.fftext` | Tutorials of the music slots, if any |
//!
//! Generated names: texts `dialog_N`, clips `<model>.anim_N`, entries
//! `slotN`, music slots `trackN`, tutorials `tutorialN` (N is the music
//! slot), tutorial captions `tutorial_N`, memory as [`super::memory`] names
//! it.

use super::convert::{LowerNames, RaiseNames};
use super::lower::{self, EntityCode, Lowering};
use super::memory::{Names as MemoryNames, Usage};
use super::notes;
use super::raise::{self, DIALECT};
use super::section::{MusicSlot, Section};
use super::statement::{self, Statement};
use crate::asset::names::Names;
use crate::diagnostic::{Code, Diagnostic, Severity};
use crate::lang::text::{decode_field, encode_field, FieldDomain};
use crate::lang::tutorial;
use crate::lang::{entry_names, identifier};
use crate::memory::{Placement, SavedDeclaration, SavedNames};
use crate::project::CheckedFile;
use crate::source::SourceFile;
use crate::structure;
use crate::syntax::{self, declaration};

use anyhow::{anyhow, bail, Context, Result};
use lifestream_formats::{TutorialInstruction, TUT};
use std::collections::{BTreeSet, HashMap};
use std::mem;
use std::path::PathBuf;
use toml_edit::{value, ArrayOfTables, DocumentMut, Item, Table, Value};

/// Holds the source files of a field as text.
pub struct FieldFiles {
    /// `field.toml`.
    pub field: String,
    /// `models.toml`.
    pub models: String,
    /// `definitions.fasm` without saved memory: header and `temp` declarations.
    pub definitions_prefix: String,
    /// Saved memory of the field, placed by the caller.
    pub usage: Usage,
    /// Entity files by entity name; entities without code of their own have none.
    pub entities: Vec<(String, String)>,
    /// `en.fftext`.
    pub texts: String,
    /// `tutorial.tasm` and `tutorial.fftext`, if a music slot holds a tutorial.
    pub tutorial: Option<(String, String)>,
    /// Notes on normalized layouts.
    pub notes: Vec<String>,
}

/// Returns the bytes of an 8-byte name without its padding.
fn native_text(bytes: &[u8; 8]) -> String {
    let end = bytes.iter().position(|byte| *byte == 0).unwrap_or(8);
    bytes
        .get(..end)
        .map(|text| String::from_utf8_lossy(text).into_owned())
        .unwrap_or_default()
}

/// Returns an 8-byte name for a text, padded with zero bytes.
fn native_bytes(text: &str) -> Option<[u8; 8]> {
    let bytes = text.as_bytes();
    if bytes.len() > 8 {
        return None;
    }
    let mut out = [0u8; 8];
    out.get_mut(..bytes.len())?.copy_from_slice(bytes);
    Some(out)
}

/// Returns unique source names: a name that repeats, case-insensitively, gets its index.
fn unique(names: Vec<String>, fallback: &str) -> Vec<String> {
    let mut seen = BTreeSet::new();
    names
        .into_iter()
        .enumerate()
        .map(|(index, name)| {
            let mut name = match name.is_empty() {
                true => format!("{fallback}{index}"),
                false => name,
            };
            if !seen.insert(name.to_lowercase()) {
                name = format!("{name}_{index}");
                seen.insert(name.to_lowercase());
            }
            name
        })
        .collect()
}

/// Returns the source names of the entities.
fn entity_names(section: &Section) -> Vec<String> {
    let raw = section
        .entity_names
        .iter()
        .map(|name| {
            let text = native_text(name);
            let mut out: String = text
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == '_' {
                        c
                    } else {
                        '_'
                    }
                })
                .collect();
            if out.starts_with(|c: char| c.is_ascii_digit()) {
                out.insert(0, '_');
            }
            out
        })
        .collect();
    unique(raw, "entity")
}

/// Returns the source names of the models from the names of the model section.
pub fn model_names(field: &str, raw: &[String], count: usize) -> Vec<String> {
    let names = (0..count)
        .map(|index| {
            let name = raw.get(index).cloned().unwrap_or_default();
            let short = name.strip_prefix(field).unwrap_or(&name);
            identifier(short.trim_end_matches(".char"))
        })
        .collect();
    unique(names, "model")
}

/// Returns the source files of a script section.
///
/// `models` holds the model names of the model section; `ids` names the asset IDs in comments.
pub fn raise_field(
    section: &Section,
    field_name: &str,
    models: &[String],
    ids: &Names,
) -> Result<FieldFiles> {
    let code = raise::decode_all(&section.code)?;
    let pcs: Vec<usize> = code.iter().map(|decoded| decoded.pc).collect();
    let index_of: HashMap<usize, usize> = code
        .iter()
        .enumerate()
        .map(|(index, decoded)| (decoded.pc, index))
        .chain(std::iter::once((section.code.len(), code.len())))
        .collect();
    let entities = raise::entries(&code, section.code.len(), &section.tables)?;
    let names = entity_names(section);
    let model_names = model_names(field_name, models, usize::from(section.model_count));
    let text_names: Vec<String> = (0..section.texts.len())
        .map(|index| format!("dialog_{index}"))
        .collect();
    let music_names: Vec<String> = (0..section.music.len())
        .map(|slot| format!("track{slot}"))
        .collect();
    let mut usage = Usage::default();
    let mut files = Vec::new();
    for (entity, entries) in entities.entries.iter().enumerate() {
        let Some(entries) = entries else {
            continue;
        };
        let range = entries
            .iter()
            .map(|entry| entry.range.clone())
            .reduce(|a, b| a.start.min(b.start)..a.end.max(b.end))
            .unwrap_or(0..0);
        // The model of the entity names its clips.
        let model = code
            .get(range.clone())
            .unwrap_or(&[])
            .iter()
            .find(|decoded| decoded.instruction.mnemonic == "CHAR")
            .and_then(|decoded| decoded.instruction.value("model"))
            .map(usize::from);
        let raise_names = RaiseNames {
            entities: &names,
            models: &model_names,
            texts: &text_names,
            music: &music_names,
            entries: &entities.slot_names,
            entity,
            model,
        };
        let lines = raise::lines(&code, range, &raise_names, &mut usage).with_context(|| {
            format!(
                "entity {entity} ({})",
                names.get(entity).map_or("", String::as_str)
            )
        })?;
        let note = |line: &Statement| notes::note(line, ids, field_name);
        let text = raise::render_entity(entries, &lines, &pcs, &index_of, &note)
            .with_context(|| format!("entity {entity}"))?;
        files.push((names.get(entity).cloned().unwrap_or_default(), text));
    }
    let mut texts = String::from(".language text field 1\n");
    for (index, text) in section.texts.iter().enumerate() {
        let body = text
            .split_last()
            .and_then(|(_, body)| decode_field(body, &FieldDomain::Field))
            .ok_or_else(|| anyhow!("L017: text {index} has bytes without a source form"))?;
        texts.push_str(&format!("\ntext dialog_{index} {{\n{body}\n}}\n"));
    }
    let mut document = DocumentMut::new();
    document.insert("name", value(native_text(&section.name)));
    document.insert("creator", value(native_text(&section.creator)));
    document.insert("scale", value(i64::from(section.scale)));
    let mut music = ArrayOfTables::new();
    let mut tutorials: [Option<Vec<TutorialInstruction>>; 9] = std::array::from_fn(|_| None);
    for (slot, (content, name)) in section.music.iter().zip(&music_names).enumerate() {
        let mut table = Table::new();
        table.insert("name", value(name.as_str()));
        table.insert("slot", value(slot as i64));
        match content {
            // The stored byte is the song number plus 1; 0 selects no song.
            MusicSlot::Song(0) => {}
            MusicSlot::Song(stored) => {
                let song = stored - 1;
                let mut item = Value::from(i64::from(song));
                if let Some(track) = ids.track(u16::from(song)) {
                    item = item.decorated(" ", format!(" # {track}"));
                }
                table.insert("song", Item::Value(item));
            }
            MusicSlot::Tutorial(stream) => {
                // A tutorial file holds the entries `tutorial1` to `tutorial9`.
                let Some(entry) = slot
                    .checked_sub(1)
                    .and_then(|index| tutorials.get_mut(index))
                else {
                    bail!("L016: the tutorial of music slot {slot} has no source form");
                };
                *entry = Some(stream.clone());
                table.insert("tutorial", value(format!("tutorial{slot}")));
            }
        }
        music.push(table);
    }
    document.insert("music", toml_edit::Item::ArrayOfTables(music));
    let tutorial = match tutorials.iter().any(Option::is_some) {
        true => {
            let decompiled = tutorial::raise("tutorial", &TUT { tutorials })?;
            Some((decompiled.script, tutorial::render_texts(&decompiled.texts)))
        }
        false => None,
    };
    let mut list = ArrayOfTables::new();
    for (entity, name) in names.iter().enumerate() {
        let mut table = Table::new();
        table.insert("name", value(name.as_str()));
        let native = section
            .entity_names
            .get(entity)
            .map(native_text)
            .unwrap_or_default();
        if native != *name {
            table.insert("native_name", value(native));
        }
        if entities.entries.get(entity).is_some_and(Option::is_none) {
            if let Some(next) = names.get(entity + 1) {
                table.insert("code_of", value(next.as_str()));
            }
        }
        list.push(table);
    }
    document.insert("entity", toml_edit::Item::ArrayOfTables(list));
    let mut models_document = DocumentMut::new();
    let mut model_list = ArrayOfTables::new();
    for name in &model_names {
        let mut table = Table::new();
        table.insert("name", value(name.as_str()));
        model_list.push(table);
    }
    models_document.insert("model", Item::ArrayOfTables(model_list));
    let mut prefix = String::from(".language field 1\n");
    if !usage.temp.is_empty() {
        prefix.push('\n');
        for line in usage.temp.values() {
            prefix.push_str(line);
            prefix.push('\n');
        }
    }
    let usage_notes = mem::take(&mut usage.notes);
    Ok(FieldFiles {
        field: document.to_string(),
        models: models_document.to_string(),
        definitions_prefix: prefix,
        usage,
        entities: files,
        texts,
        tutorial,
        notes: entities.notes.into_iter().chain(usage_notes).collect(),
    })
}

/// Holds the source files of a field for the compiler.
pub struct FieldSources {
    /// `field.toml`.
    pub field: SourceFile,
    /// `models.toml`.
    pub models: SourceFile,
    /// `definitions.fasm`, if present.
    pub definitions: Option<SourceFile>,
    /// Entity files by entity name.
    pub entities: HashMap<String, SourceFile>,
    /// `en.fftext`.
    pub texts: SourceFile,
    /// `tutorial.tasm` and `tutorial.fftext`, if present.
    pub tutorial: Option<(SourceFile, SourceFile)>,
}

/// Returns an error diagnostic for a file.
fn file_error(source: &SourceFile, message: String) -> CheckedFile {
    CheckedFile {
        source: SourceFile::new(source.path.clone(), source.text.clone()),
        diagnostics: vec![Diagnostic::error(Code::Syntax, 0..0, message)],
    }
}

/// Describes an entity of `field.toml`.
struct EntityRecord {
    /// Script name.
    name: String,
    /// Native name.
    native: String,
    /// Name of the entity whose code this entity uses.
    code_of: Option<String>,
}

/// Describes the content of a music slot of `field.toml`.
enum MusicRecord {
    /// A song number, or `None` for no song.
    Song(Option<u8>),
    /// The name of an entry of `tutorial.tasm`.
    Tutorial(String),
}

/// Holds the values of `field.toml`.
struct FieldToml {
    /// Field name, 8 bytes.
    name: [u8; 8],
    /// Creator name, 8 bytes.
    creator: [u8; 8],
    /// Coordinate scale.
    scale: u16,
    /// Entities in native order.
    entities: Vec<EntityRecord>,
    /// Music slot names and contents in slot order.
    music: Vec<(String, MusicRecord)>,
}

/// Returns the values of `field.toml`.
fn read_field_toml(source: &SourceFile) -> Result<FieldToml, CheckedFile> {
    let document = source
        .text
        .parse::<DocumentMut>()
        .map_err(|error| file_error(source, error.message().to_string()))?;
    let text = |key: &str| -> Result<[u8; 8], CheckedFile> {
        document
            .get(key)
            .and_then(|item| item.as_str())
            .and_then(native_bytes)
            .ok_or_else(|| file_error(source, format!("`{key}` must be a text of up to 8 bytes")))
    };
    let name = text("name")?;
    let creator = text("creator")?;
    let scale = document
        .get("scale")
        .and_then(|item| item.as_integer())
        .and_then(|scale| u16::try_from(scale).ok())
        .ok_or_else(|| file_error(source, "`scale` must be 0 to 65535".to_string()))?;
    let mut entities = Vec::new();
    if let Some(list) = document
        .get("entity")
        .and_then(|item| item.as_array_of_tables())
    {
        for table in list {
            let name = table
                .get("name")
                .and_then(|item| item.as_str())
                .ok_or_else(|| file_error(source, "every `[[entity]]` needs a `name`".to_string()))?
                .to_string();
            let native = table
                .get("native_name")
                .and_then(|item| item.as_str())
                .map_or_else(|| name.clone(), str::to_string);
            let code_of = table
                .get("code_of")
                .and_then(|item| item.as_str())
                .map(str::to_string);
            entities.push(EntityRecord {
                name,
                native,
                code_of,
            });
        }
    }
    let mut music: Vec<Option<(String, MusicRecord)>> = Vec::new();
    if let Some(list) = document
        .get("music")
        .and_then(|item| item.as_array_of_tables())
    {
        for table in list {
            let name = table
                .get("name")
                .and_then(|item| item.as_str())
                .ok_or_else(|| file_error(source, "every `[[music]]` needs a `name`".to_string()))?
                .to_string();
            let slot = table
                .get("slot")
                .and_then(|item| item.as_integer())
                .and_then(|slot| usize::try_from(slot).ok())
                .filter(|slot| *slot < 0x10000)
                .ok_or_else(|| {
                    file_error(
                        source,
                        format!("music slot `{name}` needs a `slot` of 0 to 65535"),
                    )
                })?;
            let record = match (
                table.get("song").map(|item| item.as_integer()),
                table.get("tutorial").map(|item| item.as_str()),
            ) {
                (None, None) => MusicRecord::Song(None),
                // The game stores the song number plus 1 in a byte.
                (Some(Some(song)), None) => MusicRecord::Song(Some(
                    u8::try_from(song)
                        .ok()
                        .filter(|song| *song < 0xff)
                        .ok_or_else(|| {
                            file_error(source, format!("song {song} is not 0 to 254"))
                        })?,
                )),
                (None, Some(Some(entry))) => MusicRecord::Tutorial(entry.to_string()),
                _ => {
                    return Err(file_error(
                        source,
                        format!(
                            "music slot `{name}` has a `song` number or a `tutorial` name, not both"
                        ),
                    ))
                }
            };
            if music.len() <= slot {
                music.resize_with(slot + 1, || None);
            }
            let Some(cell) = music.get_mut(slot) else {
                continue;
            };
            if cell.is_some() {
                return Err(file_error(
                    source,
                    format!("music slot {slot} is defined twice"),
                ));
            }
            *cell = Some((name, record));
        }
    }
    let music = music
        .into_iter()
        .enumerate()
        .map(|(slot, record)| {
            record.ok_or_else(|| {
                file_error(
                    source,
                    format!("music slot {slot} is not defined; the slots start at 0 without gaps"),
                )
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(FieldToml {
        name,
        creator,
        scale,
        entities,
        music,
    })
}

/// Returns the model names of the `[[model]]` records of `models.toml`.
fn read_models(source: &SourceFile) -> Result<Vec<String>, CheckedFile> {
    let document = source
        .text
        .parse::<DocumentMut>()
        .map_err(|error| file_error(source, error.message().to_string()))?;
    let Some(list) = document.get("model") else {
        return Ok(Vec::new());
    };
    let names: Option<Vec<String>> = list.as_array_of_tables().and_then(|tables| {
        tables
            .iter()
            .map(|table| {
                table
                    .get("name")
                    .and_then(|item| item.as_str())
                    .map(str::to_string)
            })
            .collect()
    });
    names.ok_or_else(|| {
        file_error(
            source,
            "every `[[model]]` record needs a `name`".to_string(),
        )
    })
}

/// Returns the slot of an entry name of an entity file.
fn slot_of(name: &str) -> Option<usize> {
    match name {
        "init" | "main" => Some(0),
        "talk" => Some(1),
        "contact" => Some(2),
        "cross" => Some(3),
        "near" => Some(4),
        "enter" => Some(5),
        "leave" => Some(6),
        _ => name
            .strip_prefix("slot")
            .filter(|digits| !digits.starts_with('0'))
            .and_then(|digits| digits.parse::<usize>().ok())
            .filter(|slot| (1..32).contains(slot)),
    }
}

/// Describes a parsed entity file.
struct ParsedEntity {
    /// Entries: names with their slots, and body nodes.
    entries: Vec<(
        Vec<(String, usize)>,
        Vec<structure::Node<statement::Statement, statement::Condition>>,
    )>,
    /// Labels that the file defines.
    labels: Vec<String>,
}

/// Parses an entity file.
fn parse_entity(source: &SourceFile) -> Result<ParsedEntity, Vec<Diagnostic>> {
    let (file, mut diagnostics) = syntax::parse(&source.text);
    if !diagnostics.is_empty() {
        return Err(diagnostics);
    }
    if let Some(header) = &file.header {
        if header.language != "field" {
            diagnostics.push(Diagnostic::error(
                Code::Header,
                header.span.clone(),
                "entity files use the `field` language",
            ));
        }
    }
    let mut entries = Vec::new();
    for node in &file.nodes {
        let syntax::Node::Block { head, body, .. } = node else {
            diagnostics.push(Diagnostic::error(
                Code::Entry,
                node.span(),
                "expected an `entry` block",
            ));
            continue;
        };
        let words = structure::tokens(&file, &source.text, head);
        let texts: Vec<&str> = words.iter().map(|(word, _)| *word).collect();
        let names = match texts.as_slice() {
            ["entry", .., "{"] => words
                .get(1..words.len().saturating_sub(1))
                .filter(|names| !names.is_empty())
                .and_then(entry_names),
            _ => None,
        };
        let Some(names) = names else {
            diagnostics.push(Diagnostic::error(
                Code::Entry,
                head.span.clone(),
                "expected `entry name {` or `entry name, name[N] {`",
            ));
            continue;
        };
        let mut slots = Vec::new();
        for name in names {
            let slot = match name.number {
                Some(number) if (1..32).contains(&number) => Some(number),
                Some(_) => {
                    diagnostics.push(Diagnostic::error(
                        Code::Entry,
                        name.span,
                        format!("entry `{}` needs a slot from 1 to 31", name.name),
                    ));
                    continue;
                }
                None => slot_of(name.name),
            };
            slots.push((name.name.to_string(), slot, name.span));
        }
        let nodes = structure::parse_body(
            &file,
            &source.text,
            &DIALECT,
            body,
            &mut |words, span| statement::parse(words, span),
            &statement::parse_condition,
            &mut diagnostics,
        );
        entries.push((slots, nodes));
    }
    // A name without a fixed slot takes the lowest free slot from 7 that is
    // above the slots of the previous entry in the file.
    let mut used: BTreeSet<usize> = entries
        .iter()
        .flat_map(|(names, _)| names.iter().filter_map(|(_, slot, _)| *slot))
        .collect();
    let mut previous = 0;
    let entries: Vec<_> = entries
        .into_iter()
        .map(|(names, nodes)| {
            let mut slots = Vec::new();
            for (name, slot, span) in names {
                let slot = slot.or_else(|| {
                    let free = (previous.max(6) + 1..32).find(|slot| !used.contains(slot));
                    if let Some(free) = free {
                        used.insert(free);
                    }
                    free
                });
                match slot {
                    Some(slot) => slots.push((name, slot)),
                    None => diagnostics.push(Diagnostic::error(
                        Code::Entry,
                        span,
                        format!("entry `{name}` has no free slot above the previous entry"),
                    )),
                }
            }
            previous = slots
                .iter()
                .map(|(_, slot)| *slot)
                .max()
                .unwrap_or(previous);
            (slots, nodes)
        })
        .collect();
    let mut labels = Vec::new();
    fn walk(
        nodes: &[structure::Node<statement::Statement, statement::Condition>],
        labels: &mut Vec<String>,
    ) {
        for node in nodes {
            match node {
                structure::Node::Label { name, .. } => labels.push(name.clone()),
                structure::Node::If {
                    then, otherwise, ..
                } => {
                    walk(then, labels);
                    if let Some(otherwise) = otherwise {
                        walk(otherwise, labels);
                    }
                }
                structure::Node::While { body, .. } | structure::Node::Loop { body, .. } => {
                    walk(body, labels)
                }
                _ => {}
            }
        }
    }
    for (_, nodes) in &entries {
        walk(nodes, &mut labels);
    }
    match diagnostics
        .iter()
        .any(|diagnostic| diagnostic.severity == Severity::Error)
    {
        true => Err(diagnostics),
        false => Ok(ParsedEntity { entries, labels }),
    }
}

/// Returns the music slots of `field.toml` with the tutorials of `tutorial.tasm`.
fn compile_music(
    sources: &FieldSources,
    records: Vec<(String, MusicRecord)>,
) -> Result<Vec<MusicSlot>, Vec<CheckedFile>> {
    let mut tutorials: Option<TUT> = None;
    if records
        .iter()
        .any(|(_, record)| matches!(record, MusicRecord::Tutorial(_)))
    {
        let Some((script, captions)) = &sources.tutorial else {
            return Err(vec![file_error(
                &sources.field,
                "a music slot names a tutorial, but the field has no `tutorial.tasm`".to_string(),
            )]);
        };
        let (text_file, mut diagnostics) = syntax::text::parse(&captions.text);
        let (texts, mut found) = tutorial::texts(&text_file, &captions.text);
        diagnostics.append(&mut found);
        if !diagnostics.is_empty() {
            return Err(vec![CheckedFile {
                source: SourceFile::new(captions.path.clone(), captions.text.clone()),
                diagnostics,
            }]);
        }
        let (file, mut diagnostics) = syntax::parse(&script.text);
        if diagnostics.is_empty() {
            match tutorial::lower(&file, &script.text, &texts) {
                Ok(tut) => tutorials = Some(tut),
                Err(mut found) => diagnostics.append(&mut found),
            }
        }
        if !diagnostics.is_empty() {
            return Err(vec![CheckedFile {
                source: SourceFile::new(script.path.clone(), script.text.clone()),
                diagnostics,
            }]);
        }
    }
    let mut music = Vec::with_capacity(records.len());
    for (_, record) in records {
        music.push(match record {
            MusicRecord::Song(None) => MusicSlot::Song(0),
            MusicRecord::Song(Some(song)) => MusicSlot::Song(song + 1),
            MusicRecord::Tutorial(entry) => {
                let stream = entry
                    .strip_prefix("tutorial")
                    .and_then(|digits| digits.parse::<usize>().ok())
                    .and_then(|number| number.checked_sub(1))
                    .and_then(|index| tutorials.as_ref()?.tutorials.get(index)?.clone());
                match stream {
                    Some(stream) => MusicSlot::Tutorial(stream),
                    None => {
                        return Err(vec![file_error(
                            &sources.field,
                            format!("`tutorial.tasm` has no entry `{entry}`"),
                        )])
                    }
                }
            }
        });
    }
    Ok(music)
}

/// Returns whether a checked file has an error.
fn has_error(checked: &[CheckedFile]) -> bool {
    checked.iter().any(|file| {
        file.diagnostics
            .iter()
            .any(|diagnostic| diagnostic.severity == Severity::Error)
    })
}

/// Compiles the source files of a field to a script section.
///
/// `saved` receives the saved declarations of the field for the overlap
/// check. Returns the section with the files that have warnings, or the
/// files that have diagnostics when one of them is an error.
pub fn compile_field(
    sources: &FieldSources,
    catalog: &SavedNames,
    saved: &mut Vec<SavedDeclaration>,
) -> Result<(Section, Vec<CheckedFile>), Vec<CheckedFile>> {
    let mut checked = Vec::new();
    let FieldToml {
        name,
        creator,
        scale,
        entities: records,
        music: music_records,
    } = read_field_toml(&sources.field).map_err(|file| vec![file])?;
    let music_index: HashMap<String, usize> = music_records
        .iter()
        .enumerate()
        .map(|(slot, (name, _))| (name.clone(), slot))
        .collect();
    let music = compile_music(sources, music_records)?;
    let models = read_models(&sources.models).map_err(|file| vec![file])?;
    let mut memory = MemoryNames::default();
    if let Some(source) = &sources.definitions {
        let (file, mut diagnostics) = syntax::parse(&source.text);
        if diagnostics.is_empty() {
            for node in &file.nodes {
                let syntax::Node::Declaration(line) = node else {
                    diagnostics.push(Diagnostic::error(
                        Code::Syntax,
                        node.span(),
                        "`definitions.fasm` contains declarations only",
                    ));
                    continue;
                };
                if let Err(diagnostic) = declaration::parse(&file, &source.text, line)
                    .and_then(|declaration| memory.declare(&declaration, &source.path, catalog))
                {
                    diagnostics.push(diagnostic);
                }
            }
        }
        if !diagnostics.is_empty() {
            checked.push(CheckedFile {
                source: SourceFile::new(source.path.clone(), source.text.clone()),
                diagnostics,
            });
        }
    }
    saved.extend(memory.saved.declarations.values().cloned());
    // Texts in file order.
    let (text_file, mut text_diagnostics) = syntax::text::parse(&sources.texts.text);
    let mut texts = Vec::new();
    let mut text_index = HashMap::new();
    for block in &text_file.blocks {
        match encode_field(&sources.texts.text, &block.body, &FieldDomain::Field) {
            Ok(mut bytes) => {
                bytes.push(0xff);
                text_index.insert(block.name.clone(), texts.len());
                texts.push(bytes);
            }
            Err(mut found) => text_diagnostics.append(&mut found),
        }
    }
    if !text_diagnostics.is_empty() {
        checked.push(CheckedFile {
            source: SourceFile::new(sources.texts.path.clone(), sources.texts.text.clone()),
            diagnostics: text_diagnostics,
        });
    }
    let entity_index: HashMap<String, usize> = records
        .iter()
        .enumerate()
        .map(|(index, record)| (record.name.clone(), index))
        .collect();
    let model_index: HashMap<String, usize> = models
        .iter()
        .enumerate()
        .map(|(index, model)| (model.clone(), index))
        .collect();
    // Parse the entity files and name their entries.
    let mut parsed: Vec<Option<ParsedEntity>> = Vec::new();
    let mut entry_slots: Vec<HashMap<String, usize>> = Vec::new();
    for record in &records {
        let Some(source) = sources.entities.get(&record.name) else {
            parsed.push(None);
            entry_slots.push(HashMap::new());
            continue;
        };
        match parse_entity(source) {
            Ok(entity) => {
                let mut slots = HashMap::new();
                for (names, _) in &entity.entries {
                    for (name, slot) in names {
                        slots.insert(name.clone(), *slot);
                    }
                }
                entry_slots.push(slots);
                parsed.push(Some(entity));
            }
            Err(diagnostics) => {
                checked.push(CheckedFile {
                    source: SourceFile::new(source.path.clone(), source.text.clone()),
                    diagnostics,
                });
                parsed.push(None);
                entry_slots.push(HashMap::new());
            }
        }
    }
    if has_error(&checked) {
        return Err(checked);
    }
    // Lower the entries of each entity.
    let mut codes: Vec<Option<EntityCode>> = Vec::new();
    for (entity, (record, parsed)) in records.iter().zip(&parsed).enumerate() {
        let Some(parsed) = parsed else {
            codes.push(match record.code_of {
                Some(_) => None,
                None => Some(EntityCode {
                    init: vec![lower::Op::Instruction(super::opcodes::Instruction {
                        opcode: 0,
                        sub: None,
                        mnemonic: "RET",
                        values: Vec::new(),
                        payload: Vec::new(),
                        length: 1,
                    })],
                    main: None,
                    main_slots: Vec::new(),
                    entries: Vec::new(),
                    span: 0..0,
                }),
            });
            continue;
        };
        let names = LowerNames {
            entities: &entity_index,
            models: &model_index,
            texts: &text_index,
            music: &music_index,
            entries: &entry_slots,
            memory: &memory,
            catalog,
            entity,
        };
        let mut lowering = Lowering::new(&names, &parsed.labels);
        let mut code = EntityCode {
            init: Vec::new(),
            main: None,
            main_slots: Vec::new(),
            entries: Vec::new(),
            span: 0..0,
        };
        let mut has_init = false;
        for (entry_names, body) in &parsed.entries {
            let ops = lowering.entry(body);
            match entry_names.first().map(|(name, _)| name.as_str()) {
                Some("init") => {
                    has_init = true;
                    code.init = ops;
                }
                Some("main") => {
                    code.main = Some(ops);
                    code.main_slots = entry_names.iter().skip(1).map(|(_, slot)| *slot).collect();
                }
                _ => {
                    let slots: Vec<usize> = entry_names.iter().map(|(_, slot)| *slot).collect();
                    code.entries.push((slots, ops));
                }
            }
        }
        if !has_init {
            code.init = vec![lower::Op::Instruction(super::opcodes::Instruction {
                opcode: 0,
                sub: None,
                mnemonic: "RET",
                values: Vec::new(),
                payload: Vec::new(),
                length: 1,
            })];
        }
        if !lowering.diagnostics.is_empty() {
            if let Some(source) = sources.entities.get(&record.name) {
                checked.push(CheckedFile {
                    source: SourceFile::new(source.path.clone(), source.text.clone()),
                    diagnostics: lowering.diagnostics,
                });
            }
        }
        codes.push(Some(code));
    }
    if has_error(&checked) {
        return Err(checked);
    }
    let startable = lower::startable(&codes);
    let mut code_bytes = Vec::new();
    let mut tables = Vec::with_capacity(records.len());
    let mut pending_code_of = Vec::new();
    for (entity, code) in codes.iter().enumerate() {
        let Some(code) = code else {
            pending_code_of.push(entity);
            tables.push([0u16; 32]);
            continue;
        };
        let empty = BTreeSet::new();
        match lower::assemble(code, startable.get(entity).unwrap_or(&empty)) {
            Ok((bytes, table)) => {
                let start = code_bytes.len();
                let mut absolute = [0u16; 32];
                for (slot, offset) in table.iter().enumerate() {
                    absolute[slot] = (start + offset) as u16;
                }
                tables.push(absolute);
                // An entity with `code_of` points all its slots to this entity's start.
                for waiting in pending_code_of.drain(..) {
                    if let Some(cell) = tables.get_mut(waiting) {
                        *cell = [start as u16; 32];
                    }
                }
                code_bytes.extend_from_slice(&bytes);
            }
            Err(diagnostics) => {
                let record = records.get(entity);
                let path = record
                    .and_then(|record| sources.entities.get(&record.name))
                    .map_or(PathBuf::from("entity"), |source| source.path.clone());
                let text = record
                    .and_then(|record| sources.entities.get(&record.name))
                    .map_or(String::new(), |source| source.text.clone());
                checked.push(CheckedFile {
                    source: SourceFile::new(path, text),
                    diagnostics,
                });
            }
        }
    }
    if has_error(&checked) {
        return Err(checked);
    }
    let mut entity_names = Vec::with_capacity(records.len());
    for record in &records {
        match native_bytes(&record.native) {
            Some(bytes) => entity_names.push(bytes),
            None => {
                return Err(vec![file_error(
                    &sources.field,
                    format!("native name `{}` is longer than 8 bytes", record.native),
                )]);
            }
        }
    }
    let section = Section {
        model_count: u8::try_from(models.len())
            .map_err(|_| vec![file_error(&sources.models, "too many models".to_string())])?,
        scale,
        creator,
        name,
        entity_names,
        tables,
        code: code_bytes,
        texts,
        music,
    };
    Ok((section, checked))
}

/// Returns the sources of decompiled files for the compiler, with all saved memory in the field.
pub fn sources_of(files: &FieldFiles) -> FieldSources {
    let definitions = format!(
        "{}\n{}",
        files.definitions_prefix,
        Placement::default().owner_declarations(&files.usage.saved)
    );
    FieldSources {
        field: SourceFile::new(PathBuf::from("field.toml"), files.field.clone()),
        models: SourceFile::new(PathBuf::from("models.toml"), files.models.clone()),
        definitions: Some(SourceFile::new(
            PathBuf::from("definitions.fasm"),
            definitions,
        )),
        entities: files
            .entities
            .iter()
            .map(|(name, text)| {
                (
                    name.clone(),
                    SourceFile::new(PathBuf::from(format!("entities/{name}.fasm")), text.clone()),
                )
            })
            .collect(),
        texts: SourceFile::new(PathBuf::from("en.fftext"), files.texts.clone()),
        tutorial: files.tutorial.as_ref().map(|(script, captions)| {
            (
                SourceFile::new(PathBuf::from("tutorial.tasm"), script.clone()),
                SourceFile::new(PathBuf::from("tutorial.fftext"), captions.clone()),
            )
        }),
    }
}
