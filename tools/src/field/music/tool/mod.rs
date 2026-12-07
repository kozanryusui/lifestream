//! Implements field and music-index resolution for the `field_music` binary.
//!
//! Listing reads the installed files. Mutation delegates archive creation and
//! verification to [`archive::write_rebuilt_archive`] before replacing the
//! original `flevel.lgp`.

#[path = "archive.rs"]
mod archive;

use self::archive::write_rebuilt_archive;
use anyhow::{bail, Context, Result};
use lifestream_formats::fld::{AkaoEntry, EditableField};
use lifestream_formats::{MapList, Parsable, TrackList, FLD, LGP};
use lifestream_vfs::resolve_data_root;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;

/// Stores physical paths required by field-music operations.
struct GamePaths {
    /// Path to `field/flevel.lgp` inside the data directory.
    flevel: PathBuf,
    /// Path to `music/music.idx` inside the data directory.
    music_index: PathBuf,
}

/// Lists song identifiers and names from `music.idx`.
pub(super) fn list_songs(path: &Path) -> Result<()> {
    let paths = GamePaths::from_installation(path)?;
    let tracks = TrackList::from_path(&paths.music_index)?;
    for (id, name) in tracks.entries() {
        println!("{id} {name}");
    }
    Ok(())
}

/// Lists a field's AKAO pointer-table indices, song identifiers, and resolved names.
pub(super) fn list_field(path: &Path, field: &str) -> Result<()> {
    let paths = GamePaths::from_installation(path)?;
    let tracks = TrackList::from_path(&paths.music_index)?;
    let archive = LGP::from_path(&paths.flevel)?;
    let field_name = resolve_field_name(&archive, field)?;
    let compressed = archive.get(&field_name)?;
    let editable = EditableField::from_compressed(&compressed)?;
    verify_parser_ids(&compressed, &editable)?;
    print_references(&editable, &tracks)?;
    Ok(())
}

/// Changes a field's selected AKAO song identifier and installs a rebuilt archive.
pub(super) fn set_song(path: &Path, field: &str, index: usize, song_id: u16) -> Result<()> {
    let paths = GamePaths::from_installation(path)?;
    let tracks = TrackList::from_path(&paths.music_index)?;
    let song_name = tracks
        .id_to_name(song_id)
        .with_context(|| format!("song ID {song_id} does not exist in music.idx"))?;
    let mut archive = LGP::from_path(&paths.flevel)?;
    let field_name = resolve_field_name(&archive, field)?;
    let compressed = archive.get(&field_name)?;
    let mut editable = EditableField::from_compressed(&compressed)?;
    let parser_ids = verify_parser_ids(&compressed, &editable)?;
    let expected = parser_ids
        .get(index)
        .context("AKAO entry index is out of bounds")?
        .as_ref()
        .context("selected AKAO entry does not contain a song identifier")?;
    editable.set_akao_id(index, *expected, song_id)?;
    let replacement = editable.to_compressed()?;
    archive.replace(&field_name, replacement)?;

    let temp_path = temporary_archive_path(&paths.flevel);
    write_rebuilt_archive(&archive, &field_name, &temp_path, index, song_id)?;
    drop(archive);
    fs::rename(&temp_path, &paths.flevel).with_context(|| {
        format!(
            "failed to replace {} with validated archive {}",
            paths.flevel.display(),
            temp_path.display()
        )
    })?;
    println!("{field_name} AKAO {index}: {expected} -> {song_id} {song_name}");
    Ok(())
}

impl GamePaths {
    /// Resolves physical archive paths through the VFS installation-layout contract.
    fn from_installation(path: &Path) -> Result<Self> {
        let data = resolve_data_root(path)?;
        Ok(Self {
            flevel: data.join("field/flevel.lgp"),
            music_index: data.join("music/music.idx"),
        })
    }
}

/// Resolves a field filename from either a basename or numeric `maplist` ID.
fn resolve_field_name(archive: &LGP, field: &str) -> Result<String> {
    let resolved = if field.bytes().all(|value| value.is_ascii_digit()) {
        let id = field
            .parse::<usize>()
            .with_context(|| format!("invalid numeric field ID {field:?}"))?;
        let maplist = MapList::from_bytes(&archive.get("maplist")?)?;
        maplist
            .fields
            .get(id)
            .with_context(|| format!("field ID {id} is outside maplist"))?
            .to_ascii_lowercase()
    } else {
        field.to_ascii_lowercase()
    };
    if !archive.file_list().any(|name| name == resolved) {
        bail!("field {resolved:?} does not exist in flevel.lgp");
    }
    Ok(resolved)
}

/// Verifies calculated AKAO offsets against the semantic FLD parser.
fn verify_parser_ids(compressed: &[u8], editable: &EditableField) -> Result<Vec<Option<u16>>> {
    let parsed = FLD::from_bytes(compressed)?;
    if parsed.akao_entries.len() != editable.akao_entry_count() {
        bail!("calculated AKAO entry count does not match the FLD parser");
    }
    let mut ids = Vec::with_capacity(parsed.akao_entries.len());
    for (index, entry) in parsed.akao_entries.iter().enumerate() {
        let parser_id = match entry {
            AkaoEntry::Akao(entry) | AkaoEntry::Kao(entry) | AkaoEntry::Aka(entry) => {
                entry.id.checked_sub(1)
            }
            AkaoEntry::Tutorial | AkaoEntry::Unmarked { .. } => None,
        };
        if editable.akao_id(index)? != parser_id {
            bail!("calculated AKAO entry {index} does not match the FLD parser");
        }
        ids.push(parser_id);
    }
    Ok(ids)
}

/// Prints AKAO song references with names resolved through the track list.
/// Returns an error when an AKAO header contains an invalid stored reference.
fn print_references(field: &EditableField, tracks: &TrackList) -> Result<()> {
    for index in 0..field.akao_entry_count() {
        let Some(song_id) = field.akao_id(index)? else {
            continue;
        };
        let name = tracks.id_to_name(song_id).unwrap_or("<unknown>");
        println!("{index} {song_id} {name}");
    }
    Ok(())
}

/// Derives a process-specific sibling path for validated archive output.
fn temporary_archive_path(archive: &Path) -> PathBuf {
    let mut name = archive.as_os_str().to_owned();
    name.push(format!(".field_music.{}.tmp", process::id()));
    PathBuf::from(name)
}
