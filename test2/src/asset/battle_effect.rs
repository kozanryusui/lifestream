//! Decompiles and compiles the battle effect resources: the members of
//! `battle/magic.lgp` that no model package or Limit bank owns, and the loose
//! files of `battle/`.
//!
//! # Catalog layout
//!
//! `effects/` mirrors the folders of `magic.lgp`, and `battle_files/` holds
//! the loose files. Each source file keeps the native file name, because the
//! executable requests the resources by those names, and adds a suffix for
//! its source form:
//!
//! | Native file | Source files | Module |
//! | --- | --- | --- |
//! | `.rsd`, `.geo`, `.hrc`, `.script` | The native text, unchanged | this module |
//! | `.p` | `<name>.mesh` | [`crate::asset::model::mesh`] |
//! | `.tex` | `<name>.toml`, `<name>.png` | [`crate::asset::model::texture`] |
//! | `.s` | `<name>.sprites` | [`sprites`] |
//! | `.lmd`, `kage.dat`, `mark.dat` | `<name>.lmesh` | [`lmesh`] |
//! | `.ply` | `<name>.displacement` | [`displacement`] |
//!
//! The direct packages `enemy012.dat`, `enemy331.dat`, and `STAGE57.DAT` go
//! to `battle_files/<stem>/` folders (see [`direct`]). The development
//! leftovers `bomb_a.shp` and `honou.anm` have no source; the compiled
//! archive takes them from the stock archive.

pub mod direct;
pub mod displacement;
pub mod lmesh;
pub mod sprites;
pub mod tim;

use crate::asset::model::{compare, mesh, texture};
use crate::asset::reader::load;
use crate::diagnostic::{Code, Diagnostic, Severity};
use crate::output::Output;
use crate::project::CheckedFile;
use crate::rebuild::{Outcome, Report};
use crate::source::{SourceFile, Span};

use crate::lang::actor;
use anyhow::{bail, ensure, Context, Result};
use lifestream_formats::battle::{
    DirectFile, DirectJoints, LmdDisplacement, LmdMesh, PackedMotion, SpriteTable,
    StagePresentation,
};
use lifestream_formats::{MeshFile, Parsable, LGP};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Cursor;
use std::path::Path;
use std::{env, process};

/// Archive of the effect members.
const ARCHIVE: &str = "battle/magic.lgp";

/// Catalog folder of the `magic.lgp` effect members.
const EFFECTS: &str = "effects";

/// Prefix of the folder member names of `magic.lgp`; the catalog folders leave it out.
const FOLDER_PREFIX: &str = "ff7/data/battle/";

/// Catalog folder of the loose files of `battle/`.
const LOOSE: &str = "battle_files";

/// Development leftovers without a source; the compiled archive keeps the stock members.
const LEFTOVERS: [&str; 2] = ["bomb_a.shp", "honou.anm"];

/// Native extensions that stay text sources.
const TEXT: [&str; 4] = ["rsd", "geo", "hrc", "script"];

/// Returns the names of the `magic.lgp` members that no model package or Limit bank owns.
fn effect_members(archive: &LGP) -> Vec<String> {
    let names: BTreeSet<String> = archive.file_list().map(str::to_string).collect();
    // Named packages are the root members with a `.d` descriptor; Limit banks are root `.a00` members.
    let packages: BTreeSet<String> = names
        .iter()
        .filter(|name| !name.contains('/'))
        .filter_map(|name| name.strip_suffix(".d").map(str::to_string))
        .collect();
    names
        .iter()
        .filter(|name| {
            let root = !name.contains('/');
            let package = name
                .rsplit_once('.')
                .is_some_and(|(stem, _)| root && packages.contains(stem));
            let limit_bank = root && name.ends_with(".a00");
            !package && !limit_bank && !LEFTOVERS.contains(&name.as_str())
        })
        .cloned()
        .collect()
}

/// Returns the loose files of the `battle/` data folder, without the archives.
fn loose_files(battle: &Path) -> Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(battle).with_context(|| format!("reading {}", battle.display()))? {
        let path = entry?.path();
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        if path.is_file() && !name.to_ascii_lowercase().ends_with(".lgp") {
            names.push(name);
        }
    }
    names.sort();
    Ok(names)
}

/// Returns whether a file holds a direct package.
fn is_direct(name: &str) -> bool {
    lifestream_formats::battle::DirectFile::is_supported_file_name(name)
}

/// Returns the catalog folder name of a direct package: the lower-case name without `.dat`.
fn direct_stem(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    lower.strip_suffix(".dat").unwrap_or(&lower).to_string()
}

/// Returns the lower-case extension of a file name.
fn extension(name: &str) -> String {
    name.rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase())
        .unwrap_or_default()
}

/// Returns whether native bytes are LMD word array text.
fn is_word_text(bytes: &[u8]) -> bool {
    bytes.iter().find(|byte| !byte.is_ascii_whitespace()) == Some(&b'{')
}

/// Returns the source files of a native resource: names relative to its folder, and bytes.
///
/// Fails when the source form cannot rebuild the native bytes.
fn decompile_file(name: &str, bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>> {
    let lower = name.to_ascii_lowercase();
    Ok(match extension(name).as_str() {
        extension if TEXT.contains(&extension) => {
            ensure!(bytes.is_ascii(), "the text has bytes outside ASCII");
            vec![(name.to_string(), bytes.to_vec())]
        }
        "p" => {
            let text = mesh::render(&MeshFile::from_bytes(bytes)?)?;
            vec![(format!("{name}.mesh"), text.into_bytes())]
        }
        "tex" => {
            let (settings, png) = texture::render(bytes)?;
            vec![
                (format!("{name}.toml"), settings.into_bytes()),
                (format!("{name}.png"), png),
            ]
        }
        "s" => {
            let table = SpriteTable::from_bytes(bytes)?;
            ensure!(
                table.to_bytes()? == bytes,
                "the sprite table does not write back unchanged"
            );
            vec![(
                format!("{name}.sprites"),
                sprites::render(&table).into_bytes(),
            )]
        }
        "lmd" | "dat" if lower.ends_with(".lmd") || lower == "kage.dat" || lower == "mark.dat" => {
            let mesh = LmdMesh::from_bytes(bytes)?;
            let text = is_word_text(bytes);
            let written = match text {
                true => mesh.to_text()?.into_bytes(),
                false => mesh.to_bytes()?,
            };
            ensure!(
                written == bytes,
                "the LMD mesh does not write back unchanged"
            );
            vec![(
                format!("{name}.lmesh"),
                lmesh::render(&mesh, text).into_bytes(),
            )]
        }
        "ply" => {
            let count = bytes.len() / 8;
            let array = LmdDisplacement::from_reader(&mut Cursor::new(bytes), count)?;
            ensure!(
                array.to_bytes() == bytes,
                "the displacement array does not write back unchanged"
            );
            vec![(
                format!("{name}.displacement"),
                displacement::render(&array).into_bytes(),
            )]
        }
        _ => bail!("{name} has no source form"),
    })
}

/// Writes a file below `folder`, creating its folders.
fn write(folder: &Path, name: &str, bytes: &[u8]) -> Result<()> {
    let target = folder.join(name);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&target, bytes).with_context(|| format!("writing {}", target.display()))
}

/// Decompiles the effect members of `magic.lgp` into `catalog/effects/` and the loose files into `catalog/battle_files/`.
///
/// `data` is the game data folder.
pub fn decompile_all(data: &Path, catalog: &Path) -> Result<()> {
    let root = lifestream_vfs::resolve_data_root(data)?;
    let battle = root.join("battle");
    let archive = LGP::from_path(battle.join("magic.lgp"))?;
    for name in effect_members(&archive) {
        let bytes = archive.get(&name)?;
        let relative = name.strip_prefix(FOLDER_PREFIX).unwrap_or(&name);
        let (parent, base) = relative.rsplit_once('/').unwrap_or(("", relative));
        let files = decompile_file(base, &bytes).with_context(|| format!("magic.lgp/{name}"))?;
        for (file, bytes) in files {
            write(&catalog.join(EFFECTS).join(parent), &file, &bytes)?;
        }
    }
    for name in loose_files(&battle)? {
        let bytes = fs::read(battle.join(&name))?;
        if is_direct(&name) {
            let folder = catalog.join(LOOSE).join(direct_stem(&name));
            let files =
                direct::decompile(&name, &bytes).with_context(|| format!("battle/{name}"))?;
            for (file, bytes) in files {
                write(&folder, &file, &bytes)?;
            }
            continue;
        }
        for (file, bytes) in
            decompile_file(&name, &bytes).with_context(|| format!("battle/{name}"))?
        {
            write(&catalog.join(LOOSE), &file, &bytes)?;
        }
    }
    Ok(())
}

/// Returns the files below `folder`, relative to it with `/` between folders, sorted.
fn tree(folder: &Path) -> Result<Vec<String>> {
    let mut files = Vec::new();
    if !folder.is_dir() {
        return Ok(files);
    }
    let mut pending = vec![folder.to_path_buf()];
    while let Some(current) = pending.pop() {
        for entry in
            fs::read_dir(&current).with_context(|| format!("reading {}", current.display()))?
        {
            let path = entry?.path();
            if path.is_dir() {
                pending.push(path);
            } else if let Ok(relative) = path.strip_prefix(folder) {
                let parts: Vec<String> = relative
                    .components()
                    .map(|part| part.as_os_str().to_string_lossy().to_string())
                    .collect();
                files.push(parts.join("/"));
            }
        }
    }
    files.sort();
    Ok(files)
}

/// Returns a diagnostic file for a problem without a source location.
fn problem(path: &Path, message: String) -> CheckedFile {
    CheckedFile {
        source: SourceFile::new(
            path.to_path_buf(),
            fs::read_to_string(path).unwrap_or_default(),
        ),
        diagnostics: vec![Diagnostic::error(Code::Represent, 0..0, message)],
    }
}

/// Returns the native name and bytes of a source file, `None` for a file that another source file accompanies, or the file with problems.
fn compile_file(folder: &Path, relative: &str) -> Result<Option<(String, Vec<u8>)>, CheckedFile> {
    let path = folder.join(relative);
    let (parent, file) = match relative.rsplit_once('/') {
        Some((parent, file)) => (folder.join(parent), file),
        None => (folder.to_path_buf(), relative),
    };
    let native = |suffix: &str| relative.strip_suffix(suffix).map(str::to_string);
    if TEXT.contains(&extension(relative).as_str()) {
        let bytes =
            fs::read(&path).map_err(|error| problem(&path, format!("cannot read: {error}")))?;
        return Ok(Some((relative.to_string(), bytes)));
    }
    if let Some(name) = native(".mesh") {
        let mesh = load(&parent, file).and_then(|source| mesh::read(&source))?;
        let bytes = mesh
            .to_bytes()
            .map_err(|error| problem(&path, format!("{error:#}")))?;
        return Ok(Some((name, bytes)));
    }
    if let Some(name) = native(".toml") {
        let png_path = folder.join(format!("{name}.png"));
        let png = fs::read(&png_path).map_err(|error| {
            problem(
                &path,
                format!("cannot read {}: {error}", png_path.display()),
            )
        })?;
        let bytes = load(&parent, file).and_then(|source| texture::read(&source, &png))?;
        return Ok(Some((name, bytes)));
    }
    if relative.ends_with(".png") {
        return Ok(None);
    }
    if let Some(name) = native(".sprites") {
        let table = load(&parent, file).and_then(|source| sprites::read(&source))?;
        let bytes = table
            .to_bytes()
            .map_err(|error| problem(&path, format!("{error:#}")))?;
        return Ok(Some((name, bytes)));
    }
    if let Some(name) = native(".lmesh") {
        let (mesh, text) = load(&parent, file).and_then(|source| lmesh::read(&source))?;
        let bytes = match text {
            true => mesh.to_text().map(String::into_bytes),
            false => mesh.to_bytes(),
        }
        .map_err(|error| problem(&path, format!("{error:#}")))?;
        return Ok(Some((name, bytes)));
    }
    if let Some(name) = native(".displacement") {
        let array = load(&parent, file).and_then(|source| displacement::read(&source))?;
        return Ok(Some((name, array.to_bytes())));
    }
    Err(problem(
        &path,
        format!("{relative} is no known source file"),
    ))
}

/// Returns the file names that an RSD text references, with the extension the game looks for and their line spans.
///
/// The game replaces the last extension of the PLY name with `.P` and of each
/// texture name with `.TEX`.
fn rsd_references(text: &str) -> Vec<(String, &'static str, Span)> {
    let mut references = Vec::new();
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_end();
        let span = offset..offset + trimmed.len();
        if let Some(value) = trimmed.strip_prefix("PLY=") {
            references.push((value.to_string(), "p", span));
        } else if let Some((_, value)) = trimmed
            .strip_prefix("TEX[")
            .and_then(|rest| rest.split_once("]="))
        {
            references.push((value.to_string(), "tex", span));
        }
        offset += line.len();
    }
    references
}

/// Warns about RSD references whose base name no compiled member has.
///
/// The game resolves a name in the resource folder of the effect that loads
/// the RSD, or anywhere when the base name is unique in the archive. The
/// requesting effect is not part of the source, so the check accepts any
/// member with the base name.
fn check_references(folder: &Path, members: &BTreeSet<String>, checked: &mut Vec<CheckedFile>) {
    let mut basenames: BTreeMap<String, usize> = BTreeMap::new();
    for name in members {
        let base = name
            .rsplit_once('/')
            .map_or(name.as_str(), |(_, base)| base);
        *basenames.entry(base.to_ascii_lowercase()).or_default() += 1;
    }
    for rsd in members.iter().filter(|name| name.ends_with(".rsd")) {
        let path = folder.join(rsd.strip_prefix(FOLDER_PREFIX).unwrap_or(rsd));
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let mut diagnostics = Vec::new();
        for (value, suffix, span) in rsd_references(&text) {
            let stem = value
                .rsplit_once('.')
                .map_or(value.as_str(), |(stem, _)| stem);
            let base = format!("{stem}.{suffix}").to_ascii_lowercase();
            if !basenames.contains_key(&base) {
                diagnostics.push(Diagnostic::warning(
                    Code::Name,
                    span,
                    format!("no member resolves `{value}`; the game looks for `{base}`"),
                ));
            }
        }
        if !diagnostics.is_empty() {
            checked.push(CheckedFile {
                source: SourceFile::new(path, text),
                diagnostics,
            });
        }
    }
}

/// Compiles `catalog/effects/` into members of `battle/magic.lgp` and `catalog/battle_files/` into the loose files of `battle/`.
///
/// Returns the diagnostics of every file that has any.
pub fn compile_all(catalog: &Path, output: &mut Output) -> Result<Vec<CheckedFile>> {
    let mut checked = Vec::new();
    let effects = catalog.join(EFFECTS);
    let mut members = BTreeSet::new();
    for relative in tree(&effects)? {
        match compile_file(&effects, &relative) {
            Ok(Some((name, bytes))) => {
                // Folder members carry the full data path in the archive.
                let name = match name.contains('/') {
                    true => format!("{FOLDER_PREFIX}{name}"),
                    false => name,
                };
                output.write(Path::new(ARCHIVE).join(&name), bytes)?;
                members.insert(name.to_ascii_lowercase());
            }
            Ok(None) => {}
            Err(file) => checked.push(file),
        }
    }
    check_references(&effects, &members, &mut checked);
    let loose = catalog.join(LOOSE);
    for relative in tree(&loose)? {
        // Files in subfolders belong to the direct packages.
        if relative.contains('/') {
            continue;
        }
        match compile_file(&loose, &relative) {
            Ok(Some((name, bytes))) => output.write(Path::new("battle").join(&name), bytes)?,
            Ok(None) => {}
            Err(file) => checked.push(file),
        }
    }
    if loose.is_dir() {
        let mut folders: Vec<_> = fs::read_dir(&loose)?
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.is_dir())
            .collect();
        folders.sort();
        for folder in folders {
            if let Some((name, bytes)) = direct::compile(&folder, &mut checked)? {
                output.write(Path::new("battle").join(name), bytes)?;
            }
        }
    }
    Ok(checked)
}

/// Returns the byte offsets of the normalized address words of a native file.
fn address_offsets(name: &str) -> Vec<usize> {
    match extension(name).as_str() {
        "p" => mesh::address_offsets(),
        "tex" => vec![texture::PALETTE_ADDRESS, texture::PIXEL_ADDRESS],
        _ => Vec::new(),
    }
}

/// Decompiles the effect resources into a scratch catalog, compiles it, and compares every member and file with the stock data.
///
/// `data` is the game data folder.
pub fn rebuild_all(data: &Path) -> Result<Report> {
    let scratch = env::temp_dir().join(format!("test2-battle-effects-{}", process::id()));
    let _ = fs::remove_dir_all(&scratch);
    let catalog = scratch.join("catalog");
    let built = scratch.join("output");
    decompile_all(data, &catalog)?;
    let mut output = Output::new(Some(&built));
    let checked = compile_all(&catalog, &mut output)?;
    let mut report = Report::default();
    let error = checked.iter().find_map(|file| {
        file.diagnostics
            .iter()
            .find(|diagnostic| diagnostic.severity == Severity::Error)
            .map(|diagnostic| (file, diagnostic))
    });
    if let Some((file, diagnostic)) = error {
        report.units.push((
            file.source.path.display().to_string(),
            Outcome::Failed(format!(
                "the source does not compile: {}",
                diagnostic.message
            )),
        ));
    }
    let root = lifestream_vfs::resolve_data_root(data)?;
    let battle = root.join("battle");
    let archive = LGP::from_path(battle.join("magic.lgp"))?;
    let mut compiled = output
        .archives
        .remove(Path::new(ARCHIVE))
        .unwrap_or_default();
    for name in effect_members(&archive) {
        let stock = archive.get(&name)?;
        let outcome = match compiled.remove(&name) {
            None => Outcome::Failed("the catalog does not produce this member".to_string()),
            Some(rebuilt) => compare(&stock, &rebuilt, &address_offsets(&name)),
        };
        report.units.push((format!("magic.lgp/{name}"), outcome));
    }
    for name in compiled.keys() {
        report.units.push((
            format!("magic.lgp/{name}"),
            Outcome::Failed("the stock archive has no such member".to_string()),
        ));
    }
    for name in loose_files(&battle)? {
        let stock = fs::read(battle.join(&name))?;
        let outcome = match fs::read(built.join("battle").join(&name)) {
            Ok(rebuilt) if is_direct(&name) => direct_outcome(&stock, &rebuilt)?,
            Ok(rebuilt) => compare(&stock, &rebuilt, &address_offsets(&name)),
            Err(_) => Outcome::Failed("the catalog does not produce this file".to_string()),
        };
        report.units.push((format!("battle/{name}"), outcome));
    }
    // The scratch folder holds only files that this run wrote.
    let _ = fs::remove_dir_all(&scratch);
    Ok(report)
}

/// Returns the outcome of a rebuilt direct package.
///
/// The package may differ in the actor stream layout that the actor language
/// normalizes, and in the two motion normalizations: the first payload word
/// is the frame count, and the stream bits after the last frame are 0.
fn direct_outcome(stock: &[u8], rebuilt: &[u8]) -> Result<Outcome> {
    if stock == rebuilt {
        return Ok(Outcome::Identical);
    }
    let old = DirectFile::from_bytes(stock)?;
    let new = DirectFile::from_bytes(rebuilt)?;
    if old.sections.len() != new.sections.len() || old.modes != new.modes {
        return Ok(Outcome::Failed(
            "the rebuilt package has other sections".to_string(),
        ));
    }
    let count = old.sections.len();
    let enemy =
        DirectJoints::from_section(old.sections.first().map(Vec::as_slice).unwrap_or_default())
            .is_ok()
            && StagePresentation::from_bytes(
                old.sections.first().map(Vec::as_slice).unwrap_or_default(),
            )
            .is_err();
    let joints = match enemy {
        true => {
            DirectJoints::from_section(old.sections.first().map(Vec::as_slice).unwrap_or_default())?
                .joints
                .len()
        }
        false => 0,
    };
    let mut notes = BTreeSet::new();
    for (index, (a, b)) in old.sections.iter().zip(&new.sections).enumerate() {
        if a == b {
            continue;
        }
        let same = match (enemy, index) {
            (true, 1) => {
                notes.insert("actor stream layout");
                actor::decompile_enemy_member(a)?.0 == actor::decompile_enemy_member(b)?.0
            }
            (true, motion) if motion >= 2 && motion + 1 < count => {
                notes.insert("motion first words and unread bits");
                let following: Vec<u8> = old
                    .sections
                    .iter()
                    .skip(motion + 1)
                    .flatten()
                    .copied()
                    .collect();
                let record = PackedMotion::from_payload(u32::try_from(joints + 1)?, a, &following)?;
                let mut normalized = a.clone();
                let word = u16::try_from(record.frame_count)?.to_le_bytes();
                if let Some(target) = normalized.get_mut(..2) {
                    target.copy_from_slice(&word);
                }
                for bit in record.consumed_bits()?..8 * a.len().saturating_sub(5) {
                    if let Some(byte) = normalized.get_mut(5 + bit / 8) {
                        *byte &= !(0x80 >> (bit % 8));
                    }
                }
                normalized == *b
            }
            _ => false,
        };
        if !same {
            return Ok(Outcome::Failed(format!("section {index} differs")));
        }
    }
    let notes: Vec<&str> = notes.into_iter().collect();
    Ok(Outcome::Normalized(notes.join("; ")))
}
