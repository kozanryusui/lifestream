//! Writes battle AI into catalog folders and compiles it back.
//!
//! | Path | Content |
//! | --- | --- |
//! | `battle/party-ai/<character>.aiasm` | Party AI groups; `definitions.aiasm` and `en.fftext` belong to all characters |
//! | `battle/formations/formation<M>/` | `ai.aiasm`, `definitions.aiasm`, `en.fftext` of formation `M` |
//! | `battle/enemies/<enemy>/` | `ai.aiasm`, `definitions.aiasm`, `en.fftext` of an enemy definition; no `ai.aiasm` for an enemy without AI |
//! | `battle/collections/collection<N>.toml` | `enemies`: the enemy folders of scene collection `N`, in slot order |
//! | `enemy.toml`, `formation.toml`, `battle/attacks.toml`, `kernel/` | Battle data records of [`crate::asset::battle`] and [`crate::asset::kernel`] |
//! | `definitions.def` | Saved bytes that more than one owner uses |
//!
//! Formation `M` belongs to collection `M / 4`. Enemy definitions that
//! several collections contain with the same enemy ID and the same source
//! share a folder. With `battle/attacks.toml` and the record files of
//! [`crate::asset::battle`], the collections compile to
//! `lang-en/battle/scene.bin`; without them, each arena goes to `battle/ai/`
//! of the output folder as `collection<N>.formation.bin` and
//! `collection<N>.enemy.bin`. With `kernel/`, the party arena goes into
//! `lang-en/kernel/KERNEL.BIN`, next to `kernel2.bin`; without it, to
//! `battle/ai/party.bin`.

use super::raise::Owner;
use super::{
    compile_group, definitions_prefix, definitions_text, owner_scope, raise_unit, render_group,
    split, texts_text, OwnerScope, Unit,
};
use crate::diagnostic::{Code, Diagnostic};
use crate::lang::identifier;
use crate::memory::{self, PendingDefinitions, Placement, SavedDeclaration, SavedNames};
use crate::output::Output;
use crate::project::CheckedFile;
use crate::source::SourceFile;

use crate::asset::battle as battle_data;
use crate::asset::kernel as kernel_data;
use crate::asset::names::Names;

use anyhow::{anyhow, bail, Context, Result};
use lifestream_formats::battle::{AiArenaLayout, AiGroupScripts, AiScriptArena};
use lifestream_formats::kernel::kernel1::raw::KernelFile;
use lifestream_formats::kernel::TextArchive;
use lifestream_formats::scene_file::{CollectionRecord, SceneFile};
use lifestream_formats::{Kernel1, Scene};
use lifestream_vfs::{VFSPath, VFS};
use std::array::from_fn;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use toml_edit::{Array, DocumentMut};

/// Lists the party AI file names by group.
const PARTY_NAMES: [&str; 12] = [
    "cloud",
    "barret",
    "tifa",
    "aerith",
    "red_xiii",
    "yuffie",
    "cait_sith",
    "vincent",
    "cid",
    "young_cloud",
    "sephiroth",
    "chocobo",
];

/// Holds a decompiled owner until the catalog placement of saved memory is known.
struct Pending {
    /// Owner folder.
    folder: PathBuf,
    /// Owner state.
    owner: Owner,
}

/// Decompiles the stock party, formation, and enemy AI into `catalog`.
///
/// Adds the saved memory of each owner to `placement` and returns the
/// `definitions.aiasm` files, which the caller writes once the placement of
/// all languages is known.
pub fn decompile_all(
    vfs: &VFS,
    catalog: &Path,
    placement: &mut Placement,
) -> Result<Vec<PendingDefinitions>> {
    let battle = catalog.join("battle");
    let mut pending = Vec::new();

    let kernel: Kernel1 = vfs.get_parsed(VFSPath::from("ff7/data/lang-en/kernel/kernel.bin"))?;
    let scene_file =
        SceneFile::from_packed(&vfs.get(VFSPath::from("ff7/data/lang-en/battle/scene.bin"))?)?;
    let kernel_file =
        KernelFile::from_packed(&vfs.get(VFSPath::from("ff7/data/lang-en/kernel/kernel.bin"))?)?;
    let texts = TextArchive::from_compressed(
        &vfs.get(VFSPath::from("ff7/data/lang-en/kernel/kernel2.bin"))?,
    )?;
    let names = Names::new(&scene_file, &kernel_file, &texts);
    let (sources, owner) = raise_unit(
        &AiArenaLayout::Party,
        &kernel.character_ai_data,
        "party",
        &names,
    )?;
    let folder = battle.join("party-ai");
    fs::create_dir_all(&folder)?;
    for (group, source) in sources.iter().enumerate() {
        if let (Some(source), Some(name)) = (source, PARTY_NAMES.get(group)) {
            fs::write(folder.join(format!("{name}.aiasm")), source)?;
        }
    }
    placement.add("party", &owner.saved);
    pending.push(Pending { folder, owner });

    let scene: Scene = vfs.get_parsed(VFSPath::from("ff7/data/lang-en/battle/scene.bin"))?;
    // Folder names of the enemy sources written so far, by enemy ID and content.
    let mut written: HashMap<(u16, String), String> = HashMap::new();
    let mut ids_by_base: HashMap<String, u16> = HashMap::new();
    let mut used = BTreeSet::new();
    for (index, collection) in scene.battle_collections.iter().enumerate() {
        let mut formation_bytes = Vec::new();
        for root in collection.formation_script_offsets {
            formation_bytes.extend_from_slice(&root.to_le_bytes());
        }
        formation_bytes.extend_from_slice(&collection.formation_script_data);
        let formations = split(&Unit {
            name: format!("collection{index}.formation"),
            layout: AiArenaLayout::Formation,
            bytes: formation_bytes,
        })?;
        for (group, scripts) in formations.iter().enumerate() {
            let Some(scripts) = scripts else {
                continue;
            };
            let mut owner = Owner::new();
            let source = render_group(scripts, &mut owner, &names)
                .with_context(|| format!("collection {index}, formation group {group}"))?;
            let name = format!("formation{}", index * 4 + group);
            let folder = battle.join("formations").join(&name);
            fs::create_dir_all(&folder)?;
            fs::write(folder.join("ai.aiasm"), source)?;
            placement.add(&format!("formation:{name}"), &owner.saved);
            pending.push(Pending { folder, owner });
        }

        let mut enemy_bytes = Vec::new();
        for root in collection.enemy_script_offsets {
            enemy_bytes.extend_from_slice(&root.to_le_bytes());
        }
        enemy_bytes.extend_from_slice(&collection.enemy_script_data);
        let enemies = split(&Unit {
            name: format!("collection{index}.enemy"),
            layout: AiArenaLayout::Enemy,
            bytes: enemy_bytes,
        })?;
        let mut members = Array::new();
        for (slot, scripts) in enemies.iter().enumerate() {
            let (Some(id), Some(enemy)) = (
                collection.enemy_ids.get(slot),
                collection.enemy_data.get(slot),
            ) else {
                continue;
            };
            if *id == 0xffff {
                if scripts.is_some() {
                    bail!("collection {index}: empty enemy slot {slot} has AI");
                }
                continue;
            }
            let mut owner = Owner::new();
            let source = match scripts {
                Some(scripts) => Some(
                    render_group(scripts, &mut owner, &names)
                        .with_context(|| format!("collection {index}, enemy slot {slot}"))?,
                ),
                None => None,
            };
            let content = format!(
                "{}\n{}\n{}",
                source.as_deref().unwrap_or(""),
                definitions_text(&owner, &Placement::default()),
                texts_text(&owner)
            );
            let key = (*id, content);
            if let Some(name) = written.get(&key) {
                members.push(name.as_str());
                continue;
            }
            let mut base = identifier(&enemy.name.to_utf8());
            if base.is_empty() {
                base = format!("enemy{id}");
            }
            // A name that two enemy IDs share gets the ID, and the same ID
            // with other source gets the collection.
            let first_id = *ids_by_base.entry(base.clone()).or_insert(*id);
            let mut name = match first_id == *id {
                true => base,
                false => format!("{base}_{id}"),
            };
            if used.contains(&name) {
                name = format!("{name}_c{index}");
            }
            used.insert(name.clone());
            written.insert(key, name.clone());
            members.push(name.as_str());
            let folder = battle.join("enemies").join(&name);
            fs::create_dir_all(&folder)?;
            if let Some(source) = source {
                fs::write(folder.join("ai.aiasm"), source)?;
            }
            let record = scene_file
                .collections
                .get(index)
                .and_then(|collection| collection.enemies.get(slot))
                .context("the scene has fewer collections than its AI")?;
            let text = battle_data::enemy::render(*id, record, &names)
                .with_context(|| format!("collection {index}, enemy slot {slot}"))?;
            fs::write(folder.join("enemy.toml"), text)?;
            placement.add(&format!("enemy:{name}"), &owner.saved);
            pending.push(Pending { folder, owner });
        }
        let mut document = DocumentMut::new();
        document.insert("enemies", toml_edit::value(members));
        let collections = battle.join("collections");
        fs::create_dir_all(&collections)?;
        let record = scene_file
            .collections
            .get(index)
            .context("the scene has fewer collections than its AI")?;
        let attacks = battle_data::render_collection_attacks(record, &names)
            .with_context(|| format!("collection {index}"))?;
        fs::write(
            collections.join(format!("collection{index}.toml")),
            document.to_string() + &attacks,
        )?;
        for group in 0..4 {
            let (Some(setup), Some(cameras), Some(slots)) = (
                record.setups.get(group),
                record.cameras.get(group),
                record.formations.get(group),
            ) else {
                continue;
            };
            let text = battle_data::formation::render(setup, cameras, slots, &names)
                .with_context(|| format!("collection {index}, formation {group}"))?;
            let folder = battle
                .join("formations")
                .join(format!("formation{}", index * 4 + group));
            fs::create_dir_all(&folder)?;
            fs::write(folder.join("formation.toml"), text)?;
        }
    }
    let attacks = battle_data::collect_attacks(&scene_file.collections, &kernel_file, &texts)?;
    fs::write(
        battle.join("attacks.toml"),
        battle_data::attack::render(&attacks)?,
    )?;
    kernel_data::decompile(&kernel_file, &texts, &names, catalog)?;
    kernel_data::texts::decompile(&texts, catalog)?;

    let mut definitions = Vec::with_capacity(pending.len());
    for Pending { folder, owner } in pending {
        if !owner.texts.is_empty() {
            fs::write(folder.join("en.fftext"), texts_text(&owner))?;
        }
        definitions.push(PendingDefinitions {
            path: folder.join("definitions.aiasm"),
            prefix: definitions_prefix(&owner),
            uses: owner.saved,
        });
    }
    Ok(definitions)
}

/// Reads a file of an owner folder, or returns `None` when it does not exist.
fn read_optional(path: &Path) -> Result<Option<SourceFile>> {
    match path.is_file() {
        true => {
            let text =
                fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
            Ok(Some(SourceFile::new(path.to_path_buf(), text)))
        }
        false => Ok(None),
    }
}

/// Compiles battle AI state across owners.
struct Compiler<'a> {
    /// Saved names of the catalog.
    catalog: &'a SavedNames,
    /// Files with diagnostics.
    checked: Vec<CheckedFile>,
    /// Saved declarations of all owners, for the overlap check.
    saved: Vec<SavedDeclaration>,
}

impl Compiler<'_> {
    /// Loads the names and texts of an owner folder.
    fn scope(&mut self, folder: &Path) -> Result<OwnerScope> {
        let definitions = read_optional(&folder.join("definitions.aiasm"))?;
        let texts = read_optional(&folder.join("en.fftext"))?;
        let (scope, mut checked) = owner_scope(definitions, texts, self.catalog);
        self.checked.append(&mut checked);
        self.saved
            .extend(scope.names.saved.declarations.values().cloned());
        Ok(scope)
    }

    /// Compiles an AI file, or returns `None` and records its diagnostics.
    fn group(&mut self, path: &Path, scope: &OwnerScope) -> Result<Option<AiGroupScripts>> {
        let text =
            fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        match compile_group(&text, scope, self.catalog) {
            Ok((group, warnings)) => {
                if !warnings.is_empty() {
                    self.checked.push(CheckedFile {
                        source: SourceFile::new(path.to_path_buf(), text),
                        diagnostics: warnings,
                    });
                }
                Ok(Some(group))
            }
            Err(diagnostics) => {
                self.checked.push(CheckedFile {
                    source: SourceFile::new(path.to_path_buf(), text),
                    diagnostics,
                });
                Ok(None)
            }
        }
    }
}

/// Describes the compile result of an arena group.
#[allow(
    clippy::large_enum_variant,
    reason = "each result lives until its group is written"
)]
enum Compiled {
    /// No AI.
    Absent,
    /// A compiled group.
    Group(AiGroupScripts),
    /// A group whose source has errors.
    Failed,
}

/// Compiles the battle AI of `catalog` into `output/battle/ai/`.
///
/// Returns the diagnostics of every file that has any. An arena with an
/// error in one of its groups is not written.
pub fn compile_all(catalog: &Path, output: &mut Output) -> Result<Vec<CheckedFile>> {
    let (saved_catalog, catalog_file) = memory::read_catalog(catalog)?;
    let mut compiler = Compiler {
        catalog: &saved_catalog,
        checked: catalog_file.into_iter().collect(),
        saved: Vec::new(),
    };
    let battle = catalog.join("battle");
    let target = Path::new("battle").join("ai");

    // With `kernel/`, the party arena goes into `KERNEL.BIN`; without it, to `party.bin`.
    let has_kernel = catalog.join("kernel").is_dir();
    let mut party_ai: Option<Vec<u8>> = None;
    let party = battle.join("party-ai");
    if party.is_dir() {
        let scope = compiler.scope(&party)?;
        let mut groups = Vec::new();
        let mut failed = false;
        for name in PARTY_NAMES {
            let path = party.join(format!("{name}.aiasm"));
            match path.is_file() {
                true => match compiler.group(&path, &scope)? {
                    Some(group) => groups.push(Some(group)),
                    None => {
                        failed = true;
                        groups.push(None);
                    }
                },
                false => groups.push(None),
            }
        }
        for entry in fs::read_dir(&party)? {
            let path = entry?.path();
            let stem = path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or("");
            let script = path.extension().and_then(|extension| extension.to_str()) == Some("aiasm");
            if script && stem != "definitions" && !PARTY_NAMES.contains(&stem) {
                let text = fs::read_to_string(&path)?;
                compiler.checked.push(CheckedFile {
                    source: SourceFile::new(path, text),
                    diagnostics: vec![Diagnostic::error(
                        Code::Entry,
                        0..0,
                        format!(
                            "party AI files are named after their character: {}",
                            PARTY_NAMES.join(", ")
                        ),
                    )],
                });
            }
        }
        if !failed {
            let arena = AiScriptArena::write(&groups, &AiArenaLayout::Party)?;
            match has_kernel {
                true => party_ai = Some(arena),
                false => output.write(target.join("party.bin"), arena)?,
            }
        }
    }

    let collections = battle.join("collections");
    let mut numbers = Vec::new();
    if collections.is_dir() {
        for entry in fs::read_dir(&collections)? {
            let path = entry?.path();
            let number = path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .and_then(|stem| stem.strip_prefix("collection"))
                .and_then(|number| number.parse::<usize>().ok());
            if let (Some(number), Some("toml")) = (
                number,
                path.extension().and_then(|extension| extension.to_str()),
            ) {
                numbers.push((number, path));
            }
        }
    }
    numbers.sort();
    // With `battle/attacks.toml`, the collections compile to `scene.bin`; without it, to arena files.
    let attacks = match battle.join("attacks.toml").is_file() {
        true => {
            let path = battle.join("attacks.toml");
            let text = fs::read_to_string(&path)?;
            match battle_data::attack::read(&SourceFile::new(path, text)) {
                Ok(attacks) => Some(attacks),
                Err(file) => {
                    compiler.checked.push(file);
                    None
                }
            }
        }
        false => None,
    };
    let mut records: BTreeMap<usize, CollectionRecord> = BTreeMap::new();
    let mut scene_failed = false;
    let expected: Vec<usize> = numbers.iter().map(|(number, _)| *number).collect();
    if attacks.is_some() && expected != (0..expected.len()).collect::<Vec<_>>() {
        bail!(
            "the collection files are not numbered 0 to {} without gaps",
            expected.len().saturating_sub(1)
        );
    }
    let mut enemies: HashMap<String, Option<AiGroupScripts>> = HashMap::new();
    let mut failed_enemies: BTreeSet<String> = BTreeSet::new();
    for (number, path) in numbers {
        let text = fs::read_to_string(&path)?;
        let names = match collection_enemies(&text) {
            Ok(names) => names,
            Err(diagnostic) => {
                compiler.checked.push(CheckedFile {
                    source: SourceFile::new(path, text),
                    diagnostics: vec![diagnostic],
                });
                continue;
            }
        };
        let mut groups = Vec::new();
        let mut failed = false;
        for name in &names {
            let folder = battle.join("enemies").join(name);
            if !folder.is_dir() {
                compiler.checked.push(CheckedFile {
                    source: SourceFile::new(path.clone(), text.clone()),
                    diagnostics: vec![Diagnostic::error(
                        Code::Name,
                        0..0,
                        format!("enemy `{name}` has no folder {}", folder.display()),
                    )],
                });
                failed = true;
                groups.push(None);
                continue;
            }
            if failed_enemies.contains(name) {
                failed = true;
                groups.push(None);
                continue;
            }
            let compiled = match enemies.get(name) {
                Some(Some(group)) => Compiled::Group(group.clone()),
                Some(None) => Compiled::Absent,
                None => compile_owner(&mut compiler, &folder)?,
            };
            match compiled {
                Compiled::Absent => {
                    enemies.insert(name.clone(), None);
                    groups.push(None);
                }
                Compiled::Group(group) => {
                    enemies.insert(name.clone(), Some(group.clone()));
                    groups.push(Some(group));
                }
                Compiled::Failed => {
                    failed_enemies.insert(name.clone());
                    failed = true;
                    groups.push(None);
                }
            }
        }
        groups.resize_with(3, || None);
        let enemy_failed = failed;
        let enemy_ai = AiScriptArena::write(&groups, &AiArenaLayout::Enemy)?;
        if !failed && attacks.is_none() {
            output.write(
                target.join(format!("collection{number}.enemy.bin")),
                enemy_ai.clone(),
            )?;
        }

        let mut formations = Vec::new();
        let mut failed = false;
        for group in 0..4 {
            let folder = battle
                .join("formations")
                .join(format!("formation{}", number * 4 + group));
            match compile_owner(&mut compiler, &folder)? {
                Compiled::Absent => formations.push(None),
                Compiled::Group(group) => formations.push(Some(group)),
                Compiled::Failed => {
                    failed = true;
                    formations.push(None);
                }
            }
        }
        let formation_ai = AiScriptArena::write(&formations, &AiArenaLayout::Formation)?;
        if !failed && attacks.is_none() {
            output.write(
                target.join(format!("collection{number}.formation.bin")),
                formation_ai.clone(),
            )?;
        }
        if let Some(attacks) = &attacks {
            if failed || enemy_failed {
                scene_failed = true;
                continue;
            }
            let enemy_folders: Vec<PathBuf> = names
                .iter()
                .map(|name| battle.join("enemies").join(name))
                .collect();
            let collection = SourceFile::new(path.clone(), text.clone());
            let parts = battle_data::CollectionParts {
                enemy_folders: &enemy_folders,
                collection: &collection,
                formation_folders: from_fn(|group| {
                    battle
                        .join("formations")
                        .join(format!("formation{}", number * 4 + group))
                }),
                enemy_ai,
                formation_ai,
            };
            match battle_data::collection_record(parts, attacks)? {
                Ok(record) => {
                    records.insert(number, record);
                }
                Err(mut files) => {
                    compiler.checked.append(&mut files);
                    scene_failed = true;
                }
            }
        }
    }
    if let (Some(attacks), false) = (&attacks, scene_failed) {
        let collections: Vec<CollectionRecord> = records.into_values().collect();
        let scene = SceneFile { collections };
        output.write(
            Path::new("lang-en").join("battle").join("scene.bin"),
            scene.to_bytes()?,
        )?;
        if has_kernel {
            let mut files = write_kernel(catalog, attacks, party_ai.as_deref(), &scene, output)?;
            compiler.checked.append(&mut files);
        }
    }

    let mut declarations: Vec<&SavedDeclaration> = saved_catalog.declarations.values().collect();
    declarations.extend(compiler.saved.iter());
    let warnings = memory::check_overlaps(&declarations);
    let mut checked = compiler.checked;
    for (path, warning) in warnings {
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

/// Writes `KERNEL.BIN` and `kernel2.bin` from `catalog/kernel/`, the attacks,
/// the compiled party AI, and the block lookup of the packed scene.
///
/// Returns the files with problems; nothing is written when there are any.
fn write_kernel(
    catalog: &Path,
    attacks: &BTreeMap<u16, battle_data::attack::AttackEntry>,
    party_ai: Option<&[u8]>,
    scene: &SceneFile,
    output: &mut Output,
) -> Result<Vec<CheckedFile>> {
    let Some(party_ai) = party_ai else {
        // The party AI has errors, which the compiler already reports.
        return Ok(Vec::new());
    };
    let texts = match kernel_data::texts::compile(catalog)? {
        Ok(texts) => texts,
        Err(files) => return Ok(files),
    };
    let mut kernel_attacks = Vec::with_capacity(128);
    for id in 0..128u16 {
        match attacks.get(&id) {
            Some(entry) => kernel_attacks.push(entry.record.clone()),
            None => bail!("`battle/attacks.toml` has no attack {id}, which the kernel needs"),
        }
    }
    let inputs = kernel_data::KernelInputs {
        attacks: kernel_attacks,
        party_ai: party_ai
            .try_into()
            .map_err(|_| anyhow!("the party AI arena does not have 2048 bytes"))?,
        scene_lookup: scene.block_lookup()?,
        texts: texts.kernel,
    };
    let kernel = match kernel_data::compile(catalog, inputs) {
        Ok(kernel) => kernel,
        Err(files) => return Ok(files),
    };
    let stream = texts.kernel2.to_decoded()?.len();
    if stream > kernel_data::texts::STAGING_BYTES {
        bail!(
            "the kernel2.bin text needs {stream} bytes; the game loads at most {}",
            kernel_data::texts::STAGING_BYTES
        );
    }
    output.capacity(
        "kernel2.bin text bytes",
        stream as u64,
        kernel_data::texts::STAGING_BYTES as u64,
        "kernel2.bin",
    );
    output.capacity(
        "kernel text entry bytes",
        texts.longest_entry as u64,
        kernel_data::texts::ENTRY_BYTES as u64,
        "kernel/texts",
    );
    let blocks = scene.block_counts()?;
    output.capacity("scene.bin blocks", blocks.len() as u64, 64, "scene.bin");
    let folder = Path::new("lang-en").join("kernel");
    output.write(folder.join("KERNEL.BIN"), kernel.to_bytes()?)?;
    output.write(folder.join("kernel2.bin"), texts.kernel2.to_compressed()?)?;
    Ok(Vec::new())
}

/// Compiles the `ai.aiasm` of an owner folder with its definitions and texts.
fn compile_owner(compiler: &mut Compiler, folder: &Path) -> Result<Compiled> {
    let path = folder.join("ai.aiasm");
    if !path.is_file() {
        return Ok(Compiled::Absent);
    }
    let scope = compiler.scope(folder)?;
    Ok(match compiler.group(&path, &scope)? {
        Some(group) => Compiled::Group(group),
        None => Compiled::Failed,
    })
}

/// Returns the enemy folder names of a collection file, at most 3.
fn collection_enemies(text: &str) -> Result<Vec<String>, Diagnostic> {
    let document = text.parse::<DocumentMut>().map_err(|error| {
        Diagnostic::error(
            Code::Syntax,
            error.span().unwrap_or(0..0),
            error.message().to_string(),
        )
    })?;
    let error = |message: &str| Diagnostic::error(Code::Kind, 0..0, message);
    let Some(array) = document.get("enemies").and_then(|item| item.as_array()) else {
        return Err(error(
            "a collection needs `enemies`, a list of enemy folder names",
        ));
    };
    let names: Option<Vec<String>> = array
        .iter()
        .map(|value| value.as_str().map(str::to_string))
        .collect();
    match names {
        Some(names) if names.len() <= 3 => Ok(names),
        Some(_) => Err(error("a collection has at most 3 enemies")),
        None => Err(error("`enemies` lists folder names as strings")),
    }
}
