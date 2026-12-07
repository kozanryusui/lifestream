//! Derives canonical LGP tables and member offsets.
//!
//! The layout follows the game's two-character filename buckets. Primary TOC
//! records are sorted by bucket so each shortcut entry describes a contiguous
//! range.

use super::hash::hash_bucket;
use anyhow::{bail, Context, Result};
use std::collections::BTreeMap;

/// Number of fixed shortcut records stored in every LGP archive.
const SHORTCUT_COUNT: usize = 900;
/// Bytes before the primary TOC: format value, company name, and file count.
const HEADER_SIZE: u64 = 16;
/// Bytes in a primary TOC record.
const TOC_ENTRY_SIZE: u64 = 27;
/// Bytes in the fixed filename shortcut table.
const SHORTCUT_TABLE_SIZE: u64 = 3600;
/// Bytes in a member record before its payload.
const MEMBER_HEADER_SIZE: u64 = 24;

/// Borrows a logical path and payload length from the archive model.
pub(super) struct WriteEntry<'a> {
    /// Lowercase slash-separated path used for TOC and conflict generation.
    pub(super) path: &'a str,
    /// Member payload length in bytes.
    pub(super) length: u64,
}

/// Stores all derived tables required to emit an archive.
pub(super) struct ArchiveLayout {
    /// Primary TOC records in filename-bucket order.
    pub(super) entries: Vec<TocLayoutEntry>,
    /// Fixed filename shortcut table in row-major order.
    pub(super) shortcuts: Vec<ShortcutEntry>,
    /// Duplicate-basename directory groups.
    pub(super) conflicts: Vec<ConflictGroup>,
}

/// Stores a primary TOC record and its payload source.
pub(super) struct TocLayoutEntry {
    /// Index into the writer's borrowed input members.
    pub(super) source_index: usize,
    /// Basename written into the primary TOC and member header.
    pub(super) basename: String,
    /// Absolute byte offset of the member header from the archive start.
    pub(super) member_offset: u32,
    /// One-based conflict group, or zero when the basename is unique.
    pub(super) conflict_group: u16,
}

/// Stores a filename shortcut range into the primary TOC.
pub(super) struct ShortcutEntry {
    /// One-based index of the first primary TOC candidate, or zero for an empty bucket.
    pub(super) first_index: u16,
    /// Number of consecutive primary TOC candidates in the bucket.
    pub(super) count: u16,
}

/// Stores directory disambiguation records for a duplicate basename.
pub(super) struct ConflictGroup {
    /// Directory records associated with primary TOC entries.
    pub(super) entries: Vec<ConflictEntry>,
}

/// Associates a directory with a primary TOC record.
pub(super) struct ConflictEntry {
    /// Slash-separated directory path without the basename.
    pub(super) directory: String,
    /// Zero-based primary TOC index selected for the directory.
    pub(super) toc_index: u16,
}

/// Derives all tables and offsets for canonical archive output.
pub(super) fn prepare_archive(entries: &[WriteEntry<'_>]) -> Result<ArchiveLayout> {
    if entries.len() > usize::from(u16::MAX) {
        bail!("LGP shortcut indices support at most {} members", u16::MAX);
    }
    let mut order = Vec::with_capacity(entries.len());
    for (source_index, entry) in entries.iter().enumerate() {
        let (directory, basename) = split_path(entry.path)?;
        order.push((hash_bucket(basename)?, basename, directory, source_index));
    }
    order.sort_by(|left, right| {
        (left.0, left.1, left.2, left.3).cmp(&(right.0, right.1, right.2, right.3))
    });

    let mut shortcuts = empty_shortcuts();
    for (toc_index, (bucket, _, _, _)) in order.iter().enumerate() {
        let shortcut = shortcuts
            .get_mut(*bucket)
            .context("LGP shortcut bucket is out of bounds")?;
        if shortcut.count == 0 {
            shortcut.first_index = u16::try_from(toc_index + 1)?;
        }
        shortcut.count = shortcut
            .count
            .checked_add(1)
            .context("LGP shortcut bucket count exceeds u16")?;
    }

    let (conflicts, conflict_groups) = build_conflicts(&order)?;
    let conflict_size = conflicts.iter().try_fold(2u64, |size, group| {
        let entries = u64::try_from(group.entries.len())?;
        size.checked_add(2 + entries * 130)
            .context("LGP conflict table size overflow")
    })?;
    let entry_count = u64::try_from(order.len())?;
    let mut member_offset = HEADER_SIZE
        .checked_add(entry_count * TOC_ENTRY_SIZE)
        .and_then(|size| size.checked_add(SHORTCUT_TABLE_SIZE))
        .and_then(|size| size.checked_add(conflict_size))
        .context("LGP metadata size overflow")?;

    let mut layout_entries = Vec::with_capacity(order.len());
    for (toc_index, (_, basename, _, source_index)) in order.iter().enumerate() {
        let source = entries
            .get(*source_index)
            .context("LGP source index is out of bounds")?;
        layout_entries.push(TocLayoutEntry {
            source_index: *source_index,
            basename: (*basename).to_owned(),
            member_offset: u32::try_from(member_offset).context("LGP member offset exceeds u32")?,
            conflict_group: conflict_groups.get(&toc_index).cloned().unwrap_or(0),
        });
        member_offset = member_offset
            .checked_add(MEMBER_HEADER_SIZE)
            .and_then(|offset| offset.checked_add(source.length))
            .context("LGP archive size overflow")?;
    }
    let _ = u32::try_from(member_offset + 14).context("LGP archive exceeds u32 offsets")?;

    Ok(ArchiveLayout {
        entries: layout_entries,
        shortcuts,
        conflicts,
    })
}

/// Creates zero-valued shortcut records for all hash buckets.
fn empty_shortcuts() -> Vec<ShortcutEntry> {
    (0..SHORTCUT_COUNT)
        .map(|_| ShortcutEntry {
            first_index: 0,
            count: 0,
        })
        .collect()
}

/// Splits and validates a logical path for game-compatible lookup.
fn split_path(path: &str) -> Result<(&str, &str)> {
    let (directory, basename) = path.rsplit_once('/').unwrap_or(("", path));
    if basename.len() > 15 {
        bail!("LGP basename exceeds the game's 15-byte lookup limit: {basename:?}");
    }
    if directory.len() > 127 {
        bail!("LGP directory exceeds 127 bytes: {directory:?}");
    }
    if basename.len() < 2 {
        bail!("LGP basename needs at least two characters for hashing: {basename:?}");
    }
    Ok((directory, basename))
}

/// Builds conflict groups and maps primary TOC indices to one-based group IDs.
fn build_conflicts(
    order: &[(usize, &str, &str, usize)],
) -> Result<(Vec<ConflictGroup>, BTreeMap<usize, u16>)> {
    let mut by_basename: BTreeMap<&str, Vec<(usize, &str)>> = BTreeMap::new();
    for (toc_index, (_, basename, directory, _)) in order.iter().enumerate() {
        by_basename
            .entry(*basename)
            .or_default()
            .push((toc_index, *directory));
    }
    let mut groups = Vec::new();
    let mut indices = BTreeMap::new();
    for entries in by_basename
        .into_values()
        .filter(|entries| entries.len() > 1)
    {
        let group_id = u16::try_from(groups.len() + 1)?;
        let mut group_entries = Vec::with_capacity(entries.len());
        for (toc_index, directory) in entries {
            indices.insert(toc_index, group_id);
            group_entries.push(ConflictEntry {
                directory: directory.to_owned(),
                toc_index: u16::try_from(toc_index)?,
            });
        }
        groups.push(ConflictGroup {
            entries: group_entries,
        });
    }
    Ok((groups, indices))
}
