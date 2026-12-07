//! Writes canonical LGP archives from the mutable [`LGP`](crate::LGP) model.
//!
//! The writer derives the primary TOC, filename shortcut table,
//! conflict-directory table, member offsets, and standard archive markers.

use super::layout::{prepare_archive, ArchiveLayout, WriteEntry};
use super::LGP;
use anyhow::{bail, Context, Result};
use std::collections::HashSet;
use std::io::{self, Seek, Write};

/// Writes the archive model at the writer's current zero position.
pub(super) fn write_archive<W: Write + Seek>(archive: &LGP, writer: &mut W) -> Result<()> {
    if writer.stream_position()? != 0 {
        bail!("LGP output writer must start at byte offset zero");
    }
    let mut entries = Vec::new();
    let mut paths = HashSet::new();
    for path in archive.file_list() {
        if !paths.insert(path) {
            bail!("LGP contains duplicate logical path {path:?}");
        }
        entries.push(WriteEntry {
            path,
            length: archive.entry_len(path)?,
        });
    }
    let layout = prepare_archive(&entries)?;
    write_header(writer, entries.len())?;
    write_primary_toc(writer, &layout)?;
    write_shortcut_toc(writer, &layout)?;
    write_conflict_table(writer, &layout)?;
    write_members(writer, archive, &layout, &entries)?;
    writer
        .write_all(b"FINAL FANTASY7")
        .context("failed to write LGP product footer")?;
    Ok(())
}

/// Writes the fixed archive header and file count.
fn write_header<W: Write>(writer: &mut W, entry_count: usize) -> Result<()> {
    let entry_count = u32::try_from(entry_count).context("LGP member count exceeds u32")?;
    write_u16(writer, 0)?;
    writer.write_all(b"SQUARESOFT")?;
    write_u32(writer, entry_count)
}

/// Writes primary TOC records in shortcut-bucket order.
fn write_primary_toc<W: Write>(writer: &mut W, archive: &ArchiveLayout) -> Result<()> {
    for entry in &archive.entries {
        write_padded(writer, entry.basename.as_bytes(), 20)?;
        write_u32(writer, entry.member_offset)?;
        writer.write_all(&[0x0e])?;
        write_u16(writer, entry.conflict_group)?;
    }
    Ok(())
}

/// Writes all 900 filename shortcut records.
fn write_shortcut_toc<W: Write>(writer: &mut W, archive: &ArchiveLayout) -> Result<()> {
    for shortcut in &archive.shortcuts {
        write_u16(writer, shortcut.first_index)?;
        write_u16(writer, shortcut.count)?;
    }
    Ok(())
}

/// Writes duplicate-basename directory groups.
fn write_conflict_table<W: Write>(writer: &mut W, archive: &ArchiveLayout) -> Result<()> {
    write_u16(writer, u16::try_from(archive.conflicts.len())?)?;
    for group in &archive.conflicts {
        write_u16(writer, u16::try_from(group.entries.len())?)?;
        for entry in &group.entries {
            write_padded(writer, entry.directory.as_bytes(), 128)?;
            write_u16(writer, entry.toc_index)?;
        }
    }
    Ok(())
}

/// Streams member headers and payloads in primary TOC order.
fn write_members<W: Write>(
    writer: &mut W,
    archive: &LGP,
    layout: &ArchiveLayout,
    entries: &[WriteEntry<'_>],
) -> Result<()> {
    for entry in &layout.entries {
        let source = entries
            .get(entry.source_index)
            .context("LGP layout source index is out of bounds")?;
        write_padded(writer, entry.basename.as_bytes(), 20)?;
        write_u32(writer, u32::try_from(source.length)?)?;
        let mut reader = archive.open(source.path)?;
        let copied = io::copy(&mut reader, writer)?;
        if copied != source.length {
            bail!(
                "LGP member {:?} wrote {copied} bytes, expected {}",
                source.path,
                source.length
            );
        }
    }
    Ok(())
}

/// Writes a byte slice followed by NUL padding to a fixed width.
fn write_padded<W: Write>(writer: &mut W, value: &[u8], width: usize) -> Result<()> {
    if value.len() >= width {
        bail!(
            "LGP string length {} does not fit width {width}",
            value.len()
        );
    }
    writer.write_all(value)?;
    let padding = vec![0; width - value.len()];
    writer.write_all(&padding)?;
    Ok(())
}

/// Writes a little-endian 16-bit value.
fn write_u16<W: Write>(writer: &mut W, value: u16) -> Result<()> {
    writer.write_all(&value.to_le_bytes()).map_err(Into::into)
}

/// Writes a little-endian 32-bit value.
fn write_u32<W: Write>(writer: &mut W, value: u32) -> Result<()> {
    writer.write_all(&value.to_le_bytes()).map_err(Into::into)
}
