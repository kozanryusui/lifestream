//! Resolves logical split-model sections to archive members.
//!
//! Resource loaders select sections by role. Resolution checks converted and
//! named PC members before loading; absent or ambiguous members return errors.

use lifestream_app::vfs::VFS;

use anyhow::{ensure, Context, Result};

/// Logical stems for converted party packages 460 through 480.
const PARTY_PACKAGE_NAMES: [&str; 21] = [
    "frog", "cloud", "tifa", "earith", "red13", "yufi", "ketcy", "cid1", "sefiros", "barrett",
    "barrett2", "barrett3", "barrett4", "vinsent", "vinsent2", "vinsent3", "hicloud", "gall",
    "deathgig", "hellmask", "chaos",
];

/// Selects a split model resource section.
pub(crate) enum ModelSection {
    /// Supplies the resource counts and joint forest.
    Descriptor,
    /// Supplies actor streams or stage presentation.
    Companion,
    /// Supplies a texture at a zero-based package index.
    Texture {
        /// Texture index owned by the descriptor's texture list.
        index: u16,
    },
    /// Supplies weapon geometry at a zero-based package index.
    Weapon {
        /// Weapon member index supplied by the equipped loadout.
        index: u8,
    },
    /// Supplies the base packed motion bank.
    Motion,
    /// Supplies polygon geometry at a zero-based package index.
    Part {
        /// Polygon member index owned by the descriptor's mesh list.
        index: u16,
    },
}

/// Identifies a converted package or an explicit named split-model prefix.
pub(crate) enum ModelPackage {
    /// Resolves converted archive names and their named PC aliases.
    Converted {
        /// Package number encoded as two base-26 archive letters.
        number: u16,
        /// Logical filename stem used by named PC members.
        stem: String,
    },
    /// Resolves members relative to an explicit VFS prefix.
    Named {
        /// Caller-owned VFS path without a member suffix, such as `ff7/data/battle/titandat`.
        prefix: String,
    },
}

impl ModelPackage {
    /// Selects an enemy or party actor package by its conversion-table number.
    pub(crate) fn actor(number: u16) -> Result<Self> {
        let stem = if number < 370 {
            format!("enemy{number:03}")
        } else {
            let index = number
                .checked_sub(460)
                .context("package is not an actor model")?;
            PARTY_PACKAGE_NAMES
                .get(usize::from(index))
                .context("package is not an actor model")?
                .to_string()
        };
        Ok(Self::Converted { number, stem })
    }

    /// Resolves a section to its existing PC member and rejects ambiguous aliases.
    pub(crate) fn member(&self, vfs: &VFS, section: ModelSection) -> Result<String> {
        let (number, suffix) = match section {
            ModelSection::Descriptor => (0, "d".to_owned()),
            ModelSection::Companion => (1, "b".to_owned()),
            ModelSection::Motion => (78, "a00".to_owned()),
            ModelSection::Weapon { index } => {
                ensure!(index < 16, "weapon member exceeds the package weapon range");
                (62 + u16::from(index), format!("w{index:02}"))
            }
            ModelSection::Texture { index } => (
                index.checked_add(2).context("texture section overflow")?,
                format!("t{index:02}"),
            ),
            ModelSection::Part { index } => (
                index.checked_add(12).context("polygon section overflow")?,
                format!("p{index:02}"),
            ),
        };
        let (package_number, stem) = match self {
            Self::Named { prefix } => {
                let path = format!("{prefix}.{suffix}");
                ensure!(vfs.file_exists(&path), "model member {path} is absent");
                return Ok(path);
            }
            Self::Converted { number, stem } => (*number, stem),
        };
        ensure!(
            package_number < 26 * 26 && number < 26 * 26,
            "split package or section exceeds the base-26 filename range"
        );
        let converted = format!(
            "ff7/data/battle/{}{}{}{}",
            char::from(b'a' + u8::try_from(package_number / 26)?),
            char::from(b'a' + u8::try_from(package_number % 26)?),
            char::from(b'a' + u8::try_from(number / 26)?),
            char::from(b'a' + u8::try_from(number % 26)?)
        );
        let named = format!("ff7/data/battle/{}.{suffix}", stem);
        let converted_exists = vfs.file_exists(&converted);
        let named_exists = vfs.file_exists(&named);
        ensure!(
            converted_exists != named_exists,
            "resource {}.{suffix} has {} matching PC members",
            stem,
            usize::from(converted_exists) + usize::from(named_exists)
        );
        Ok(if converted_exists { converted } else { named })
    }
}
