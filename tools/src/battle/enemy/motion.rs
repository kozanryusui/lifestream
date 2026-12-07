//! Prints headers from bit-packed battle motion records.

use super::bytes::read_u32;
use super::names::{battle_path, legacy_member_name};

use anyhow::Result;
use lifestream_vfs::{VFSPath, VFS};

/// Legacy section id for the bit-packed motion animation member.
const LEGACY_MOTION_SECTION_ID: u8 = 78;

/// Prints the count and record headers from the bit-packed motion member.
pub(super) fn print_motion_record_summary(vfs: &VFS, prefix: &str) -> Result<()> {
    let member = legacy_member_name(prefix, LEGACY_MOTION_SECTION_ID)?;
    let path = battle_path(member.as_str());
    let vfs_path = VFSPath::from(path.as_str());
    println!("  motion records:");
    println!("    member: {member} ({path})");

    if !vfs.file_exists(&vfs_path) {
        println!("    present: no");
        return Ok(());
    }

    let bytes = vfs.get(&vfs_path)?;
    let Some(record_count) = read_u32(bytes.as_slice(), 0) else {
        println!("    present: yes");
        println!("    records: unavailable");
        return Ok(());
    };
    let record_count = usize::try_from(record_count)?;
    println!("    present: yes");
    println!("    records: {record_count}");

    let mut cursor = 4usize;
    for record_index in 0..record_count {
        let Some(joint_count) = read_u32(bytes.as_slice(), cursor) else {
            println!("      [{record_index:02}] truncated header");
            return Ok(());
        };
        let Some(frame_count) = read_u32(bytes.as_slice(), cursor + 4) else {
            println!("      [{record_index:02}] truncated header");
            return Ok(());
        };
        let Some(byte_count) = read_u32(bytes.as_slice(), cursor + 8) else {
            println!("      [{record_index:02}] truncated header");
            return Ok(());
        };
        let byte_count = usize::try_from(byte_count)?;
        let Some(next_cursor) = cursor
            .checked_add(12)
            .and_then(|value| value.checked_add(byte_count))
        else {
            println!("      [{record_index:02}] record size overflow");
            return Ok(());
        };
        println!(
            "      [{record_index:02}] frames {frame_count}, joints {joint_count}, bytes {byte_count}"
        );
        cursor = next_cursor;
        if cursor > bytes.len() {
            println!("      [{record_index:02}] record extends past member end");
            return Ok(());
        }
    }

    Ok(())
}
