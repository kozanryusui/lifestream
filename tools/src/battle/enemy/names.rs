//! Resolves legacy package numbers and section ids to virtual paths.

use anyhow::{bail, Context, Result};

/// First package number assigned to the `ENEMY` legacy split-file range.
const ENEMY_LEGACY_PACKAGE_BASE: u16 = 0;

/// Number of `ENEMY` package numbers in the legacy split-file conversion table.
const ENEMY_LEGACY_PACKAGE_COUNT: u16 = 0x172;

/// Base virtual battle folder used by the game-data VFS.
const BATTLE_VFS_ROOT: &str = "/ff7/data/battle";

/// Builds a legacy four-letter split member name.
pub(super) fn legacy_member_name(prefix: &str, section_id: u8) -> Result<String> {
    Ok(format!("{prefix}{}", base26_pair(u16::from(section_id))?))
}

/// Builds an absolute game-data virtual path for a battle file name.
pub(super) fn battle_path(file_name: &str) -> String {
    format!("{BATTLE_VFS_ROOT}/{file_name}")
}

/// Returns the first two legacy member letters for a raw enemy id when representable.
pub(super) fn legacy_enemy_prefix(enemy_id: u16) -> Result<Option<String>> {
    if enemy_id >= ENEMY_LEGACY_PACKAGE_COUNT {
        return Ok(None);
    }

    let package_number = ENEMY_LEGACY_PACKAGE_BASE
        .checked_add(enemy_id)
        .with_context(|| format!("enemy id {enemy_id} overflows legacy package number"))?;
    if package_number >= 26 * 26 {
        return Ok(None);
    }

    Ok(Some(base26_pair(package_number)?))
}

/// Encodes a value as two uppercase base-26 letters where `A = 0`.
fn base26_pair(value: u16) -> Result<String> {
    if value >= 26 * 26 {
        bail!("legacy base-26 value {value} does not fit in two letters");
    }

    let high = u8::try_from(value / 26)?;
    let low = u8::try_from(value % 26)?;
    let first = char::from(b'A' + high);
    let second = char::from(b'A' + low);

    Ok(format!("{first}{second}").to_ascii_lowercase())
}

/// Returns the legacy suffix represented by a split-member section id.
pub(super) fn legacy_suffix(section_id: u8) -> String {
    match section_id {
        0 => ".D".to_owned(),
        1 => ".B".to_owned(),
        2..=11 => format!(".T{:02}", section_id - 2),
        12..=61 => format!(".P{:02}", section_id - 12),
        62..=77 => format!(".W{:02}", section_id - 62),
        78 => ".A".to_owned(),
        _ => "unknown".to_owned(),
    }
}
