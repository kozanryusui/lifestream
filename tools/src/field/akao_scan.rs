//! Reports the byte layout of field AKAO entries across an installed archive.
//!
//! The command owns its scan records and emits JSON. The layout reader keeps
//! section-relative offsets and checks declared block lengths against physical
//! pointer extents. It does not change installed data.

mod dialog;
mod layout;

use self::layout::{FieldLayout, PhysicalBlock};
use crate::data::DataPath;

use anyhow::{Context, Result};
use clap::Args;
use lifestream_formats::common::compression::decompress_lzss;
use lifestream_formats::LGP;
use lifestream_vfs::resolve_data_root;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::PathBuf;

/// Selects the JSON report destination and per-field detail.
#[derive(Args)]
pub struct Options {
    /// Includes section-relative offsets and byte classifications for every entry.
    #[arg(long)]
    details: bool,
    /// Writes JSON to this path instead of standard output.
    #[arg(long)]
    output: Option<PathBuf>,
}

/// Contains archive coverage, aggregate statistics, and optional field records.
#[derive(Serialize)]
struct Report {
    /// Archive member count, including `maplist`.
    archive_members: usize,
    /// Names deliberately excluded from the field scan.
    excluded_members: Vec<String>,
    /// Number of members whose script section passes structural bounds checks.
    fields: usize,
    /// Members that fail decompression or structural bounds checks.
    failures: BTreeMap<String, String>,
    /// Histogram of AKAO pointer-table lengths.
    entry_count_histogram: BTreeMap<usize, usize>,
    /// Histogram of signatures, counting pointer-table slots.
    signature_histogram: BTreeMap<String, usize>,
    /// Histogram of pointer residues modulo four, counting physical blocks.
    alignment_histogram: BTreeMap<usize, usize>,
    /// Histogram of physical extents minus declared block sizes in bytes.
    declared_delta_histogram: BTreeMap<i64, usize>,
    /// Histogram of bytes between the script payload end and the next section.
    section_gap_histogram: BTreeMap<i64, usize>,
    /// Histogram of dialog table classifications.
    dialog_histogram: BTreeMap<String, usize>,
    /// Histogram of bytes between known dialog ends and the first AKAO pointer.
    dialog_gap_histogram: BTreeMap<i64, usize>,
    /// Fields with pointer-table slots that refer to the same byte offset.
    fields_with_aliases: Vec<String>,
    /// Fields whose pointer table is not in ascending offset order.
    fields_with_unsorted_pointers: Vec<String>,
    /// Groups of byte-identical physical extents at distinct offsets.
    duplicate_physical_groups: Vec<Vec<String>>,
    /// Groups of byte-identical declared blocks that fit inside their extents.
    duplicate_declared_groups: Vec<Vec<String>>,
    /// Physical-extent duplicate groups containing distinct offsets in a field.
    same_field_duplicate_groups: Vec<Vec<String>>,
    /// Detailed layouts included when requested by [`Options::details`].
    #[serde(skip_serializing_if = "Option::is_none")]
    layouts: Option<Vec<FieldLayout>>,
}

/// Scans field members, lists excluded archive metadata and assets, and writes JSON.
pub fn run(options: Options, data: &DataPath) -> Result<()> {
    let root = resolve_data_root(&data.data_path)?;
    let archive = LGP::from_path(root.join("field/flevel.lgp"))?;
    let mut names: Vec<_> = archive.file_list().map(str::to_owned).collect();
    names.sort();
    let mut report = Report {
        archive_members: names.len(),
        excluded_members: Vec::new(),
        fields: 0,
        failures: BTreeMap::new(),
        entry_count_histogram: BTreeMap::new(),
        signature_histogram: BTreeMap::new(),
        alignment_histogram: BTreeMap::new(),
        declared_delta_histogram: BTreeMap::new(),
        section_gap_histogram: BTreeMap::new(),
        dialog_histogram: BTreeMap::new(),
        dialog_gap_histogram: BTreeMap::new(),
        fields_with_aliases: Vec::new(),
        fields_with_unsorted_pointers: Vec::new(),
        duplicate_physical_groups: Vec::new(),
        duplicate_declared_groups: Vec::new(),
        same_field_duplicate_groups: Vec::new(),
        layouts: options.details.then(Vec::new),
    };
    let mut physical = BTreeMap::<Vec<u8>, Vec<String>>::new();
    let mut declared = BTreeMap::<Vec<u8>, Vec<String>>::new();
    for name in names {
        if name.eq_ignore_ascii_case("maplist")
            || name.ends_with(".tex")
            || name.ends_with(".tut")
            || name.eq_ignore_ascii_case("flevel.siz")
        {
            report.excluded_members.push(name);
            continue;
        }
        let result = archive
            .get(&name)
            .and_then(|bytes| decompress_lzss(&bytes))
            .and_then(|bytes| layout::scan(&name, &bytes));
        let (field, blocks) = match result {
            Ok(value) => value,
            Err(error) => {
                report.failures.insert(name, format!("{error:#}"));
                continue;
            }
        };
        report.fields += 1;
        *report
            .entry_count_histogram
            .entry(field.entries.len())
            .or_default() += 1;
        *report
            .dialog_histogram
            .entry(field.dialog.status.clone())
            .or_default() += 1;
        if let Some(gap) = field.section_gap {
            *report.section_gap_histogram.entry(gap).or_default() += 1;
        }
        if let Some(gap) = field.dialog.gap_to_first_block {
            *report.dialog_gap_histogram.entry(gap).or_default() += 1;
        }
        if !field.aliases.is_empty() {
            report.fields_with_aliases.push(name.clone());
        }
        if !field.pointers_sorted {
            report.fields_with_unsorted_pointers.push(name.clone());
        }
        for entry in &field.entries {
            *report
                .signature_histogram
                .entry(entry.signature.clone())
                .or_default() += 1;
        }
        for PhysicalBlock {
            offset,
            bytes,
            declared_size,
        } in blocks
        {
            *report.alignment_histogram.entry(offset % 4).or_default() += 1;
            let owner = format!("{name}@{offset}");
            if let Some(size) = declared_size {
                let delta = i64::try_from(bytes.len())? - i64::try_from(size)?;
                *report.declared_delta_histogram.entry(delta).or_default() += 1;
                if let Some(block) = bytes.get(..size) {
                    declared
                        .entry(block.to_vec())
                        .or_default()
                        .push(owner.clone());
                }
            }
            physical.entry(bytes).or_default().push(owner);
        }
        if let Some(layouts) = &mut report.layouts {
            layouts.push(field);
        }
    }
    report.duplicate_physical_groups = physical.into_values().filter(|v| v.len() > 1).collect();
    report.duplicate_declared_groups = declared.into_values().filter(|v| v.len() > 1).collect();
    for group in &report.duplicate_physical_groups {
        let fields: BTreeSet<_> = group
            .iter()
            .filter_map(|s| s.rsplit_once('@').map(|p| p.0))
            .collect();
        if fields.len() < group.len() {
            report.same_field_duplicate_groups.push(group.clone());
        }
    }
    let mut output: Box<dyn Write> = match options.output {
        Some(path) => Box::new(BufWriter::new(
            File::create(&path).with_context(|| format!("cannot create {}", path.display()))?,
        )),
        None => Box::new(BufWriter::new(io::stdout().lock())),
    };
    serde_json::to_writer_pretty(&mut output, &report)?;
    writeln!(output)?;
    output.flush()?;
    Ok(())
}
