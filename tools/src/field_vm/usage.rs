//! Generates a markdown table with per-opcode usage counts across FF7 fields.
//!
//! The tool scans every field listed in `maplist`, parses each script arena
//! once, and counts opcode magic bytes as they appear in the parsed arena.
//! It prints a markdown table that can be pasted into design notes or docs.

use crate::data::DataPath;

use anyhow::Result;
use binrw::{BinRead, Endian};
use clap::Args;
use lifestream_formats::{MapList, FLD};
use lifestream_vfs::VFSPath;
use lifestream_vm_field::{FieldOpcode, ParsedArena};
use log::{error, info};
use std::io::Cursor;

/// CLI arguments for opcode usage reporting.
#[derive(Args)]
pub struct Options {
    /// Omit opcodes that never appear in parsed field arenas.
    #[arg(long, default_value_t = false)]
    omit_zero_rows: bool,
}

/// Aggregated opcode usage statistics.
struct UsageStats {
    counts: Vec<usize>,
    variant_names: Vec<Option<String>>,
    parsed_fields: usize,
    failed_fields: usize,
    total_opcodes: usize,
}

/// Prints the opcode usage table for all fields.
pub fn run(args: Options, data: &DataPath) -> Result<()> {
    let opcode_names = build_opcode_name_table();
    let stats = collect_usage_stats(data)?;

    print_markdown_table(
        &opcode_names,
        &stats.counts,
        &stats.variant_names,
        stats.total_opcodes,
        args.omit_zero_rows,
    );

    info!(
        "opcode usage scan complete: parsed_fields={} failed_fields={} total_opcodes={}",
        stats.parsed_fields, stats.failed_fields, stats.total_opcodes
    );
    Ok(())
}

/// Builds a best-effort opcode byte to variant-name table.
///
/// Each opcode byte is decoded with zeroed operands. Most opcodes decode to a
/// stable variant name directly. For decoding failures, a fallback name is
/// emitted so the markdown output stays complete.
fn build_opcode_name_table() -> Vec<String> {
    let mut names = Vec::<String>::with_capacity(usize::from(u8::MAX) + 1);
    for opcode in 0u8..=u8::MAX {
        let mut bytes = [0u8; 64];
        bytes[0] = opcode;
        let mut cursor = Cursor::new(bytes);

        let name = match FieldOpcode::read_options(&mut cursor, Endian::Little, ()) {
            Ok(decoded) => decoded.variant_name().to_string(),
            Err(_) => format!("Unknown{opcode:02X}"),
        };
        names.push(name);
    }
    names
}

/// Scans all fields and counts parsed opcode bytes.
fn collect_usage_stats(data: &DataPath) -> Result<UsageStats> {
    let vfs = data.vfs()?;
    let maplist_path = VFSPath::from("ff7/data/field/maplist");
    let maplist = vfs.get_parsed::<MapList>(&maplist_path)?;

    let mut counts = vec![0usize; usize::from(u8::MAX) + 1];
    let mut variant_names = vec![None::<String>; usize::from(u8::MAX) + 1];
    let mut parsed_fields = 0usize;
    let mut failed_fields = 0usize;
    let mut total_opcodes = 0usize;

    for field_name in &maplist.fields {
        let field_path = VFSPath::from(format!("ff7/data/field/{field_name}"));
        if !vfs.file_exists(&field_path) {
            continue;
        }

        let field = vfs.get_parsed::<FLD>(&field_path)?;
        let arena =
            match ParsedArena::from_entities_and_bytecode(&field.entities, &field.script_arena) {
                Ok(arena) => arena,
                Err(parse_error) => {
                    failed_fields = failed_fields.saturating_add(1);
                    error!("parse failed field={}: {}", field.name, parse_error);
                    continue;
                }
            };

        parsed_fields = parsed_fields.saturating_add(1);
        for pc in 0..arena.len() {
            let Some((offset, opcode)) = arena.get(pc) else {
                continue;
            };

            let Some(opcode_byte) = field.script_arena.get(*offset) else {
                error!(
                    "opcode offset out of bounds field={} offset={} arena_len={}",
                    field.name,
                    offset,
                    field.script_arena.len()
                );
                continue;
            };

            let index = usize::from(*opcode_byte);
            if let Some(count) = counts.get_mut(index) {
                *count = count.saturating_add(1);
            }
            if let Some(name_slot) = variant_names.get_mut(index) {
                if name_slot.is_none() {
                    *name_slot = Some(opcode.variant_name().to_string());
                }
            }
            total_opcodes = total_opcodes.saturating_add(1);
        }
    }

    Ok(UsageStats {
        counts,
        variant_names,
        parsed_fields,
        failed_fields,
        total_opcodes,
    })
}

/// Prints opcode usage as a markdown table.
fn print_markdown_table(
    opcode_names: &[String],
    counts: &[usize],
    variant_names: &[Option<String>],
    total: usize,
    omit_zero_rows: bool,
) {
    println!("| Opcode | Variant | Count | Share |\n| --- | --- | ---: | ---: |");

    for opcode in 0u8..=u8::MAX {
        let index = usize::from(opcode);
        let count = counts.get(index).copied().unwrap_or(0);
        if omit_zero_rows && count == 0 {
            continue;
        }

        let name = match variant_names.get(index).and_then(|name| name.as_ref()) {
            Some(name) => name.clone(),
            None => opcode_names
                .get(index)
                .cloned()
                .unwrap_or_else(|| format!("Unknown{opcode:02X}")),
        };
        let share = if total == 0 {
            0.0
        } else {
            (count as f64 * 100.0) / total as f64
        };

        println!("| `0x{opcode:02X}` | `{name}` | {count} | {share:.4}% |");
    }
}
