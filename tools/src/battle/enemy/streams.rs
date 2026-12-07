//! Resolves skeleton actor-stream tables and selected bytecode ranges.

use super::animation::AnimationSelection;
use super::bytes::read_u32;
use super::cues::print_stream_summary;
use super::names::{battle_path, legacy_member_name};

use anyhow::{Context, Result};
use lifestream_vfs::{VFSPath, VFS};

/// Legacy section id for the skeleton and actor stream member.
const LEGACY_SKELETON_SECTION_ID: u8 = 1;

/// Source offset of the actor animation stream table inside the skeleton member.
const SKELETON_STREAM_TABLE_OFFSET: usize = 0x68;

/// Largest actor animation stream table count patched by the battle model loader.
const SKELETON_STREAM_TABLE_MAX_COUNT: usize = 0x4a;

/// Prints actor animation bytecode streams from the skeleton member.
pub(super) fn print_actor_streams(
    vfs: &VFS,
    prefix: &str,
    selection: &AnimationSelection,
) -> Result<()> {
    let member = legacy_member_name(prefix, LEGACY_SKELETON_SECTION_ID)?;
    let path = battle_path(member.as_str());
    let vfs_path = VFSPath::from(path.as_str());
    println!("  actor streams:");
    println!("    member: {member} ({path})");

    if !vfs.file_exists(&vfs_path) {
        println!("    present: no");
        return Ok(());
    }

    let bytes = vfs.get(&vfs_path)?;
    println!("    present: yes");
    println!("    bytes: {}", bytes.len());

    let stream_offsets = read_stream_table(bytes.as_slice())?;
    println!(
        "    table: offset 0x{SKELETON_STREAM_TABLE_OFFSET:04x}, entries {}",
        stream_offsets.len()
    );

    let stream_ids = selected_stream_ids(selection, stream_offsets.len())?;
    if stream_ids.is_empty() {
        println!("    selected streams: none");
        return Ok(());
    }

    for stream_id in stream_ids {
        let stream_index = usize::from(stream_id);
        let Some(stream_offset) = stream_offsets.get(stream_index).and_then(|offset| *offset)
        else {
            println!("    stream {stream_id:02}: unavailable");
            continue;
        };
        let stream_end = stream_end_offset(stream_offset, stream_offsets.as_slice(), bytes.len());
        let Some(stream) = bytes.get(stream_offset..stream_end) else {
            println!("    stream {stream_id:02}: invalid range");
            continue;
        };
        print_stream_summary(stream_id, stream_offset, stream);
    }

    Ok(())
}

/// Reads relative stream offsets from the skeleton member table.
fn read_stream_table(bytes: &[u8]) -> Result<Vec<Option<usize>>> {
    let Some(first_stream_offset) = read_u32(bytes, SKELETON_STREAM_TABLE_OFFSET) else {
        return Ok(Vec::new());
    };
    let first_stream_offset = usize::try_from(first_stream_offset)?;
    if first_stream_offset <= SKELETON_STREAM_TABLE_OFFSET {
        return Ok(Vec::new());
    }

    let table_bytes = first_stream_offset - SKELETON_STREAM_TABLE_OFFSET;
    let inferred_count = table_bytes / 4;
    let table_count = inferred_count.min(SKELETON_STREAM_TABLE_MAX_COUNT);
    let mut offsets = Vec::new();

    for index in 0..table_count {
        let offset_position = SKELETON_STREAM_TABLE_OFFSET + index * 4;
        let offset = read_u32(bytes, offset_position)
            .and_then(|value| usize::try_from(value).ok())
            .filter(|offset| *offset < bytes.len());
        offsets.push(offset);
    }

    Ok(offsets)
}

/// Selects the stream ids requested by the command-line mode.
fn selected_stream_ids(selection: &AnimationSelection, table_count: usize) -> Result<Vec<u8>> {
    match selection {
        AnimationSelection::None => Ok(Vec::new()),
        AnimationSelection::All => {
            let mut stream_ids = Vec::new();
            for stream_index in 0..table_count {
                let stream_id = u8::try_from(stream_index)
                    .context("actor animation stream table has more than 255 entries")?;
                stream_ids.push(stream_id);
            }
            Ok(stream_ids)
        }
        AnimationSelection::Streams { stream_ids } => {
            let mut selected = stream_ids.clone();
            selected.sort_unstable();
            selected.dedup();
            Ok(selected)
        }
    }
}

/// Returns the end offset for a stream from the next larger table offset.
fn stream_end_offset(
    stream_offset: usize,
    stream_offsets: &[Option<usize>],
    byte_count: usize,
) -> usize {
    let mut stream_end = byte_count;
    for candidate in stream_offsets.iter().filter_map(|offset| *offset) {
        if candidate > stream_offset && candidate < stream_end {
            stream_end = candidate;
        }
    }

    stream_end
}
