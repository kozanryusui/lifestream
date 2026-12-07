//! Compares the command tables of the languages with their reference documents.
//!
//! The reference documents stay handwritten. This check reads the command
//! tables of each document: the Markdown tables whose first header cell is
//! `Command`, `Operation`, `Instruction`, or `Statement`, with three or more
//! columns. Each name in backticks in the first cell of a row is a
//! documented command. The check reports commands that the compiler accepts
//! but the reference does not list, and documented commands that the
//! compiler does not accept, unless the row's status is `absent`.
//!
//! [`opcode_indexes`] compares the opcode index of `FIELD_REFERENCE.md` with
//! the field VM's opcode table, and the command index of
//! `WORLD_REFERENCE.md` with the world command words.

use crate::lang::{actor, battle_ai, camera, field, tutorial, world};
use lifestream_vm_field::opcode_table::{KAWAI, OPCODES, SPECIALS};

use anyhow::{Context, Result};
use std::collections::BTreeSet;
use std::fs;
use std::mem;
use std::path::Path;

/// Lists the first header cells of command tables.
const COMMAND_HEADERS: [&str; 4] = ["Command", "Operation", "Instruction", "Statement"];

/// Describes a difference between a command table and its reference.
pub struct Mismatch {
    /// Language name as in `--language`.
    pub language: &'static str,
    /// Reference file name.
    pub document: &'static str,
    /// Command name.
    pub command: String,
    /// Whether the compiler accepts the command; otherwise only the reference lists it.
    pub in_compiler: bool,
}

/// Returns the cells of a Markdown table row, without the outer pipes.
fn cells(line: &str) -> Vec<String> {
    let inner = line.trim().trim_start_matches('|').trim_end_matches('|');
    let mut out = Vec::new();
    let mut cell = String::new();
    let mut escaped = false;
    for c in inner.chars() {
        match (c, escaped) {
            ('\\', false) => {
                escaped = true;
                cell.push(c);
            }
            ('|', false) => out.push(mem::take(&mut cell).trim().to_string()),
            _ => {
                escaped = false;
                cell.push(c);
            }
        }
    }
    out.push(cell.trim().to_string());
    out
}

/// Returns the names in backticks of a cell.
fn names(cell: &str) -> Vec<String> {
    cell.split('`')
        .skip(1)
        .step_by(2)
        .map(|name| {
            // `request target.event` and `name(...)` name the command by their first word.
            name.split([' ', '(']).next().unwrap_or("").to_string()
        })
        .filter(|name| !name.is_empty())
        .collect()
}

/// Returns the documented commands of a reference and the commands marked `absent`.
fn documented(text: &str) -> (BTreeSet<String>, BTreeSet<String>) {
    let mut listed = BTreeSet::new();
    let mut absent = BTreeSet::new();
    let mut in_table = false;
    let mut status_column = None;
    for line in text.lines() {
        if !line.trim_start().starts_with('|') {
            in_table = false;
            continue;
        }
        let row = cells(line);
        if !in_table {
            in_table = true;
            let command_table = row.len() >= 3
                && row
                    .first()
                    .is_some_and(|first| COMMAND_HEADERS.contains(&first.as_str()));
            status_column = match command_table {
                true => Some(row.iter().position(|cell| cell == "Status")),
                false => None,
            };
            continue;
        }
        let Some(status) = status_column else {
            continue;
        };
        if row.first().is_some_and(|first| first.starts_with("---")) {
            continue;
        }
        let is_absent = status
            .and_then(|column| row.get(column))
            .is_some_and(|cell| cell.contains("absent"));
        for name in row.first().map(|first| names(first)).unwrap_or_default() {
            match is_absent {
                true => absent.insert(name),
                false => listed.insert(name),
            };
        }
    }
    (listed, absent)
}

/// Compares every language with its reference in `docs` and returns the differences.
pub fn check(docs: &Path) -> Result<Vec<Mismatch>> {
    let languages: [(&'static str, &'static str, Vec<&'static str>); 6] = [
        ("tutorial", "TUTORIAL.md", tutorial::command_names()),
        ("camera", "CAMERA.md", camera::command_names()),
        ("actor", "ACTOR_REFERENCE.md", actor::command_names()),
        (
            "battle-ai",
            "BATTLE_AI_REFERENCE.md",
            battle_ai::command_names(),
        ),
        ("world", "WORLD_REFERENCE.md", world::command_names()),
        ("field", "FIELD_REFERENCE.md", field::command_names()),
    ];
    let mut mismatches = Vec::new();
    for (language, document, commands) in languages {
        let path = docs.join(document);
        let text =
            fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
        let (listed, absent) = documented(&text);
        let accepted: BTreeSet<String> = commands.iter().map(|name| name.to_string()).collect();
        for command in accepted.difference(&listed) {
            mismatches.push(Mismatch {
                language,
                document,
                command: command.clone(),
                in_compiler: true,
            });
        }
        for command in listed.difference(&accepted) {
            if !absent.contains(command) {
                mismatches.push(Mismatch {
                    language,
                    document,
                    command: command.clone(),
                    in_compiler: false,
                });
            }
        }
    }
    Ok(mismatches)
}

/// Returns the rows of the Markdown table that follows `heading`, without the header and divider.
fn index_rows(text: &str, heading: &str) -> Vec<Vec<String>> {
    text.lines()
        .skip_while(|line| line.trim() != heading)
        .skip_while(|line| !line.trim_start().starts_with('|'))
        .take_while(|line| line.trim_start().starts_with('|'))
        .skip(2)
        .map(cells)
        .collect()
}

/// Returns the code spans of a cell without backticks, split at spaces.
fn code(cell: &str) -> Vec<String> {
    cell.trim()
        .trim_matches('`')
        .split_whitespace()
        .map(str::to_string)
        .collect()
}

/// Parses a hexadecimal `0x..` value.
fn hex(text: &str) -> Option<u16> {
    u16::from_str_radix(text.trim_start_matches("0x").trim_start_matches("0X"), 16).ok()
}

/// Compares the opcode indexes of the field and world references with the opcode tables.
///
/// Returns one line per difference.
pub fn opcode_indexes(docs: &Path) -> Result<Vec<String>> {
    let read = |document: &str| {
        let path = docs.join(document);
        fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))
    };
    let mut differences = Vec::new();

    // Field: the byte cell holds one byte, or `0x0F` and the SPECIAL sub-opcode.
    let mut expected: BTreeSet<(Vec<u16>, String)> = OPCODES
        .iter()
        .chain([&KAWAI])
        .map(|row| (vec![u16::from(row.byte)], row.mnemonic.to_string()))
        .collect();
    expected.extend(SPECIALS.iter().map(|row| {
        (
            vec![0x0f, u16::from(row.byte)],
            format!("SPECIAL {}", row.mnemonic),
        )
    }));
    let documented: BTreeSet<(Vec<u16>, String)> =
        index_rows(&read("FIELD_REFERENCE.md")?, "## Opcode index")
            .iter()
            .filter_map(|row| {
                let bytes = code(row.first()?)
                    .iter()
                    .map(|byte| hex(byte))
                    .collect::<Option<_>>()?;
                let mnemonic = code(row.get(1)?).join(" ");
                // Unused bytes have no table row.
                (mnemonic != "unused").then_some((bytes, mnemonic))
            })
            .collect();
    for (bytes, mnemonic) in expected.difference(&documented) {
        differences.push(format!("field opcode {bytes:02x?} `{mnemonic}`: the opcode table has it; FIELD_REFERENCE.md does not list it"));
    }
    for (bytes, mnemonic) in documented.difference(&expected) {
        differences.push(format!("field opcode {bytes:02x?} `{mnemonic}`: FIELD_REFERENCE.md lists it; the opcode table does not have it"));
    }

    // World: each row holds two word and source pairs; `absent` words have no command.
    let words: BTreeSet<(u16, String)> = world::command_words()
        .into_iter()
        .map(|(word, name)| (word, name.to_string()))
        .collect();
    let documented: BTreeSet<(u16, String)> =
        index_rows(&read("WORLD_REFERENCE.md")?, "## Command index")
            .iter()
            .flat_map(|row| row.chunks(2).map(<[String]>::to_vec).collect::<Vec<_>>())
            .filter_map(|pair| {
                let word = hex(code(pair.first()?).first()?)?;
                let source = code(pair.get(1)?).join(" ");
                (source != "absent").then_some((word, source))
            })
            .collect();
    for (word, name) in words.difference(&documented) {
        differences.push(format!("world word {word:#05x} `{name}`: the command table has it; WORLD_REFERENCE.md does not list it"));
    }
    for (word, name) in documented.difference(&words) {
        differences.push(format!("world word {word:#05x} `{name}`: WORLD_REFERENCE.md lists it; the command table does not have it"));
    }
    Ok(differences)
}
