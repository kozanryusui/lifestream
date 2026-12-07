//! Decompiles and compiles the music: the track list `music.idx` and the OGG and WAV tracks.
//!
//! | Source | Native file |
//! | --- | --- |
//! | `music/tracks.toml` | `music/music.idx` |
//! | `music/<name>.ogg` | `music_ogg/<name>.ogg`, unchanged |
//! | `music/<name>.wav` | `music/<name>.wav`, unchanged |
//!
//! `tracks.toml` has `schema_version = 1` and `tracks`, the 98 track names
//! in music ID order from ID 1; a comment gives the ID. A name has at most 19
//! bytes, and an OGG or WAV track with that name must exist. The tracks are
//! standard files that audio tools edit; the compiler copies them and checks
//! their format and loop (see [`lifestream_formats::media`]).
//!
//! The PC game takes the OGG track names from the executable, so renaming an
//! OGG entry only changes lifestream. The WAV tracks (IDs 15, 65, 88, 97)
//! follow the list.

use crate::asset::reader::{load, parse, Reader};
use crate::diagnostic::{Code, Diagnostic};
use crate::output::Output;
use crate::project::CheckedFile;
use crate::rebuild::{first_difference, Outcome, Report};
use crate::source::SourceFile;

use anyhow::{Context, Result};
use lifestream_formats::media::{OggVorbisInfo, WavInfo};
use lifestream_vfs::{VFSPath, VFS};
use std::collections::BTreeSet;
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};
use std::{env, process};
use toml_edit::{Item, Value};

/// Tracks that the game reads from `music.idx`.
const TRACKS: usize = 98;
/// Longest track name that the reader's 20-byte buffer holds with its terminator.
const MAX_NAME: usize = 19;

/// Returns the catalog files of the music: `tracks.toml` and the track files, by path relative to the catalog.
fn sources(vfs: &VFS) -> Result<Vec<(PathBuf, Vec<u8>)>> {
    let list = vfs.get(VFSPath::from("ff7/data/music/music.idx"))?;
    let text = String::from_utf8(list).context("music.idx is not UTF-8")?;
    let names: Vec<&str> = text.split_terminator("\r\n").collect();
    let mut out = String::from("schema_version = 1\n\ntracks = [\n");
    let mut files = Vec::new();
    for (index, name) in names.iter().enumerate() {
        let ogg = VFSPath::from(format!("ff7/data/music_ogg/{name}.ogg").as_str());
        let wav = VFSPath::from(format!("ff7/data/music/{name}.wav").as_str());
        let kind = match (vfs.file_exists(&ogg), vfs.file_exists(&wav)) {
            (true, _) => {
                files.push((PathBuf::from(format!("music/{name}.ogg")), vfs.get(&ogg)?));
                "OGG"
            }
            (false, true) => {
                files.push((PathBuf::from(format!("music/{name}.wav")), vfs.get(&wav)?));
                "WAV"
            }
            (false, false) => "no track file",
        };
        let _ = writeln!(out, "    \"{name}\", # {}, {kind}", index + 1);
    }
    out.push_str("]\n");
    files.push((PathBuf::from("music/tracks.toml"), out.into_bytes()));
    Ok(files)
}

/// Decompiles the music into `catalog/music/`.
pub fn decompile_all(vfs: &VFS, catalog: &Path) -> Result<()> {
    for (path, bytes) in sources(vfs)? {
        let target = catalog.join(path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&target, bytes).with_context(|| format!("writing {}", target.display()))?;
    }
    Ok(())
}

/// Returns the track names of `tracks.toml`.
fn read_tracks(source: &SourceFile) -> Result<Vec<String>, CheckedFile> {
    let document = parse(source)?;
    let root = document.as_table();
    let mut reader = Reader::new();
    reader.integer(root, "schema_version", 1, 1);
    reader.known_keys(root, &["schema_version", "tracks"]);
    let names: Option<Vec<String>> =
        root.get("tracks")
            .and_then(Item::as_array)
            .and_then(|array| {
                array
                    .iter()
                    .map(|value| Value::as_str(value).map(str::to_string))
                    .collect()
            });
    let names = names.unwrap_or_default();
    if names.len() != TRACKS {
        reader.error(
            root.get("tracks"),
            root,
            format!("`tracks` needs {TRACKS} track names; the game reads music IDs 1 to {TRACKS}"),
        );
    }
    for name in &names {
        let valid = !name.is_empty()
            && name.len() <= MAX_NAME
            && name.bytes().all(|byte| byte.is_ascii_graphic());
        if !valid {
            reader.error(
                root.get("tracks"),
                root,
                format!(
                    "track name `{name}` needs 1 to {MAX_NAME} ASCII letters, digits, or signs"
                ),
            );
        }
    }
    match reader.finish(source) {
        None => Ok(names),
        Some(file) => Err(file),
    }
}

/// Returns a checked file with an error at the start of `path`.
fn problem(path: &Path, code: Code, message: String) -> CheckedFile {
    CheckedFile {
        source: SourceFile::new(path.to_path_buf(), String::new()),
        diagnostics: vec![Diagnostic::error(code, 0..0, message)],
    }
}

/// Returns a checked file with a warning at the start of `path`.
fn warning(path: &Path, code: Code, message: String) -> CheckedFile {
    CheckedFile {
        source: SourceFile::new(path.to_path_buf(), String::new()),
        diagnostics: vec![Diagnostic::warning(code, 0..0, message)],
    }
}

/// Compiles `catalog/music/` into `music.idx` and the track files.
///
/// Returns the diagnostics of every file that has any.
pub fn compile_all(catalog: &Path, output: &mut Output) -> Result<Vec<CheckedFile>> {
    let folder = catalog.join("music");
    let mut checked = Vec::new();
    let names = match load(&folder, "tracks.toml").and_then(|source| read_tracks(&source)) {
        Ok(names) => names,
        Err(file) => return Ok(vec![file]),
    };
    let mut listed = BTreeSet::new();
    let mut list = String::new();
    for name in &names {
        list.push_str(name);
        list.push_str("\r\n");
        listed.insert(name.clone());
    }
    let mut tracks: Vec<PathBuf> = fs::read_dir(&folder)?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "ogg" || extension == "wav")
        })
        .collect();
    tracks.sort();
    let mut found = BTreeSet::new();
    for path in &tracks {
        let stem = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().to_string())
            .unwrap_or_default();
        let ogg = path.extension().is_some_and(|extension| extension == "ogg");
        if !found.insert(stem.clone()) {
            checked.push(problem(
                path,
                Code::Name,
                format!("track `{stem}` has both an OGG and a WAV file"),
            ));
            continue;
        }
        if !listed.contains(&stem) {
            checked.push(warning(
                path,
                Code::Name,
                format!("`tracks.toml` does not list `{stem}`; the game never plays it"),
            ));
        }
        let bytes = fs::read(path).with_context(|| format!("reading {}", path.display()))?;
        let valid = match ogg {
            true => {
                OggVorbisInfo::from_bytes(&bytes).and_then(|info| info.track_loop().map(|_| ()))
            }
            false => WavInfo::from_bytes(&bytes).and_then(|info| info.validate()),
        };
        if let Err(error) = valid {
            checked.push(problem(path, Code::Represent, format!("{error:#}")));
            continue;
        }
        let target = match ogg {
            true => format!("music_ogg/{stem}.ogg"),
            false => format!("music/{stem}.wav"),
        };
        output.write(target, bytes)?;
    }
    let missing: Vec<&String> = names.iter().filter(|name| !found.contains(*name)).collect();
    if !missing.is_empty() {
        let names: Vec<&str> = missing.iter().map(|name| name.as_str()).collect();
        checked.push(problem(
            &folder.join("tracks.toml"),
            Code::Name,
            format!("no OGG or WAV file for {}", names.join(", ")),
        ));
    }
    output.write("music/music.idx", list)?;
    Ok(checked)
}

/// Decompiles the music into a scratch catalog, compiles it, and compares every native file with the stock file.
pub fn rebuild_all(vfs: &VFS) -> Result<Report> {
    let scratch = env::temp_dir().join(format!("test2-music-{}", process::id()));
    let _ = fs::remove_dir_all(&scratch);
    let catalog = scratch.join("catalog");
    let compiled = scratch.join("output");
    decompile_all(vfs, &catalog)?;
    let mut output = Output::new(Some(&compiled));
    let checked = compile_all(&catalog, &mut output)?;
    let mut report = Report::default();
    for file in &checked {
        let message = file
            .diagnostics
            .first()
            .map_or(String::new(), |diagnostic| diagnostic.message.clone());
        report.units.push((
            file.source.path.display().to_string(),
            Outcome::Failed(format!("the source does not compile: {message}")),
        ));
    }
    for file in &output.files {
        let name = file.path.to_string_lossy().to_string();
        let rebuilt = fs::read(compiled.join(&file.path))?;
        let stock = vfs.get(VFSPath::from(format!("ff7/data/{name}").as_str()))?;
        let outcome = match first_difference(&stock, &rebuilt) {
            None => Outcome::Identical,
            Some(offset) => {
                Outcome::Failed(format!("the rebuilt file differs from byte {offset:#x}"))
            }
        };
        report.units.push((name, outcome));
    }
    // The scratch folder holds only files that this run wrote.
    let _ = fs::remove_dir_all(&scratch);
    Ok(report)
}
