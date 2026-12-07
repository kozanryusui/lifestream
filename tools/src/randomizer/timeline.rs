//! Prints the progress recorded by a directory of autosaves in time order.
//!
//! Autosave names start with a millisecond timestamp, so name order is time
//! order. Each output line is tab-separated:
//!
//! `timestamp  destination  game_moment  changes`
//!
//! `changes` lists differences to the previous autosave:
//!
//! - `item <id> <+n|-n>`: owned and equipped item count, so equipment swaps do
//!   not show up
//! - `materia <id> <+n|-n>`: stock and equipped materia count
//! - `key <index> <+|->`: key item bit
//! - `gil <+n|-n>`
//! - `join <character>` and `leave <character>`: PHS availability
//!
//! A lower game moment than in the previous autosave means a reload or a new
//! playthrough. It prints a `--- game moment decreased ---` line and restarts
//! the comparison.

use crate::data::DataPath;

use anyhow::{anyhow, Context, Result};
use clap::Args;
use lifestream_formats::CharacterId;
use lifestream_state::autosave::{AutosaveFile, AutosaveTarget, SAVE_FORMAT_VERSION, SAVE_MAGIC};
use lifestream_state::FF7Memory;
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

/// Number of item ids in the inventory id space.
const ITEM_ID_COUNT: u16 = 320;

/// Number of materia ids.
const MATERIA_ID_COUNT: u8 = 0x80;

/// Timeline command line arguments.
#[derive(Args)]
pub struct Options {
    /// Directory with `.las` autosaves.
    directory: PathBuf,
    /// Prints only autosaves with changes.
    #[arg(long)]
    changes_only: bool,
}

/// Progress values compared between autosaves.
#[derive(Default)]
struct Progress {
    game_moment: u16,
    gil: u32,
    items: Vec<u32>,
    materia: Vec<u32>,
    key_items: BTreeSet<u8>,
    characters: BTreeSet<u8>,
}

/// Prints the timeline of the autosave directory.
pub fn run(args: Options, _data: &DataPath) -> Result<()> {
    let mut paths: Vec<PathBuf> = fs::read_dir(&args.directory)
        .with_context(|| format!("cannot read {}", args.directory.display()))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|extension| extension == "las"))
        .collect();
    paths.sort_by_key(|path| timestamp(path));

    println!("timestamp\tdestination\tgame_moment\tchanges");
    let mut previous: Option<Progress> = None;
    for path in &paths {
        let save = match load(path) {
            Ok(save) => save,
            Err(error) => {
                eprintln!("skipping {}: {error:#}", path.display());
                continue;
            }
        };
        let destination = match &save.target {
            AutosaveTarget::Field(location) => location.target_field_name.clone(),
            AutosaveTarget::WorldResume { .. } => "world".to_string(),
            AutosaveTarget::WorldFieldArrival { destination } => format!("world<{destination}"),
        };
        let mut memory = FF7Memory::for_inspection();
        memory.apply_snapshot(save.memory);
        let progress = progress(&memory);

        if previous
            .as_ref()
            .is_some_and(|previous| progress.game_moment < previous.game_moment)
        {
            println!("--- game moment decreased ---");
            previous = None;
        }
        let changes = previous
            .as_ref()
            .map(|previous| changes(previous, &progress))
            .unwrap_or_default();
        if !args.changes_only || !changes.is_empty() || previous.is_none() {
            println!(
                "{}\t{destination}\t{}\t{}",
                timestamp(path),
                progress.game_moment,
                changes.join(", ")
            );
        }
        previous = Some(progress);
    }
    Ok(())
}

/// Returns the timestamp prefix of an autosave name, or 0 without one.
fn timestamp(path: &Path) -> u64 {
    path.file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.split('_').next())
        .and_then(|prefix| prefix.parse().ok())
        .unwrap_or(0)
}

/// Reads an autosave file after checking its header.
fn load(path: &Path) -> Result<AutosaveFile> {
    let mut file = File::open(path)?;
    let mut magic = [0u8; SAVE_MAGIC.len()];
    file.read_exact(&mut magic)?;
    let mut version = [0u8; 2];
    file.read_exact(&mut version)?;
    if magic != SAVE_MAGIC || u16::from_le_bytes(version) != SAVE_FORMAT_VERSION {
        return Err(anyhow!("unsupported autosave header"));
    }
    ciborium::de::from_reader(file).map_err(|error| anyhow!("cannot decode payload: {error}"))
}

/// Collects the progress values of a memory state.
fn progress(memory: &FF7Memory) -> Progress {
    let items = (0..ITEM_ID_COUNT)
        .map(|id| u32::from(memory.item_count(id)) + memory.equipped_item_count(id))
        .collect();
    let mut materia: Vec<u32> = (0..MATERIA_ID_COUNT)
        .map(|id| memory.equipped_materia_count(id))
        .collect();
    for instance in memory.iter_party_materia().flatten() {
        if let Some(count) = materia.get_mut(usize::from(instance.id().raw())) {
            *count += 1;
        }
    }
    let characters = (0..9u8)
        .filter(|raw| {
            CharacterId::from_raw(*raw)
                .is_some_and(|character| memory.is_character_available(&character))
        })
        .collect();
    Progress {
        game_moment: memory.game_moment(),
        gil: memory.gil(),
        items,
        materia,
        key_items: memory.key_items().collect(),
        characters,
    }
}

/// Lists the differences between two progress states.
fn changes(previous: &Progress, current: &Progress) -> Vec<String> {
    let mut result = Vec::new();
    for (id, (before, after)) in previous.items.iter().zip(&current.items).enumerate() {
        if before != after {
            result.push(format!(
                "item {id} {:+}",
                i64::from(*after) - i64::from(*before)
            ));
        }
    }
    for (id, (before, after)) in previous.materia.iter().zip(&current.materia).enumerate() {
        if before != after {
            result.push(format!(
                "materia {id} {:+}",
                i64::from(*after) - i64::from(*before)
            ));
        }
    }
    for key in current.key_items.difference(&previous.key_items) {
        result.push(format!("key {key} +"));
    }
    for key in previous.key_items.difference(&current.key_items) {
        result.push(format!("key {key} -"));
    }
    if previous.gil != current.gil {
        result.push(format!(
            "gil {:+}",
            i64::from(current.gil) - i64::from(previous.gil)
        ));
    }
    for character in current.characters.difference(&previous.characters) {
        result.push(format!("join {character}"));
    }
    for character in previous.characters.difference(&current.characters) {
        result.push(format!("leave {character}"));
    }
    result
}
