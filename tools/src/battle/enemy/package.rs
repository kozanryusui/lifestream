//! Inspects direct enemy packages and legacy split members.

use super::animation::{print_animation_data, AnimationSelection};
use super::bytes::{format_preview, read_u32};
use super::names::{battle_path, legacy_enemy_prefix, legacy_member_name, legacy_suffix};

use anyhow::{Context, Result};
use lifestream_vfs::{VFSPath, VFS};

/// Prints package information for a raw enemy id.
pub(super) fn inspect_enemy(
    vfs: &VFS,
    enemy_id: u16,
    animations: &AnimationSelection,
) -> Result<()> {
    println!();
    println!("enemy id: {enemy_id} (0x{enemy_id:03x})");
    print_direct_package(vfs, enemy_id)?;
    print_legacy_members(vfs, enemy_id)?;
    print_animation_data(vfs, enemy_id, animations)?;

    Ok(())
}

/// Prints information for `ENEMY%03d.DAT` when it exists in the [`VFS`].
fn print_direct_package(vfs: &VFS, enemy_id: u16) -> Result<()> {
    let package_name = format!("enemy{enemy_id:03}.dat");
    let path = battle_path(package_name.as_str());
    let vfs_path = VFSPath::from(path.as_str());

    println!();
    println!("direct package:");
    println!("  path: {path}");

    if !vfs.file_exists(&vfs_path) {
        println!("  present: no");
        return Ok(());
    }

    let bytes = vfs.get(&vfs_path)?;
    println!("  present: yes");
    println!("  bytes: {}", bytes.len());
    print_package_sections(bytes.as_slice())?;

    Ok(())
}

/// Prints information for legacy four-letter split members for an enemy id.
fn print_legacy_members(vfs: &VFS, enemy_id: u16) -> Result<()> {
    let mut found = false;

    println!();
    println!("legacy split members:");
    let Some(prefix) = legacy_enemy_prefix(enemy_id)? else {
        println!("  present: no");
        println!("  reason: enemy id does not fit the two-letter legacy package prefix");
        return Ok(());
    };

    println!("  prefix: {prefix}");

    for section_id in 0..=78u8 {
        let member = legacy_member_name(prefix.as_str(), section_id)?;
        let path = battle_path(member.as_str());
        let vfs_path = VFSPath::from(path.as_str());
        if !vfs.file_exists(&vfs_path) {
            continue;
        }

        let bytes = vfs.get(&vfs_path)?;
        found = true;
        println!(
            "  {member}: {} bytes, section {}, legacy suffix {}",
            bytes.len(),
            section_id,
            legacy_suffix(section_id)
        );
        println!("    preview: {}", format_preview(bytes.as_slice()));
    }

    if !found {
        println!("  present: no");
    }

    Ok(())
}
/// Prints the section table for a direct enemy package.
fn print_package_sections(bytes: &[u8]) -> Result<()> {
    let Some(section_count) = read_u32(bytes, 0) else {
        println!("  sections: unavailable");
        return Ok(());
    };

    let section_count = usize::try_from(section_count)?;
    let table_bytes = 4usize
        .checked_add(
            section_count
                .checked_mul(4)
                .context("section offset table size overflow")?,
        )
        .context("section offset table size overflow")?;
    if bytes.len() < table_bytes {
        println!("  sections: invalid table for count {section_count}");
        return Ok(());
    }

    println!("  sections: {section_count}");
    for index in 0..section_count {
        let offset_pos = 4 + index * 4;
        let Some(start) = read_u32(bytes, offset_pos) else {
            continue;
        };
        let end = if index + 1 < section_count {
            match read_u32(bytes, offset_pos + 4) {
                Some(value) => value,
                None => u32::try_from(bytes.len())?,
            }
        } else {
            u32::try_from(bytes.len())?
        };

        let start = usize::try_from(start)?;
        let end = usize::try_from(end)?;
        let length = end.saturating_sub(start);
        println!("    [{index:02}] offset 0x{start:06x}, length {length}");
        if let Some(section) = bytes.get(start..end) {
            println!("         preview: {}", format_preview(section));
        }
    }

    Ok(())
}
