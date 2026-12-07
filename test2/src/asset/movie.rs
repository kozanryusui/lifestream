//! Decompiles and compiles the movies and the movie cameras.
//!
//! | Source | Native file |
//! | --- | --- |
//! | `movies/<name>.avi` | `movies/<name>.avi`, unchanged |
//! | `movies/en/<name>.avi` | `lang-en/movies/<name>.avi`, unchanged |
//! | `movies/<name>.camera` | Member `<name>.cam` of `cd/moviecam.lgp` and of its copy `movies/moviecam.lgp` |
//!
//! The movies are Matroska files with VP8 video and optional Vorbis audio,
//! despite their `.avi` names; video tools edit them, and the compiler
//! copies them and checks their tracks (see [`lifestream_formats::media`]). The movie
//! clock follows the frame rate of each movie.
//!
//! # `<name>.camera`
//!
//! ```text
//! camera 1
//! f 4096 0 0 0 4096 0 0 0 4096 0 -300 1200 0 0 300
//! ```
//!
//! Header `camera 1`, then an `f` record per movie frame with 15 numbers:
//! the camera X, Y, and Z axes (Q12, 4096 is 1.0), the camera position in
//! field units, the screen X and Y anchor in logical screen pixels, and
//! the focal length (0 keeps the projection of the previous frame).
//! The word at `0x12` repeats the Z component of the Z axis and derives.
//! The game does not read the record word at `0x26` (0 or 1 in stock data);
//! the compiler writes 0, and the rebuild compares it as a normalization.
//! The executable pairs movies and cameras by its own tables, not by name.
//! `list.txt`, a
//! development listing that the game does not read, comes from the stock
//! archive.

use crate::asset::reader::{parse_number, records};
use crate::diagnostic::{Code, Diagnostic};
use crate::output::Output;
use crate::project::CheckedFile;
use crate::rebuild::{first_difference, Outcome, Report};
use crate::source::SourceFile;

use anyhow::{ensure, Context, Result};
use lifestream_formats::common::geometry::{VectorI16, VectorI32};
use lifestream_formats::media::MovieInfo;
use lifestream_formats::{MovieCamera, MovieCameraRecord};
use lifestream_vfs::{VFSPath, VFS};
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};
use std::{env, process};

/// Header line of a camera file.
const HEADER: &str = "camera 1";
/// Camera archives that the compiler writes; the game reads the first.
const ARCHIVES: [&str; 2] = ["cd/moviecam.lgp", "movies/moviecam.lgp"];
/// Bytes of a camera record.
const RECORD_BYTES: usize = 0x28;
/// Record offset of the word that the game does not read.
const UNREAD_WORD: usize = 0x26;

/// Returns the text of a movie camera.
///
/// Fails when the word at `0x12` does not repeat the Z component of the Z axis.
pub fn render(camera: &MovieCamera) -> Result<String> {
    let mut out = format!("{HEADER}\n");
    for (index, record) in camera.records.iter().enumerate() {
        ensure!(
            record.unused_0x12 == record.axis_z.z,
            "record {index}: the word at 0x12 does not repeat the Z axis Z component"
        );
        let [x, y, z] = [&record.axis_x, &record.axis_y, &record.axis_z];
        let p = &record.position;
        let _ = writeln!(
            out,
            "f {} {} {} {} {} {} {} {} {} {} {} {} {} {} {}",
            x.x,
            x.y,
            x.z,
            y.x,
            y.y,
            y.z,
            z.x,
            z.y,
            z.z,
            p.x,
            p.y,
            p.z,
            record.screen_x,
            record.screen_y,
            record.focal_length
        );
    }
    Ok(out)
}

/// Returns the movie camera of a `.camera` file.
pub fn read(source: &SourceFile) -> Result<MovieCamera, CheckedFile> {
    let (lines, mut diagnostics) = records(source, HEADER);
    let mut camera = MovieCamera {
        records: Vec::new(),
    };
    for (span, tokens) in lines {
        let record = match tokens.split_first() {
            Some((&"f", values)) if values.len() == 15 => (|| {
                let short: Vec<i16> = values
                    .iter()
                    .enumerate()
                    .filter(|(index, _)| !(9..12).contains(index))
                    .map(|(_, value)| parse_number(value))
                    .collect::<Option<_>>()?;
                let long: Vec<i32> = values
                    .get(9..12)?
                    .iter()
                    .map(|value| parse_number(value))
                    .collect::<Option<_>>()?;
                let vector = |at: usize| -> Option<VectorI16> {
                    Some(VectorI16 {
                        x: *short.get(at)?,
                        y: *short.get(at + 1)?,
                        z: *short.get(at + 2)?,
                    })
                };
                let axis_z = vector(6)?;
                Some(MovieCameraRecord {
                    axis_x: vector(0)?,
                    axis_y: vector(3)?,
                    unused_0x12: axis_z.z,
                    axis_z,
                    position: VectorI32 {
                        x: *long.first()?,
                        y: *long.get(1)?,
                        z: *long.get(2)?,
                    },
                    screen_x: *short.get(9)?,
                    screen_y: *short.get(10)?,
                    focal_length: *short.get(11)?,
                    unused_0x26: 0,
                })
            })(),
            _ => None,
        };
        match record {
            Some(record) => camera.records.push(record),
            None => diagnostics.push(Diagnostic::error(
                Code::Syntax,
                span,
                format!(
                    "`{}` is not a camera record of 15 numbers",
                    tokens.join(" ")
                ),
            )),
        }
    }
    match diagnostics.is_empty() {
        true => Ok(camera),
        false => Err(CheckedFile {
            source: SourceFile::new(source.path.clone(), source.text.clone()),
            diagnostics,
        }),
    }
}

/// Writes a file below `root`, creating its folder.
fn write(root: &Path, path: &Path, bytes: &[u8]) -> Result<()> {
    let target = root.join(path);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&target, bytes).with_context(|| format!("writing {}", target.display()))
}

/// Decompiles the movies and cameras into `catalog/movies/`.
pub fn decompile_all(vfs: &VFS, catalog: &Path) -> Result<()> {
    let mut paths: Vec<&VFSPath> = vfs.file_list().collect();
    paths.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    for path in paths {
        let name = path.as_str();
        let file = path.filename();
        let extension = path.extension().to_ascii_lowercase();
        let target = if name.starts_with("ff7/data/movies/") && extension == "avi" {
            PathBuf::from("movies").join(file)
        } else if name.starts_with("ff7/data/lang-en/movies/") && extension == "avi" {
            PathBuf::from("movies/en").join(file)
        } else if name.starts_with("ff7/data/cd/") && extension == "cam" {
            let camera = vfs.get_parsed::<MovieCamera>(path)?;
            let text = render(&camera).with_context(|| format!("camera {file}"))?;
            let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
            write(
                catalog,
                &PathBuf::from("movies").join(format!("{stem}.camera")),
                text.as_bytes(),
            )?;
            continue;
        } else {
            continue;
        };
        write(catalog, &target, &vfs.get(path)?)?;
    }
    Ok(())
}

/// Returns the files of a folder, sorted; an empty list when the folder is missing.
fn files(folder: &Path) -> Result<Vec<PathBuf>> {
    if !folder.is_dir() {
        return Ok(Vec::new());
    }
    let mut paths: Vec<PathBuf> = fs::read_dir(folder)?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.is_file())
        .collect();
    paths.sort();
    Ok(paths)
}

/// Compiles `catalog/movies/` into the movies and the camera archives.
///
/// Returns the diagnostics of every file that has any.
pub fn compile_all(catalog: &Path, output: &mut Output) -> Result<Vec<CheckedFile>> {
    let folder = catalog.join("movies");
    let mut checked = Vec::new();
    for (source_folder, target) in [
        (folder.clone(), "movies"),
        (folder.join("en"), "lang-en/movies"),
    ] {
        for path in files(&source_folder)? {
            let Some(file) = path
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
            else {
                continue;
            };
            let extension = path
                .extension()
                .map(|extension| extension.to_string_lossy().to_ascii_lowercase());
            match extension.as_deref() {
                Some("avi") => {
                    let bytes =
                        fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
                    match MovieInfo::from_bytes(&bytes).and_then(|info| info.validate()) {
                        Ok(()) => output.write(Path::new(target).join(&file), bytes)?,
                        Err(error) => checked.push(CheckedFile {
                            source: SourceFile::new(path.clone(), String::new()),
                            diagnostics: vec![Diagnostic::error(
                                Code::Represent,
                                0..0,
                                format!("{error:#}"),
                            )],
                        }),
                    }
                }
                Some("camera") if target == "movies" => {
                    let text = fs::read_to_string(&path)
                        .with_context(|| format!("reading {}", path.display()))?;
                    match read(&SourceFile::new(path.clone(), text)) {
                        Ok(camera) => {
                            let bytes = camera.to_bytes()?;
                            let stem = file.trim_end_matches(".camera");
                            for archive in ARCHIVES {
                                output.write(
                                    Path::new(archive).join(format!("{stem}.cam")),
                                    &bytes,
                                )?;
                            }
                        }
                        Err(file) => checked.push(file),
                    }
                }
                _ => {}
            }
        }
    }
    Ok(checked)
}

/// Decompiles the movies and cameras into a scratch catalog, compiles it, and compares every native file with the stock file.
pub fn rebuild_all(vfs: &VFS) -> Result<Report> {
    let scratch = env::temp_dir().join(format!("test2-movies-{}", process::id()));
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
    let mut units: Vec<(String, Vec<u8>)> = Vec::new();
    for file in &output.files {
        let name = file.path.to_string_lossy().to_string();
        // Archive members stay in memory; loose files are in the output folder.
        if let Some(bytes) = ARCHIVES.iter().find_map(|archive| {
            let member = file.path.strip_prefix(archive).ok()?;
            output
                .archives
                .get(Path::new(archive))?
                .get(&member.to_string_lossy().to_string())
                .cloned()
        }) {
            units.push((name, bytes));
        } else {
            units.push((name, fs::read(compiled.join(&file.path))?));
        }
    }
    // The scratch folder holds only files that this run wrote.
    let _ = fs::remove_dir_all(&scratch);
    for (name, rebuilt) in units {
        let stock_name = name.replace("moviecam.lgp/", "");
        let stock = vfs.get(VFSPath::from(format!("ff7/data/{stock_name}").as_str()))?;
        let outcome = match first_difference(&stock, &rebuilt) {
            None => Outcome::Identical,
            Some(_) if name.ends_with(".cam") => {
                // The compiler writes 0 to the record word at 0x26, which the game does not read.
                let mut normalized = stock.clone();
                for record in normalized.chunks_exact_mut(RECORD_BYTES) {
                    if let Some(word) = record.get_mut(UNREAD_WORD..UNREAD_WORD + 2) {
                        word.fill(0);
                    }
                }
                match first_difference(&normalized, &rebuilt) {
                    None => Outcome::Normalized("the record word at 0x26 is 0".to_string()),
                    Some(offset) => {
                        Outcome::Failed(format!("the rebuilt file differs from byte {offset:#x}"))
                    }
                }
            }
            Some(offset) => {
                Outcome::Failed(format!("the rebuilt file differs from byte {offset:#x}"))
            }
        };
        report.units.push((name, outcome));
    }
    Ok(report)
}
