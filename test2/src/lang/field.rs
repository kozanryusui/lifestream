//! Decompiles and compiles the `field 1` language and the field files.
//!
//! The rebuild unit is the script section of a field file: the header, the
//! entity names, the music offsets, the entry tables of the entities, the
//! script code, the dialog table, and the music blocks. The other sections
//! come from the asset files of [`crate::asset::field`]; the container rebuild
//! checks them with the stock script section, so that script normalizations
//! do not hide asset differences.
//!
//! `fields/maplist.toml` lists the field names by field ID; exits name their
//! destinations through it.
//!
//! | Module | Content |
//! | --- | --- |
//! | [`commands`] | Command forms of the native instructions |
//! | [`convert`] | Single instructions to lines and back |
//! | [`kawai`] | Model visual commands |
//! | [`layout`] | Entry slot tables |
//! | [`lower`] | Compiler of entity code |
//! | [`memory`] | Bank selectors and memory names |
//! | [`notes`] | Comments that name asset IDs |
//! | [`opcodes`] | Native instructions and their operand bytes |
//! | [`raise`] | Decompiler of entity code |
//! | [`section`] | Parts of the script section |
//! | [`source`] | Source files of a field |
//! | [`statement`] | Statements and conditions |

mod notes;
mod section;
mod source;

use lifestream_lang::field::{commands, convert, kawai, lower, memory, opcodes, raise, statement};

use crate::asset::field as assets;
use crate::asset::model as asset_model;
use crate::asset::names::Names;
use crate::asset::reader::{load, parse, Reader};
use crate::diagnostic::{Code, Diagnostic, Severity};
use crate::memory::{
    check_overlaps, read_catalog, PendingDefinitions, Placement, SavedDeclaration, SavedNames,
};
use crate::output::Output;
use crate::project::CheckedFile;
use crate::rebuild::{first_difference, Outcome, Report};
use crate::source::SourceFile;
use section::Section;
use source::FieldSources;

use anyhow::{anyhow, ensure, Context, Result};
use lifestream_formats::common::compression::decompress_lzss;
use lifestream_formats::common::lzss::compress_lzss_with;
use lifestream_formats::fld::FieldFile;
use lifestream_formats::{FieldSizes, MapList, Parsable, ALLOCATION_MARGIN};
use lifestream_vfs::{VFSPath, VFS};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::{env, process};

/// Returns the field names of the maplist, by field ID.
fn maplist(vfs: &VFS) -> Result<Vec<String>> {
    let maplist = vfs.get_parsed::<MapList>(&VFSPath::from("ff7/data/field/maplist"))?;
    Ok(maplist.fields.iter().map(|name| name.to_string()).collect())
}

/// Returns the names of the fields that have a field file.
fn field_names(vfs: &VFS) -> Result<Vec<String>> {
    Ok(maplist(vfs)?
        .into_iter()
        .filter(|name| vfs.file_exists(VFSPath::from(format!("ff7/data/field/{name}").as_str())))
        .collect())
}

/// Field registration of `fields/maplist.toml`.
pub struct MapListSource {
    /// Field names by field ID.
    pub fields: Vec<String>,
    /// Allocation sizes of the field files by field ID, in bytes; shorter than `fields` when
    /// the last fields have no entry.
    pub sizes: Vec<u32>,
}

/// Returns the text of `fields/maplist.toml`.
fn render_maplist(maplist: &MapListSource) -> String {
    let mut out = String::from(
        "schema_version = 1\n\n# Fields by field ID. `allocation` is the allocation size of the\n# decompressed field file without the 2000000 bytes that the game adds.\n",
    );
    for (id, name) in maplist.fields.iter().enumerate() {
        out.push_str(&format!(
            "\n[[field]]\nname = {}\n",
            assets::models::quoted(name)
        ));
        if let Some(size) = maplist.sizes.get(id) {
            out.push_str(&format!("allocation = {size}\n"));
        }
    }
    out
}

/// Returns `fields/maplist.toml` of the catalog.
fn read_maplist(catalog: &Path) -> Result<MapListSource, CheckedFile> {
    let source = load(&catalog.join("fields"), "maplist.toml")?;
    let document = parse(&source)?;
    let root = document.as_table();
    let mut reader = Reader::new();
    reader.integer(root, "schema_version", 1, 1);
    reader.known_keys(root, &["schema_version", "field"]);
    let mut maplist = MapListSource {
        fields: Vec::new(),
        sizes: Vec::new(),
    };
    for table in reader.tables(root, "field") {
        reader.known_keys(table, &["name", "allocation"]);
        let name = reader.string(table, "name");
        if !name.is_ascii() || name.len() > 31 || name.contains('\0') {
            reader.error(
                table.get("name"),
                table,
                "a field name needs at most 31 ASCII characters",
            );
        }
        maplist.fields.push(name);
        if table.contains_key("allocation") {
            if maplist.sizes.len() + 1 != maplist.fields.len() {
                reader.error(
                    table.get("allocation"),
                    table,
                    "only the last fields can lack an `allocation`",
                );
            }
            let size = reader.integer(
                table,
                "allocation",
                0,
                i64::from(u32::MAX - ALLOCATION_MARGIN),
            );
            maplist.sizes.push(size as u32);
        }
    }
    match reader.finish(&source) {
        None => Ok(maplist),
        Some(file) => Err(file),
    }
}

/// Writes the asset files of a field into the field folder at `root`.
fn write_assets(root: &Path, files: &[(PathBuf, Vec<u8>)]) -> Result<()> {
    for (path, bytes) in files {
        let target = root.join(path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&target, bytes).with_context(|| format!("writing {}", target.display()))?;
    }
    Ok(())
}

/// Returns the script section of a field file.
fn script_section(vfs: &VFS, name: &str) -> Result<Vec<u8>> {
    let raw = vfs.get(VFSPath::from(format!("ff7/data/field/{name}").as_str()))?;
    let data = decompress_lzss(&raw)?;
    let word = |at: usize| -> Result<usize> {
        let bytes = data.get(at..at + 4).context("field file header")?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize)
    };
    let first = word(6)?;
    let length = word(first)?;
    Ok(data
        .get(first + 4..first + 4 + length)
        .context("script section exceeds the field file")?
        .to_vec())
}

/// Decompiles every field into `catalog/fields/<field>/` and writes
/// `catalog/fields/maplist.toml`.
///
/// Adds the saved memory of each field to `placement` and returns the
/// `definitions.fasm` files to write after placement.
pub fn decompile_all(
    vfs: &VFS,
    catalog: &Path,
    placement: &mut Placement,
) -> Result<Vec<PendingDefinitions>> {
    let fields = maplist(vfs)?;
    let sizes = vfs
        .get_parsed::<FieldSizes>(&VFSPath::from("ff7/data/field/flevel.siz"))?
        .sizes;
    fs::create_dir_all(catalog.join("fields"))?;
    fs::write(
        catalog.join("fields").join("maplist.toml"),
        render_maplist(&MapListSource {
            fields: fields.clone(),
            sizes,
        }),
    )?;
    let id_names = Names::load(vfs)?;
    let mut pending = Vec::new();
    for name in field_names(vfs)? {
        let raw = vfs.get(VFSPath::from(format!("ff7/data/field/{name}").as_str()))?;
        let decompressed = decompress_lzss(&raw)?;
        let file =
            FieldFile::from_decompressed(&decompressed).with_context(|| format!("field {name}"))?;
        let encoder = assets::stock_encoder(&raw, &decompressed)?;
        let labels: Vec<String> = file
            .models
            .models
            .iter()
            .map(|model| model.name.clone())
            .collect();
        let (section, _) = Section::parse(&script_section(vfs, &name)?)
            .with_context(|| format!("field {name}"))?;
        let files = source::raise_field(&section, &name, &labels, &id_names)
            .with_context(|| format!("field {name}"))?;
        ensure!(
            labels.len() == usize::from(section.model_count),
            "field {name}: the script section counts {} models, the model loader {}",
            section.model_count,
            labels.len()
        );
        let names = source::model_names(&name, &labels, labels.len());
        let asset_files = assets::decompile(&file, &name, &fields, &names, &id_names)
            .with_context(|| format!("field {name}"))?;
        let root = catalog.join("fields").join(&name);
        fs::create_dir_all(root.join("entities"))?;
        fs::write(
            root.join("field.toml"),
            files.field.clone() + &assets::render_container(&file, &encoder),
        )?;
        write_assets(&root, &asset_files)?;
        fs::write(root.join("en.fftext"), &files.texts)?;
        for (entity, text) in &files.entities {
            fs::write(root.join("entities").join(format!("{entity}.fasm")), text)?;
        }
        if let Some((script, captions)) = &files.tutorial {
            fs::write(root.join("tutorial.tasm"), script)?;
            fs::write(root.join("tutorial.fftext"), captions)?;
        }
        placement.add(&format!("field:{name}"), &files.usage.saved);
        pending.push(PendingDefinitions {
            path: root.join("definitions.fasm"),
            prefix: files.definitions_prefix,
            uses: files.usage.saved,
        });
    }
    Ok(pending)
}

/// Returns a source file, or `None` when the file does not exist.
fn read_source(path: PathBuf) -> Result<Option<SourceFile>> {
    match path.is_file() {
        true => {
            let text =
                fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
            Ok(Some(SourceFile::new(path, text)))
        }
        false => Ok(None),
    }
}

/// Returns the source files of a field folder.
fn field_sources(root: &Path) -> Result<FieldSources> {
    let required = |name: &str| -> Result<SourceFile> {
        read_source(root.join(name))?.with_context(|| format!("{} has no {name}", root.display()))
    };
    let mut entities = HashMap::new();
    let folder = root.join("entities");
    if folder.is_dir() {
        for entry in fs::read_dir(&folder)? {
            let path = entry?.path();
            if path.extension().is_none_or(|extension| extension != "fasm") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
                continue;
            };
            let stem = stem.to_string();
            if let Some(file) = read_source(path)? {
                entities.insert(stem, file);
            }
        }
    }
    let tutorial = match (
        read_source(root.join("tutorial.tasm"))?,
        read_source(root.join("tutorial.fftext"))?,
    ) {
        (Some(script), Some(captions)) => Some((script, captions)),
        _ => None,
    };
    Ok(FieldSources {
        field: required("field.toml")?,
        models: required("models.toml")?,
        definitions: read_source(root.join("definitions.fasm"))?,
        entities,
        texts: required("en.fftext")?,
        tutorial,
    })
}

/// Compiles `catalog/fields/` into the members of `field/flevel.lgp`: the
/// compressed field file of each field, `maplist`, and `flevel.siz`.
///
/// Returns the diagnostics of every file that has any.
pub fn compile_all(catalog: &Path, output: &mut Output) -> Result<Vec<CheckedFile>> {
    let maplist = match read_maplist(catalog) {
        Ok(maplist) => maplist,
        Err(file) => return Ok(vec![file]),
    };
    let (saved_catalog, catalog_file) = read_catalog(catalog)?;
    let mut checked: Vec<CheckedFile> = catalog_file.into_iter().collect();
    let archive = Path::new("field/flevel.lgp");
    output.write(
        archive.join("maplist"),
        MapList {
            fields: maplist.fields.clone(),
        }
        .to_bytes()?,
    )?;
    output.write(
        archive.join("flevel.siz"),
        FieldSizes {
            sizes: maplist.sizes.clone(),
        }
        .to_bytes()?,
    )?;
    let fields = catalog.join("fields");
    let mut roots: Vec<PathBuf> = fs::read_dir(&fields)
        .with_context(|| format!("reading {}", fields.display()))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.is_dir())
        .collect();
    roots.sort();
    let models = asset_model::index(catalog)?;
    let mut saved = Vec::new();
    // Triangle counts of the compiled fields and the exits to check against them.
    let mut triangles: HashMap<String, usize> = HashMap::new();
    let mut exits = Vec::new();
    for root in roots {
        let Some(name) = root.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let sources = field_sources(&root)?;
        match source::compile_field(&sources, &saved_catalog, &mut saved) {
            Ok((section, mut warnings)) => {
                checked.append(&mut warnings);
                match assets::compile(&root, name, &maplist.fields, section.write()?) {
                    Ok((file, encoder)) => match check_field(&file, name, &root, &maplist, output)?
                    {
                        Some(failed) => checked.push(failed),
                        None => {
                            if let Some(found) = check_models(&file, &root, models.as_ref()) {
                                let failed = found
                                    .diagnostics
                                    .iter()
                                    .any(|diagnostic| diagnostic.severity == Severity::Error);
                                checked.push(found);
                                // A field with an error writes no native file.
                                if failed {
                                    continue;
                                }
                            }
                            triangles.insert(name.to_string(), file.walkmesh.triangles.len());
                            for (slot, exit) in file.map.raw_exits.iter().enumerate() {
                                if exit.destination_field_id != 0x7FFF {
                                    exits.push((root.clone(), slot, exit.clone()));
                                }
                            }
                            output.write(
                                archive.join(name),
                                compress_lzss_with(&file.to_decompressed()?, &encoder)?,
                            )?;
                        }
                    },
                    Err(mut found) => checked.append(&mut found),
                }
            }
            Err(mut found) => checked.append(&mut found),
        }
    }
    for (root, slot, exit) in exits {
        let destination = maplist
            .fields
            .get(usize::from(exit.destination_field_id))
            .cloned()
            .unwrap_or_default();
        let Some(count) = triangles.get(&destination) else {
            continue;
        };
        if usize::from(exit.destination_walkmesh) >= *count {
            let path = root.join("navigation.toml");
            let text = fs::read_to_string(&path).unwrap_or_default();
            checked.push(CheckedFile {
                source: SourceFile::new(path, text),
                diagnostics: vec![Diagnostic::error(
                    Code::Range,
                    0..0,
                    format!(
                        "exit slot {slot} places the player on triangle {} of `{destination}`, which has {count} triangles",
                        exit.destination_walkmesh
                    ),
                )],
            });
        }
    }
    let mut declarations: Vec<&SavedDeclaration> = saved_catalog.declarations.values().collect();
    declarations.extend(saved.iter());
    for (path, warning) in check_overlaps(&declarations) {
        match checked.iter_mut().find(|file| file.source.path == path) {
            Some(file) => file.diagnostics.push(warning),
            None => {
                let text = fs::read_to_string(&path).unwrap_or_default();
                checked.push(CheckedFile {
                    source: SourceFile::new(path, text),
                    diagnostics: vec![warning],
                });
            }
        }
    }
    Ok(checked)
}

/// Checks that the field models name skeletons and animations of the catalog.
///
/// A missing skeleton or animation is an error. An animation with fewer
/// joint channels than its skeleton has bones is a warning: the game reads a
/// rotation for every bone, and 32 stock pairs already have this mismatch.
fn check_models(
    file: &FieldFile,
    root: &Path,
    models: Option<&asset_model::ModelIndex>,
) -> Option<CheckedFile> {
    let models = models?;
    let mut diagnostics = Vec::new();
    for (index, model) in file.models.models.iter().enumerate() {
        let skeleton = model.hrc.to_lowercase();
        let skeleton = skeleton.strip_suffix(".hrc").unwrap_or(&skeleton);
        let bones = models.bones.get(skeleton);
        if bones.is_none() {
            diagnostics.push(Diagnostic::error(
                Code::Name,
                0..0,
                format!(
                    "model {index} uses the skeleton `{}`, which no model folder has",
                    model.hrc
                ),
            ));
        }
        for animation in &model.animations {
            let name = animation.name.to_lowercase();
            // Labels carry exporter suffixes such as `.aki`; the member is `<stem>.a`.
            let clip = name
                .rsplit_once('.')
                .map_or(name.as_str(), |(stem, _)| stem);
            match (models.joints.get(clip), bones) {
                (None, _) => diagnostics.push(Diagnostic::error(
                    Code::Name,
                    0..0,
                    format!("model {index} uses the animation `{}`, which `animations/field/` does not have", animation.name),
                )),
                (Some(joints), Some(bones)) if *joints > 0 && joints < bones => {
                    diagnostics.push(Diagnostic::warning(
                        Code::Behavior,
                        0..0,
                        format!(
                            "model {index}: animation `{}` has {joints} joint channels for {bones} bones",
                            animation.name
                        ),
                    ))
                }
                _ => {}
            }
        }
    }
    (!diagnostics.is_empty()).then(|| {
        let path = root.join("models.toml");
        let text = fs::read_to_string(&path).unwrap_or_default();
        CheckedFile {
            source: SourceFile::new(path, text),
            diagnostics,
        }
    })
}

/// Number of formations in the collections that the kernel block lookup reaches: 255 collections of four.
const REACHABLE_FORMATIONS: u16 = 255 * 4;

/// Checks the native capacities of a compiled field and records their use in `output`.
///
/// Returns the problems as a checked file of `field.toml`, or `None` when the field fits.
fn check_field(
    file: &FieldFile,
    name: &str,
    root: &Path,
    maplist: &MapListSource,
    output: &mut Output,
) -> Result<Option<CheckedFile>> {
    let models = &file.models.models;
    let animations = models
        .iter()
        .map(|model| model.animations.len())
        .max()
        .unwrap_or(0);
    output.capacity(
        "field models",
        models.len() as u64,
        assets::models::MAX_MODELS as u64,
        name,
    );
    output.capacity(
        "animations of a field model",
        animations as u64,
        assets::models::MAX_ANIMATIONS as u64,
        name,
    );
    output.capacity(
        "walkmesh triangles",
        file.walkmesh.triangles.len() as u64,
        assets::walkmesh::MAX_TRIANGLES as u64,
        name,
    );
    let size = file.to_decompressed()?.len() as u64;
    // Collection 255 is not reachable through the kernel block lookup, so formations end at 1019.
    let unreachable = file.encounters.encounter_tables.iter().find_map(|table| {
        table
            .normal
            .iter()
            .chain(&table.back_attacks)
            .chain([&table.side_attack, &table.pincer_attack])
            .find(|slot| slot.formation >= REACHABLE_FORMATIONS)
            .map(|slot| slot.formation)
    });
    if let Some(formation) = unreachable {
        let path = root.join("encounters.toml");
        let text = fs::read_to_string(&path).unwrap_or_default();
        return Ok(Some(CheckedFile {
            source: SourceFile::new(path, text),
            diagnostics: vec![Diagnostic::error(
                Code::Range,
                0..0,
                format!(
                    "formation {formation} is in collection 255, which the game cannot load; formations end at {}",
                    REACHABLE_FORMATIONS - 1
                ),
            )],
        }));
    }
    let message = match maplist.fields.iter().position(|field| field == name) {
        None => Some(format!("`fields/maplist.toml` has no field `{name}`")),
        Some(id) => match maplist.sizes.get(id) {
            None => Some(format!(
                "`fields/maplist.toml` has no allocation for `{name}`"
            )),
            Some(allocation) => {
                let limit = u64::from(*allocation) + u64::from(ALLOCATION_MARGIN);
                output.capacity("decompressed field file, bytes", size, limit, name);
                (size > limit).then(|| {
                    format!(
                        "the field file has {size} bytes; its allocation {allocation} plus {ALLOCATION_MARGIN} allows {limit}"
                    )
                })
            }
        },
    };
    Ok(message.map(|message| {
        let path = root.join("field.toml");
        let text = fs::read_to_string(&path).unwrap_or_default();
        CheckedFile {
            source: SourceFile::new(path, text),
            diagnostics: vec![Diagnostic::error(Code::Capacity, 0..0, message)],
        }
    }))
}

/// Returns the names of the field commands, for the reference check.
pub fn command_names() -> Vec<&'static str> {
    let mut names: Vec<&'static str> = commands::SPECS
        .iter()
        .map(|spec| spec.name)
        .chain(kawai::NAMES)
        .chain(["script.replace"])
        // `nop` is a statement of the manual, not a reference command.
        .filter(|name| *name != "nop")
        .collect();
    names.sort_unstable();
    names.dedup();
    names
}

/// Rebuilds the script section and the asset files of every field.
///
/// Each field gives two units: `<field>` for the script section and
/// `<field>/assets` for the field file rebuilt from the asset files and the
/// stock script section.
pub fn rebuild_all(vfs: &VFS) -> Result<Report> {
    let mut report = Report::default();
    let fields = maplist(vfs)?;
    let ids = Names::load(vfs)?;
    let scratch = env::temp_dir().join(format!("test2-field-assets-{}", process::id()));
    let outcome = rebuild_maplist(vfs, &scratch)
        .unwrap_or_else(|error| Outcome::Failed(format!("{error:#}")));
    report
        .units
        .push(("maplist and flevel.siz".to_string(), outcome));
    for name in field_names(vfs)? {
        let outcome = script_section(vfs, &name)
            .and_then(|section| rebuild(&name, &section, &ids))
            .unwrap_or_else(|error| Outcome::Failed(format!("{error:#}")));
        report.units.push((name.clone(), outcome));
        let outcome = rebuild_assets(vfs, &name, &fields, &scratch.join(&name))
            .unwrap_or_else(|error| Outcome::Failed(format!("{error:#}")));
        report.units.push((format!("{name}/assets"), outcome));
    }
    // The scratch folder holds only files that this run wrote.
    let _ = fs::remove_dir_all(&scratch);
    Ok(report)
}

/// Rebuilds `maplist` and `flevel.siz` through `fields/maplist.toml` in `scratch`.
fn rebuild_maplist(vfs: &VFS, scratch: &Path) -> Result<Outcome> {
    let stock_list = vfs.get(VFSPath::from("ff7/data/field/maplist"))?;
    let stock_sizes = vfs.get(VFSPath::from("ff7/data/field/flevel.siz"))?;
    let source = MapListSource {
        fields: maplist(vfs)?,
        sizes: FieldSizes::from_bytes(&stock_sizes)?.sizes,
    };
    let folder = scratch.join("fields");
    fs::create_dir_all(&folder)?;
    fs::write(folder.join("maplist.toml"), render_maplist(&source))?;
    let read = read_maplist(scratch).map_err(|_| anyhow!("`maplist.toml` does not read back"))?;
    let list = MapList {
        fields: read.fields,
    }
    .to_bytes()?;
    let sizes = FieldSizes { sizes: read.sizes }.to_bytes()?;
    Ok(
        match (
            first_difference(&stock_list, &list),
            first_difference(&stock_sizes, &sizes),
        ) {
            (None, None) => Outcome::Identical,
            (Some(offset), _) => Outcome::Failed(format!("maplist differs from byte {offset:#x}")),
            (_, Some(offset)) => {
                Outcome::Failed(format!("flevel.siz differs from byte {offset:#x}"))
            }
        },
    )
}

/// Rebuilds the field file of a field from its asset files in `root` and the stock script section.
///
/// The compressed member must equal the stock member. A stock stream from
/// another LZSS encoder (8 stock fields) passes as normalized when it decodes
/// to the rebuilt bytes.
fn rebuild_assets(vfs: &VFS, name: &str, fields: &[String], root: &Path) -> Result<Outcome> {
    let raw = vfs.get(VFSPath::from(format!("ff7/data/field/{name}").as_str()))?;
    let stock = decompress_lzss(&raw)?;
    let file = FieldFile::from_decompressed(&stock)?;
    let labels: Vec<String> = file
        .models
        .models
        .iter()
        .map(|model| model.name.clone())
        .collect();
    let names = source::model_names(name, &labels, labels.len());
    let files = assets::decompile(&file, name, fields, &names, &Names::default())?;
    write_assets(root, &files)?;
    let encoder = assets::stock_encoder(&raw, &stock)?;
    fs::write(
        root.join("field.toml"),
        assets::render_container(&file, &encoder),
    )?;
    let (rebuilt, encoder) = match assets::compile(root, name, fields, file.script.clone()) {
        Ok(rebuilt) => rebuilt,
        Err(failed) => {
            let message = failed
                .first()
                .map(|file| {
                    let diagnostic = file.diagnostics.first();
                    format!(
                        "{}: {}",
                        file.source.path.display(),
                        diagnostic.map_or("", |diagnostic| diagnostic.message.as_str())
                    )
                })
                .unwrap_or_default();
            return Ok(Outcome::Failed(format!(
                "the asset files do not compile: {message}"
            )));
        }
    };
    let decompressed = rebuilt.to_decompressed()?;
    Ok(match first_difference(&stock, &decompressed) {
        Some(offset) => Outcome::Failed(format!("the field file differs from byte {offset:#x}")),
        None => match first_difference(&raw, &compress_lzss_with(&decompressed, &encoder)?) {
            None => Outcome::Identical,
            Some(_) => Outcome::Normalized(
                "the stock stream comes from another LZSS encoder and decodes to the same bytes"
                    .to_string(),
            ),
        },
    })
}

/// Rebuilds a script section through its source files.
fn rebuild(name: &str, stock: &[u8], ids: &Names) -> Result<Outcome> {
    let (section, layout) = Section::parse(stock)?;
    let files = source::raise_field(&section, name, &[], ids)?;
    let sources = source::sources_of(&files);
    let (compiled, _) = source::compile_field(&sources, &SavedNames::default(), &mut Vec::new())
        .map_err(|checked| {
            let message = checked
                .first()
                .map(|file| {
                    let diagnostic = file.diagnostics.first();
                    let line = diagnostic.map_or(0, |diagnostic| {
                        file.source.line_column(diagnostic.span.start).0
                    });
                    format!(
                        "{}:{line}: {}",
                        file.source.path.display(),
                        diagnostic.map_or("", |diagnostic| diagnostic.message.as_str())
                    )
                })
                .unwrap_or_default();
            anyhow!("the decompiled source does not compile: {message}")
        })?;
    // A text that the writer ends at the music blocks reads other bytes; no script may show it.
    for index in &layout.cut {
        let text = format!("dialog_{index}");
        let shown = files.entities.iter().any(|(_, source)| {
            source
                .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .any(|word| word == text)
        });
        ensure!(
            !shown,
            "text {index} has no terminator and a script shows it"
        );
    }
    let rebuilt = compiled.write()?;
    let Some(offset) = first_difference(stock, &rebuilt) else {
        return Ok(Outcome::Identical);
    };
    let (again, _) = Section::parse(&rebuilt)?;
    let again_files = source::raise_field(&again, name, &[], ids)?;
    if again_files.field != files.field || again_files.tutorial != files.tutorial {
        return Ok(Outcome::Failed(format!(
            "the bytes differ from byte {offset:#x}, and `field.toml` or the tutorial decodes differently"
        )));
    }
    if again_files.entities != files.entities || again_files.texts != files.texts {
        let entity = files
            .entities
            .iter()
            .zip(&again_files.entities)
            .find(|(a, b)| a != b)
            .map_or_else(String::new, |((entity, _), _)| entity.clone());
        return Ok(Outcome::Failed(format!(
            "the bytes differ from byte {offset:#x}, and the source of `{entity}` decodes differently"
        )));
    }
    let mut details = vec![layout.describe()];
    details.retain(|detail| !detail.is_empty());
    details.extend(files.notes.iter().cloned());
    if compiled.code != section.code {
        let stock = raise::decode_all(&section.code)?;
        let rebuilt = raise::decode_all(&compiled.code)?;
        // A long and a short jump form differ only in the `L` suffix.
        let base = |mnemonic: &str| mnemonic.trim_end_matches('L').to_string();
        let mut jumps = false;
        let mut forms = stock.len() != rebuilt.len();
        for (a, b) in stock.iter().zip(&rebuilt) {
            let (a, b) = (a.instruction.mnemonic, b.instruction.mnemonic);
            if a != b {
                match base(a) == base(b) {
                    true => jumps = true,
                    false => forms = true,
                }
            }
        }
        if jumps {
            details.push("jump widths".to_string());
        }
        if forms {
            details.push("instruction forms".to_string());
        }
    }
    Ok(Outcome::Normalized(format!(
        "layout: {} (first difference at byte {offset:#x})",
        details.join("; ")
    )))
}
