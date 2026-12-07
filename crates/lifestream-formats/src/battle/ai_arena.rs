//! Reads battle AI group tables and arena-relative script entries.
//!
//! Source layouts select the root-table size. The parser checks group tables and
//! entry addresses while retaining the arena for bytecode compilation. The battle
//! VM owns instruction decoding, invocation state and party script aliases.
//!
//! [`AiScriptArena::write`] builds an arena in the stock layout: the root
//! table, then for each group its kind table and its scripts in layout order.
//! A group table starts at an even offset; a `0xff` byte pads an odd end of
//! the preceding group. `0xff` fills the bytes after the last group.

use anyhow::{ensure, Context, Result};
use binrw::BinRead;
use std::array;
use std::io::Cursor;

/// Selects an AI arena's root-table domain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiArenaLayout {
    /// Supplies four formation groups from a scene collection.
    Formation,
    /// Supplies three enemy groups from a scene collection.
    Enemy,
    /// Supplies twelve character groups from the kernel character AI block.
    Party,
}

/// Identifies an AI script-kind entry within an arena.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiScriptEntry {
    /// Represents an 0xffff kind offset.
    Absent,
    /// Supplies a checked bytecode start within the arena.
    Entry {
        /// Arena-relative byte offset supplied by group and kind offsets.
        offset: usize,
    },
}

/// Supplies an AI group's sixteen script-kind entry points.
#[derive(Debug)]
pub struct AiScriptGroup {
    /// Arena-relative byte offset of the group table.
    pub offset: usize,
    /// Script-kind entries in order, indexed from 0 through 15.
    pub entries: [AiScriptEntry; 16],
}

/// Holds the scripts of an AI group for [`AiScriptArena::write`].
#[derive(Clone, Debug)]
pub struct AiGroupScripts {
    /// Bytecode of each script, in layout order.
    pub scripts: Vec<Vec<u8>>,
    /// Index into [`AiGroupScripts::scripts`] for kinds 0 to 15; `None` for an absent kind.
    ///
    /// Kinds that name the same index share the script.
    pub kinds: [Option<usize>; 16],
}

/// Retains checked AI group tables and their bytecode arena.
#[derive(Debug)]
pub struct AiScriptArena {
    /// Root groups in selector order; absent roots remain absent.
    pub groups: Vec<Option<AiScriptGroup>>,
    /// Source arena bytes addressed by group and script entries.
    pub bytes: Vec<u8>,
}

impl AiArenaLayout {
    /// Returns the number of root selectors belonging to this arena role.
    fn group_count(&self) -> usize {
        match self {
            Self::Formation => 4,
            Self::Enemy => 3,
            Self::Party => 12,
        }
    }

    /// Returns the arena size in bytes, including the root table.
    pub fn size(&self) -> usize {
        match self {
            Self::Formation => 512,
            Self::Enemy => 4096,
            Self::Party => 2048,
        }
    }
}

impl AiScriptArena {
    /// Reads the root table and checks group and script-kind addresses.
    pub fn from_bytes(bytes: &[u8], layout: &AiArenaLayout) -> Result<Self> {
        let count = layout.group_count();
        let mut reader = Cursor::new(bytes);
        let mut roots = Vec::with_capacity(count);
        for _ in 0..count {
            roots.push(u16::read_le(&mut reader)?);
        }
        Self::read_groups(bytes.to_vec(), &roots)
    }

    /// Constructs an arena from typed roots and their trailing bytes.
    ///
    /// Scene collections supply roots separately from their arena payloads.
    /// The root count must match the selected role.
    pub fn from_parts(roots: &[u16], payload: &[u8], layout: &AiArenaLayout) -> Result<Self> {
        ensure!(
            roots.len() == layout.group_count(),
            "AI root count does not match its arena role"
        );
        let mut bytes = Vec::new();
        for root in roots {
            bytes.extend_from_slice(&root.to_le_bytes());
        }
        bytes.extend_from_slice(payload);
        Self::read_groups(bytes, roots)
    }

    /// Returns the bytes of an arena with the groups of `groups`, in root order.
    ///
    /// `None` writes the root `0xffff` of an absent group. Fails when the
    /// group count does not match `layout`, a kind names a script that does
    /// not exist, or the arena does not fit [`AiArenaLayout::size`].
    pub fn write(groups: &[Option<AiGroupScripts>], layout: &AiArenaLayout) -> Result<Vec<u8>> {
        let count = layout.group_count();
        ensure!(
            groups.len() == count,
            "an arena of this role has {count} groups, not {}",
            groups.len()
        );
        let mut roots = Vec::with_capacity(count);
        let mut body = Vec::new();
        for (index, group) in groups.iter().enumerate() {
            let Some(group) = group else {
                roots.push(0xffff);
                continue;
            };
            if body.len() % 2 == 1 {
                body.push(0xff);
            }
            let table = count * 2 + body.len();
            roots.push(u16::try_from(table).context("AI group offset exceeds 16 bits")?);
            // Script offsets are relative to the group table.
            let mut starts = Vec::with_capacity(group.scripts.len());
            let mut offset = 32;
            for script in &group.scripts {
                starts.push(u16::try_from(offset).context("AI script offset exceeds 16 bits")?);
                offset += script.len();
            }
            for kind in &group.kinds {
                let relative = match kind {
                    Some(script) => *starts
                        .get(*script)
                        .with_context(|| format!("AI group {index} has no script {script}"))?,
                    None => 0xffff,
                };
                body.extend_from_slice(&relative.to_le_bytes());
            }
            for script in &group.scripts {
                body.extend_from_slice(script);
            }
        }
        let mut bytes = Vec::with_capacity(layout.size());
        for root in roots {
            bytes.extend_from_slice(&root.to_le_bytes());
        }
        bytes.extend_from_slice(&body);
        ensure!(
            bytes.len() <= layout.size(),
            "the arena needs {} bytes; {} fit",
            bytes.len(),
            layout.size()
        );
        bytes.resize(layout.size(), 0xff);
        Ok(bytes)
    }

    /// Checks tables and entry points while retaining shared and overlapping source addresses.
    ///
    /// Odd group roots round down to the preceding even byte, as in the original.
    fn read_groups(bytes: Vec<u8>, roots: &[u16]) -> Result<Self> {
        let mut groups = Vec::with_capacity(roots.len());
        for (index, root) in roots.iter().enumerate() {
            if *root == 0xffff {
                groups.push(None);
                continue;
            }
            // The original resolver clears bit 0 of a group offset before it
            // reads the kind table, so an odd root selects the preceding byte.
            let offset = usize::from(*root) & !1;
            ensure!(
                offset >= roots.len() * 2,
                "AI group {index} overlaps the root table"
            );
            let end = offset.checked_add(32).context("AI group table overflow")?;
            let table = bytes
                .get(offset..end)
                .with_context(|| format!("AI group {index} table exceeds arena"))?;
            let mut reader = Cursor::new(table);
            let mut entries = array::from_fn(|_| AiScriptEntry::Absent);
            for (kind, entry) in entries.iter_mut().enumerate() {
                let relative = u16::read_le(&mut reader)?;
                if relative != 0xffff {
                    let target = offset
                        .checked_add(usize::from(relative))
                        .context("AI script entry overflow")?;
                    ensure!(
                        target < bytes.len(),
                        "AI group {index} kind {kind} exceeds arena"
                    );
                    *entry = AiScriptEntry::Entry { offset: target };
                }
            }
            groups.push(Some(AiScriptGroup { offset, entries }));
        }
        Ok(Self { groups, bytes })
    }
}
