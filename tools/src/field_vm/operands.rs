//! Reports observed operand values for an opcode across FF7 field scripts.
//!
//! The tool parses every field listed in `maplist`, filters a given opcode, and
//! aggregates observed values for each operand field. Integer-like operands are
//! printed as compressed ranges (for example `3-6, 9`).

use crate::data::DataPath;

use anyhow::{anyhow, Result};
use clap::Args;
use lifestream_formats::{MapList, FLD};
use lifestream_vfs::VFSPath;
use lifestream_vm_field::{FieldOpcode, OpcodeOperandValue, ParsedArena};
use log::{error, info};
use std::collections::BTreeSet;

/// CLI arguments for opcode operand-value reporting.
#[derive(Args)]
pub struct Options {
    /// Opcode variant name selector (for example `Move` or `CC`).
    #[arg(
        short,
        long,
        conflicts_with = "opcode_hex",
        required_unless_present = "opcode_hex"
    )]
    opcode: Option<String>,

    /// Opcode byte selector in hex (for example `A8` or `0xA8`).
    #[arg(long, conflicts_with = "opcode", required_unless_present = "opcode")]
    opcode_hex: Option<String>,
}

/// Aggregated values for an opcode operand field.
struct OperandUsage {
    name: String,
    integer_values: BTreeSet<i64>,
    text_values: BTreeSet<String>,
}

/// Scan summary and operand aggregates.
struct UsageReport {
    operand_usage: Vec<OperandUsage>,
    opcode_matches: usize,
    parsed_fields: usize,
    failed_fields: usize,
}

/// Prints the operand value report for the selected opcode.
pub fn run(args: Options, data: &DataPath) -> Result<()> {
    let opcode_names = build_opcode_name_table();
    let (opcode_byte, opcode_name) = resolve_opcode_selector(
        args.opcode.as_deref(),
        args.opcode_hex.as_deref(),
        &opcode_names,
    )?;
    let report = collect_operand_usage(data, &opcode_name)?;

    print_markdown_report(
        opcode_byte,
        &opcode_name,
        &report.operand_usage,
        report.opcode_matches,
    );
    info!(
        "operand usage scan complete: opcode=0x{opcode_byte:02X} matches={} parsed_fields={} failed_fields={}",
        report.opcode_matches, report.parsed_fields, report.failed_fields
    );
    Ok(())
}

/// Builds the byte-to-variant name table used by selector resolution.
fn build_opcode_name_table() -> Vec<String> {
    let mut names = Vec::<String>::with_capacity(usize::from(u8::MAX) + 1);
    for opcode in 0u8..=u8::MAX {
        let name = FieldOpcode::variant_name_from_byte(opcode)
            .map(str::to_string)
            .unwrap_or_else(|| format!("Unknown{opcode:02X}"));
        names.push(name);
    }
    names
}

/// Resolves user input to an opcode byte and variant name.
fn resolve_opcode_selector(
    opcode_name_selector: Option<&str>,
    opcode_hex_selector: Option<&str>,
    opcode_names: &[String],
) -> Result<(u8, String)> {
    if let Some(selector) = opcode_hex_selector {
        let Some(byte) = parse_opcode_hex(selector) else {
            return Err(anyhow!("invalid hex opcode value: {selector}"));
        };

        let name = opcode_names
            .get(usize::from(byte))
            .cloned()
            .ok_or_else(|| anyhow!("opcode byte out of range: {byte}"))?;
        return Ok((byte, name));
    }

    let Some(selector) = opcode_name_selector else {
        return Err(anyhow!(
            "missing opcode selector: pass --opcode <name> or --opcode-hex <hex-byte>"
        ));
    };

    let needle = selector.to_lowercase();
    let found = opcode_names
        .iter()
        .enumerate()
        .find(|(_, name)| name.to_lowercase() == needle)
        .map(|(idx, name)| (idx as u8, name.clone()));

    found.ok_or_else(|| anyhow!("unknown opcode selector: {selector}"))
}

/// Parses a hex opcode byte (`A8` or `0xA8`).
fn parse_opcode_hex(value: &str) -> Option<u8> {
    let hex = value
        .strip_prefix("0x")
        .or_else(|| value.strip_prefix("0X"))
        .unwrap_or(value);

    if hex.is_empty()
        || hex.len() > 2
        || !hex.chars().all(|character| character.is_ascii_hexdigit())
    {
        return None;
    }

    u8::from_str_radix(hex, 16).ok()
}

/// Scans all fields and aggregates per-operand values for an opcode.
fn collect_operand_usage(data: &DataPath, target_opcode_name: &str) -> Result<UsageReport> {
    let vfs = data.vfs()?;
    let maplist = vfs.get_parsed::<MapList>("ff7/data/field/maplist")?;

    let mut operand_usage = Vec::<OperandUsage>::new();
    let mut opcode_matches = 0usize;
    let mut parsed_fields = 0usize;
    let mut failed_fields = 0usize;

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
            let Some((_, opcode)) = arena.get(pc) else {
                continue;
            };

            if opcode.variant_name() != target_opcode_name {
                continue;
            }

            opcode_matches = opcode_matches.saturating_add(1);
            for operand in opcode.operands() {
                let usage = get_or_insert_operand_usage(&mut operand_usage, operand.name);
                match operand.value {
                    OpcodeOperandValue::Integer(value) => {
                        usage.integer_values.insert(value);
                    }
                    OpcodeOperandValue::Text(value) => {
                        usage.text_values.insert(value);
                    }
                }
            }
        }
    }

    Ok(UsageReport {
        operand_usage,
        opcode_matches,
        parsed_fields,
        failed_fields,
    })
}

/// Returns mutable usage bucket by operand name, creating it when missing.
fn get_or_insert_operand_usage<'a>(
    usage: &'a mut Vec<OperandUsage>,
    name: &str,
) -> &'a mut OperandUsage {
    if let Some(index) = usage.iter().position(|entry| entry.name == name) {
        return &mut usage[index];
    }
    usage.push(OperandUsage {
        name: name.to_string(),
        integer_values: BTreeSet::new(),
        text_values: BTreeSet::new(),
    });
    let last_index = usage.len().saturating_sub(1);
    &mut usage[last_index]
}

/// Prints the operand usage report as markdown.
fn print_markdown_report(
    opcode_byte: u8,
    opcode_name: &str,
    usage: &[OperandUsage],
    matches: usize,
) {
    println!("# Opcode Operand Values\n");
    println!("- Opcode: `0x{opcode_byte:02X}` (`{opcode_name}`)");
    println!("- Matches: {matches}\n");
    println!("| Operand | Used values |\n| --- | --- |");

    if usage.is_empty() {
        println!("| _none_ | _opcode has no operands_ |");
        return;
    }

    for operand in usage {
        let values = format_operand_values(operand).replace('|', "\\|");
        println!("| `{}` | {} |", operand.name, values);
    }
}

/// Formats all observed values for an operand.
fn format_operand_values(operand: &OperandUsage) -> String {
    let mut parts = Vec::<String>::new();
    if !operand.integer_values.is_empty() {
        parts.push(format_integer_ranges(&operand.integer_values));
    }
    if !operand.text_values.is_empty() {
        parts.push(
            operand
                .text_values
                .iter()
                .cloned()
                .collect::<Vec<String>>()
                .join(", "),
        );
    }
    parts.join("; ")
}

/// Formats sorted integers as compressed ranges (for example `3-6, 9`).
fn format_integer_ranges(values: &BTreeSet<i64>) -> String {
    let ordered = values.iter().copied().collect::<Vec<i64>>();
    if ordered.is_empty() {
        return String::new();
    }

    let mut ranges = Vec::<String>::new();
    let mut run_start = ordered[0];
    let mut run_end = ordered[0];
    for value in ordered.into_iter().skip(1) {
        if value.checked_sub(run_end) == Some(1) {
            run_end = value;
            continue;
        }
        ranges.push(format_range(run_start, run_end));
        run_start = value;
        run_end = value;
    }
    ranges.push(format_range(run_start, run_end));
    ranges.join(", ")
}

/// Formats an integer range.
fn format_range(start: i64, end: i64) -> String {
    if start == end {
        return start.to_string();
    }
    format!("{start}-{end}")
}
