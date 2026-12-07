//! Maps LGP basenames into the game's filename shortcut table.
//!
//! The lookup uses normalized forms of the first two basename characters. A
//! period in the second position selects column zero; other supported values
//! select columns one through twelve.

use anyhow::{bail, Context, Result};

/// Number of rows and columns in the filename shortcut table.
const SHORTCUT_DIMENSION: usize = 30;

/// Returns the row-major shortcut bucket for a basename.
pub(super) fn hash_bucket(basename: &str) -> Result<usize> {
    let bytes = basename.as_bytes();
    let first = bytes
        .first()
        .context("LGP basename has no first hash character")?;
    let second = bytes
        .get(1)
        .context("LGP basename has no second hash character")?;
    let row = normalize_hash_character(*first)?
        .checked_sub(b'a')
        .context("invalid first LGP hash character")?;
    let column = if *second == b'.' {
        0
    } else {
        normalize_hash_character(*second)?
            .checked_sub(b'`')
            .context("invalid second LGP hash character")?
    };
    let row = usize::from(row);
    let column = usize::from(column);
    if row >= SHORTCUT_DIMENSION || column >= SHORTCUT_DIMENSION {
        bail!("LGP basename cannot be represented in the shortcut table: {basename:?}");
    }
    Ok(row * SHORTCUT_DIMENSION + column)
}

/// Applies the game's filename character normalization for shortcut hashing.
fn normalize_hash_character(value: u8) -> Result<u8> {
    let value = value.to_ascii_lowercase();
    match value {
        b'a'..=b'z' => Ok(value),
        b'0'..=b'9' => Ok(value - b'0' + b'a'),
        b'_' => Ok(b'k'),
        b'-' => Ok(b'l'),
        b'.' => Ok(b'.'),
        _ => bail!("unsupported LGP hash character 0x{value:02x}"),
    }
}
