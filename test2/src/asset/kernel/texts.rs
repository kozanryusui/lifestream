//! Writes and reads `kernel/texts/<table>.fftext`, the 18 text tables of `kernel2.bin`.
//!
//! Each file holds one table; a `text` block is an entry, in native ID order.
//! Entry names are the identifiers of the records that the table describes,
//! so that a description and a name share the name of their record. The
//! battle messages use the `battle` domain; the other tables use `kernel`.
//!
//! The compiler writes each table as a `u16` offset table followed by the
//! entries with their `0xFF` terminators, without shared entries. The
//! `KERNEL.BIN` text sections get the same tables, padded with `0xFF` to an
//! even length. The PC game replaces those sections with the `kernel2.bin`
//! text at startup, so the stock compression and spelling of the
//! `KERNEL.BIN` copies are not kept.

use crate::asset::battle::table_entry;
use crate::asset::kernel::identifiers;
use crate::diagnostic::{Code, Diagnostic};
use crate::lang::text::{decode_battle, encode_battle};
use crate::project::CheckedFile;
use crate::source::SourceFile;
use crate::syntax;

use anyhow::{Context, Result};
use lifestream_formats::kernel::TextArchive;
use std::collections::HashSet;
use std::fmt::Write;
use std::fs;
use std::path::Path;
use std::result;

/// File name, domain, entry count, and the table that names the entries, of each table.
pub const TABLES: [(&str, &str, usize, usize); 18] = [
    ("command_descriptions", "kernel", 32, 8),
    ("skill_descriptions", "kernel", 256, 9),
    ("item_descriptions", "kernel", 128, 10),
    ("weapon_descriptions", "kernel", 128, 11),
    ("armor_descriptions", "kernel", 32, 12),
    ("accessory_descriptions", "kernel", 32, 13),
    ("materia_descriptions", "kernel", 96, 14),
    ("key_item_descriptions", "kernel", 64, 15),
    ("command_names", "kernel", 32, 8),
    ("skill_names", "kernel", 256, 9),
    ("item_names", "kernel", 128, 10),
    ("weapon_names", "kernel", 128, 11),
    ("armor_names", "kernel", 32, 12),
    ("accessory_names", "kernel", 32, 13),
    ("materia_names", "kernel", 96, 14),
    ("key_item_names", "kernel", 64, 15),
    ("battle_messages", "battle", 128, 16),
    ("summon_names", "kernel", 16, 17),
];

/// Family name for empty entry names of the naming tables.
fn family(table: usize) -> &'static str {
    match table {
        8 => "command",
        9 => "skill",
        10 => "item",
        11 => "weapon",
        12 => "armor",
        13 => "accessory",
        14 => "materia",
        15 => "key_item",
        16 => "message",
        _ => "summon",
    }
}

/// Returns the entry names of every naming table, by table index.
fn entry_names(texts: &TextArchive) -> Vec<Vec<String>> {
    (0..TABLES.len())
        .map(|table| {
            let count = TABLES[table].2;
            let bytes = texts
                .tables
                .get(table)
                .map(Vec::as_slice)
                .unwrap_or_default();
            let names: Vec<String> = (0..count)
                .map(|index| {
                    // Battle messages have no names of their own; the window color is not part of a name.
                    if table == 16 {
                        return String::new();
                    }
                    let entry = table_entry(bytes, index).unwrap_or_default();
                    let entry = entry.strip_prefix(&[0xF8, 0x02]).unwrap_or(entry);
                    decode_battle(entry).unwrap_or_default()
                })
                .collect();
            identifiers(&names, family(table))
        })
        .collect()
}

/// Writes the 18 text files into `catalog/kernel/texts/`.
pub fn decompile(texts: &TextArchive, catalog: &Path) -> Result<()> {
    let folder = catalog.join("kernel").join("texts");
    fs::create_dir_all(&folder)?;
    let names = entry_names(texts);
    for (table, (file, domain, count, naming)) in TABLES.iter().enumerate() {
        let bytes = texts
            .tables
            .get(table)
            .context("kernel2.bin has fewer tables")?;
        let mut out = format!(".language text {domain} 1\n");
        let list = names.get(*naming).context("missing name table")?;
        for index in 0..*count {
            let entry = table_entry(bytes, index)
                .with_context(|| format!("{file}: entry {index} has no terminator"))?;
            let body = decode_battle(entry).with_context(|| {
                format!("{file}: entry {index} has bytes without a source form")
            })?;
            let name = list.get(index).map_or("", String::as_str);
            let _ = write!(out, "\ntext {name} {{\n{body}\n}}\n");
        }
        fs::write(folder.join(format!("{file}.fftext")), out)?;
    }
    Ok(())
}

/// Returns a table of encoded entries: the offset table and the terminated entries.
fn table_bytes(entries: &[Vec<u8>]) -> Result<Vec<u8>> {
    let mut offsets = Vec::with_capacity(2 * entries.len());
    let mut body = Vec::new();
    let start = 2 * entries.len();
    for entry in entries {
        offsets.extend_from_slice(&u16::try_from(start + body.len())?.to_le_bytes());
        body.extend_from_slice(entry);
        body.push(0xFF);
    }
    offsets.extend_from_slice(&body);
    Ok(offsets)
}

/// Size of the buffer that the PC game loads the decoded `kernel2.bin` stream into, in bytes.
pub const STAGING_BYTES: usize = 27_648;

/// Most encoded bytes of a text entry, terminator included: the game expands texts in 256-byte buffers.
pub const ENTRY_BYTES: usize = 256;

/// Encoded tables of a compilation.
pub struct CompiledTexts {
    /// Most encoded bytes of an entry, terminator included.
    pub longest_entry: usize,
    /// The 18 tables of `kernel2.bin`.
    pub kernel2: TextArchive,
    /// The 18 text sections of `KERNEL.BIN`.
    pub kernel: Vec<Vec<u8>>,
}

/// Returns the encoded tables of `catalog/kernel/texts/`, or the files with problems.
pub fn compile(catalog: &Path) -> Result<result::Result<CompiledTexts, Vec<CheckedFile>>> {
    let folder = catalog.join("kernel").join("texts");
    let mut failed = Vec::new();
    let mut tables = Vec::with_capacity(TABLES.len());
    let mut longest = 0;
    for (file, domain, count, _) in TABLES {
        let path = folder.join(format!("{file}.fftext"));
        let text =
            fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
        let (parsed, mut diagnostics) = syntax::text::parse(&text);
        if parsed.domain.as_deref() != Some(domain) && diagnostics.is_empty() {
            diagnostics.push(Diagnostic::error(
                Code::Header,
                0..0,
                format!("this table uses the `{domain}` domain"),
            ));
        }
        if parsed.blocks.len() != count {
            diagnostics.push(Diagnostic::error(
                Code::Length,
                0..0,
                format!("this table needs {count} texts, one per native ID"),
            ));
        }
        let mut seen = HashSet::new();
        let mut entries = Vec::with_capacity(count);
        for block in &parsed.blocks {
            if !seen.insert(block.name.clone()) {
                diagnostics.push(Diagnostic::error(
                    Code::Name,
                    block.name_span.clone(),
                    format!("text `{}` is defined twice", block.name),
                ));
            }
            match encode_battle(&text, &block.body) {
                Ok(bytes) if bytes.len() < ENTRY_BYTES => entries.push(bytes),
                Ok(bytes) => diagnostics.push(Diagnostic::error(
                    Code::Length,
                    block.body.clone(),
                    format!(
                        "the text has {} bytes; the game expands at most {} bytes with its terminator",
                        bytes.len(),
                        ENTRY_BYTES
                    ),
                )),
                Err(mut found) => diagnostics.append(&mut found),
            }
        }
        if !diagnostics.is_empty() {
            failed.push(CheckedFile {
                source: SourceFile::new(path, text),
                diagnostics,
            });
            continue;
        }
        longest = longest.max(
            entries
                .iter()
                .map(|entry| entry.len() + 1)
                .max()
                .unwrap_or(0),
        );
        tables.push(table_bytes(&entries)?);
    }
    if !failed.is_empty() {
        return Ok(Err(failed));
    }
    // KERNEL.BIN text sections have an even length.
    let kernel = tables
        .iter()
        .map(|table| {
            let mut table = table.clone();
            if table.len() % 2 == 1 {
                table.push(0xFF);
            }
            table
        })
        .collect();
    Ok(Ok(CompiledTexts {
        longest_entry: longest,
        kernel2: TextArchive { tables },
        kernel,
    }))
}
