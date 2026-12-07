//! Decompiles and compiles the `battle_ai 1` language.
//!
//! The game has three kinds of AI arena; each arena is a rebuild unit:
//!
//! | Unit | Source | Groups | Owner folders |
//! | --- | --- | --- | --- |
//! | `party` | Character AI block of `kernel.bin` | 12 characters | `battle/party-ai/<character>.aiasm` |
//! | `collection<N>.formation` | Scene collection `N` | Formations `4N` to `4N+3` | `battle/formations/formation<M>/ai.aiasm` |
//! | `collection<N>.enemy` | Scene collection `N` | The 3 enemy definitions | `battle/enemies/<enemy>/ai.aiasm` |
//!
//! A group has up to 16 entries, one per kind. Kinds that share a script
//! share an entry block.
//!
//! | Module | Content |
//! | --- | --- |
//! | [`elements`] | Element masks as `element.<name>` expressions |
//! | [`names`] | Memory names |
//! | [`notes`] | Comments that name IDs |
//! | [`raise`] | Decompiler |
//! | [`lower`] | Compiler |
//! | [`project`] | Catalog folders: decompile and compile all owners |

mod elements;
mod lower;
pub mod names;
mod notes;
mod project;
mod raise;

use crate::asset::kernel as kernel_data;
use crate::asset::names::Names as IdNames;
use crate::diagnostic::{Code, Diagnostic, Severity};
use crate::lang::text::encode_battle;
use crate::lang::{entry_names, statement};
use crate::memory::{Placement, SavedNames};
use crate::output::Output;
use crate::print::{noted, Writer};
use crate::project::CheckedFile;
use crate::rebuild::{first_difference, Outcome, Report};
use crate::source::SourceFile;
use crate::structure::{self, Printer};
use crate::syntax::{self, declaration, expr};
use lower::Scope;
use names::Names;
pub use project::{compile_all, decompile_all};
use raise::Owner;

use anyhow::{anyhow, bail, Context, Result};
use lifestream_formats::battle::{AiArenaLayout, AiGroupScripts, AiScriptArena, AiScriptEntry};
use lifestream_formats::kernel::kernel1::raw::KernelFile;
use lifestream_formats::kernel::TextArchive;
use lifestream_formats::scene_file::decompressed_collections;
use lifestream_formats::{Kernel1, Scene};
use lifestream_vfs::{VFSPath, VFS};
use lifestream_vm_battle::decode_instruction;
use std::collections::HashMap;
use std::{env, fs, process};

/// Holds the keywords of battle AI that the shared control flow uses.
const DIALECT: structure::Dialect = structure::Dialect { end: "end" };

/// Lists the entry names of kinds 0 to 7; kinds 8 to 15 are `kind8` to `kind15`.
const KIND_NAMES: [&str; 8] = [
    "setup",
    "turn",
    "reaction",
    "death",
    "reaction_flag_clear",
    "reaction_flag_set",
    "battle_end",
    "before_action",
];

/// Lists the source names of battle commands 0x00 to 0x25; empty entries have no name.
const COMMAND_NAMES: [&str; 0x26] = [
    "",
    "attack",
    "magic",
    "summon",
    "item",
    "steal",
    "sense",
    "coin",
    "throw",
    "morph",
    "deathblow",
    "manipulate",
    "mime",
    "enemy_skill",
    "",
    "",
    "",
    "mug",
    "change",
    "defend",
    "limit",
    "w_magic",
    "w_summon",
    "w_item",
    "slash_all",
    "double_cut",
    "flash",
    "quadra_cut",
    "",
    "",
    "",
    "",
    "enemy_attack",
    "",
    "",
    "",
    "",
    "death_action",
];

/// Battle command that resolves an attack ID; the default of `action.queue`.
const COMMAND_ENEMY_ATTACK: u32 = 0x20;

/// Battle command that runs an AI entry of kind 8 to 15 when the queue reaches it.
const COMMAND_RUN_ENTRY: u32 = 0x22;

/// Battle command that holds the queue until the battle message has closed.
const COMMAND_WAIT_MESSAGE: u32 = 0x24;

/// Returns the entry name of a kind, 0 to 15.
fn kind_name(kind: usize) -> String {
    KIND_NAMES
        .get(kind)
        .map_or_else(|| format!("kind{kind}"), |name| name.to_string())
}

/// Returns the source of a group: its entries in layout order.
///
/// Kinds that share a script share an entry block.
/// `ids` names the IDs in comments.
fn render_group(group: &AiGroupScripts, owner: &mut Owner, ids: &IdNames) -> Result<String> {
    let mut writer = Writer::default();
    writer.line(".language battle_ai 1");
    for (index, script) in group.scripts.iter().enumerate() {
        let names: Vec<String> = group
            .kinds
            .iter()
            .enumerate()
            .filter(|(_, kind)| **kind == Some(index))
            .map(|(kind, _)| kind_name(kind))
            .collect();
        let nodes =
            raise::raise(script, owner).with_context(|| format!("entry {}", names.join(", ")))?;
        writer.blank();
        writer.open(&format!("entry {}", names.join(", ")));
        structure::print_body(
            &mut writer,
            &DIALECT,
            &nodes,
            &Printer {
                statement: &|line| {
                    noted(&statement::print(line), &notes::statement_note(line, ids))
                },
                condition: &expr::print,
                condition_note: &|condition| notes::condition_note(condition, ids),
            },
        );
        writer.close();
    }
    Ok(writer.finish())
}

/// Holds the stock bytes of an AI arena.
struct Unit {
    /// Unit name in reports, such as `collection12.enemy`.
    name: String,
    /// Arena role.
    layout: AiArenaLayout,
    /// Arena bytes, root table included.
    bytes: Vec<u8>,
}

/// Returns the stock AI arenas: the party arena, then the formation and enemy arena of each collection.
fn units(vfs: &VFS) -> Result<Vec<Unit>> {
    let kernel: Kernel1 = vfs.get_parsed(VFSPath::from("ff7/data/lang-en/kernel/kernel.bin"))?;
    let mut units = vec![Unit {
        name: "party".to_string(),
        layout: AiArenaLayout::Party,
        bytes: kernel.character_ai_data.to_vec(),
    }];
    let scene: Scene = vfs.get_parsed(VFSPath::from("ff7/data/lang-en/battle/scene.bin"))?;
    for (index, collection) in scene.battle_collections.iter().enumerate() {
        let mut formation = Vec::with_capacity(AiArenaLayout::Formation.size());
        for root in collection.formation_script_offsets {
            formation.extend_from_slice(&root.to_le_bytes());
        }
        formation.extend_from_slice(&collection.formation_script_data);
        units.push(Unit {
            name: format!("collection{index}.formation"),
            layout: AiArenaLayout::Formation,
            bytes: formation,
        });
        let mut enemy = Vec::with_capacity(AiArenaLayout::Enemy.size());
        for root in collection.enemy_script_offsets {
            enemy.extend_from_slice(&root.to_le_bytes());
        }
        enemy.extend_from_slice(&collection.enemy_script_data);
        units.push(Unit {
            name: format!("collection{index}.enemy"),
            layout: AiArenaLayout::Enemy,
            bytes: enemy,
        });
    }
    Ok(units)
}

/// Returns the groups of a stock arena with the bytes of each script.
///
/// A script ends where the next script of its group starts. The last script
/// of a group ends at the next group table, or at the end of the arena,
/// without the `0xff` bytes that pad it. Fails for a group whose scripts are
/// not in kind order after its table, the layout that every stock arena has.
fn split(unit: &Unit) -> Result<Vec<Option<AiGroupScripts>>> {
    let arena = AiScriptArena::from_bytes(&unit.bytes, &unit.layout)?;
    let tables: Vec<usize> = arena.groups.iter().flatten().map(|g| g.offset).collect();
    let mut groups = Vec::with_capacity(arena.groups.len());
    for (index, group) in arena.groups.iter().enumerate() {
        let Some(group) = group else {
            groups.push(None);
            continue;
        };
        let bound = tables
            .iter()
            .copied()
            .filter(|table| *table > group.offset)
            .min()
            .unwrap_or(arena.bytes.len());
        let mut starts: Vec<usize> = Vec::new();
        let mut kinds = [None; 16];
        for (kind, entry) in group.entries.iter().enumerate() {
            let AiScriptEntry::Entry { offset } = entry else {
                continue;
            };
            let script = match starts.iter().position(|start| start == offset) {
                Some(script) => script,
                None => {
                    if starts.last().is_some_and(|last| last > offset) {
                        bail!("group {index}: the scripts are not in kind order");
                    }
                    starts.push(*offset);
                    starts.len() - 1
                }
            };
            if let Some(slot) = kinds.get_mut(kind) {
                *slot = Some(script);
            }
        }
        if starts
            .first()
            .is_some_and(|first| *first != group.offset + 32)
        {
            bail!("group {index}: the first script does not follow the kind table");
        }
        let mut scripts = Vec::with_capacity(starts.len());
        for (position, start) in starts.iter().enumerate() {
            let end = match starts.get(position + 1) {
                Some(next) => *next,
                None => script_end(&arena.bytes, *start, bound)
                    .with_context(|| format!("group {index}, script at {start:#x}"))?,
            };
            let bytes = arena.bytes.get(*start..end).with_context(|| {
                format!("group {index}: script at {start:#x} exceeds the arena")
            })?;
            scripts.push(bytes.to_vec());
        }
        groups.push(Some(AiGroupScripts { scripts, kinds }));
    }
    Ok(groups)
}

/// Returns the end of the last script of a group that starts at `start` and must end by `bound`.
///
/// Decodes instructions until `bound`, or until an instruction start holds
/// `0xff` and only `0xff` bytes follow up to `bound`.
fn script_end(bytes: &[u8], start: usize, bound: usize) -> Result<usize> {
    let script = bytes
        .get(start..bound)
        .context("script outside the arena")?;
    let mut pc = 0;
    while pc < script.len() {
        if script
            .get(pc..)
            .is_some_and(|rest| rest.iter().all(|byte| *byte == 0xff))
        {
            break;
        }
        pc = decode_instruction(script, pc)?.next;
    }
    match pc <= script.len() {
        true => Ok(start + pc),
        false => bail!("the last instruction exceeds the group"),
    }
}

/// Holds the names and texts of an owner.
struct OwnerScope {
    /// Memory names: built-in names and the owner's declarations.
    names: Names,
    /// Encoded texts by name, without the `0xff` terminator.
    texts: HashMap<String, Vec<u8>>,
}

/// Returns the names and texts of an owner from its `definitions.aiasm` and `en.fftext`.
///
/// Either file can be absent. Returns the files that have diagnostics.
fn owner_scope(
    definitions: Option<SourceFile>,
    texts: Option<SourceFile>,
    catalog: &SavedNames,
) -> (OwnerScope, Vec<CheckedFile>) {
    let mut scope = OwnerScope {
        names: Names::builtin(),
        texts: HashMap::new(),
    };
    let mut checked = Vec::new();
    if let Some(source) = definitions {
        let (file, mut diagnostics) = syntax::parse(&source.text);
        if diagnostics.is_empty() {
            check_header(&file, &mut diagnostics);
            for node in &file.nodes {
                let syntax::Node::Declaration(line) = node else {
                    diagnostics.push(Diagnostic::error(
                        Code::Syntax,
                        node.span(),
                        "`definitions.aiasm` contains declarations only",
                    ));
                    continue;
                };
                if let Err(diagnostic) =
                    declaration::parse(&file, &source.text, line).and_then(|declaration| {
                        scope.names.declare(&declaration, &source.path, catalog)
                    })
                {
                    diagnostics.push(diagnostic);
                }
            }
        }
        if !diagnostics.is_empty() {
            checked.push(CheckedFile {
                source,
                diagnostics,
            });
        }
    }
    if let Some(source) = texts {
        let (file, mut diagnostics) = syntax::text::parse(&source.text);
        if file.domain.as_deref() != Some("battle") && diagnostics.is_empty() {
            diagnostics.push(Diagnostic::error(
                Code::Header,
                0..0,
                "battle AI texts use the `battle` domain",
            ));
        }
        for block in &file.blocks {
            match encode_battle(&source.text, &block.body) {
                Ok(bytes) => {
                    if scope.texts.insert(block.name.clone(), bytes).is_some() {
                        diagnostics.push(Diagnostic::error(
                            Code::Name,
                            block.name_span.clone(),
                            format!("text `{}` is defined twice", block.name),
                        ));
                    }
                }
                Err(mut found) => diagnostics.append(&mut found),
            }
        }
        if !diagnostics.is_empty() {
            checked.push(CheckedFile {
                source,
                diagnostics,
            });
        }
    }
    (scope, checked)
}

/// Reports a header that does not name `battle_ai`.
fn check_header(file: &syntax::SyntaxFile, diagnostics: &mut Vec<Diagnostic>) {
    if let Some(header) = &file.header {
        if header.language != "battle_ai" {
            diagnostics.push(Diagnostic::error(
                Code::Header,
                header.span.clone(),
                "battle AI files use the `battle_ai` language",
            ));
        }
    }
}

/// Compiles the source of a group: its entry blocks in layout order.
///
/// Returns the scripts with the warnings, or all diagnostics when one of them is an error.
fn compile_group(
    source: &str,
    scope: &OwnerScope,
    catalog: &SavedNames,
) -> Result<(AiGroupScripts, Vec<Diagnostic>), Vec<Diagnostic>> {
    let (file, mut diagnostics) = syntax::parse(source);
    if !diagnostics.is_empty() {
        return Err(diagnostics);
    }
    check_header(&file, &mut diagnostics);
    // Read every entry header first, so that `action.queue_entry` can name
    // an entry that a later block defines.
    let mut headers = Vec::new();
    let mut entries = HashMap::new();
    let mut defined = [false; 16];
    for node in &file.nodes {
        let syntax::Node::Block { head, .. } = node else {
            diagnostics.push(Diagnostic::error(
                Code::Entry,
                node.span(),
                "expected an `entry` block",
            ));
            headers.push(None);
            continue;
        };
        let words = structure::tokens(&file, source, head);
        let texts: Vec<&str> = words.iter().map(|(word, _)| *word).collect();
        let names = match texts.as_slice() {
            ["entry", .., "{"] => words
                .get(1..words.len().saturating_sub(1))
                .filter(|names| !names.is_empty())
                .and_then(entry_names),
            _ => None,
        };
        let Some(names) = names else {
            diagnostics.push(Diagnostic::error(
                Code::Entry,
                head.span.clone(),
                "expected `entry name {` or `entry name, name[N] {`",
            ));
            headers.push(None);
            continue;
        };
        let mut entry_kinds = Vec::new();
        for name in names {
            let kind = match name.number {
                Some(number) => u32::try_from(number).ok().filter(|kind| *kind < 16),
                None => lower::entry_kind(name.name),
            };
            let Some(kind) = kind else {
                diagnostics.push(Diagnostic::error(
                    Code::Entry,
                    name.span,
                    format!(
                        "unknown entry `{}`; the entries are {}, `kind8` to `kind15`, and \
                         `name[N]` with N from 0 to 15",
                        name.name,
                        KIND_NAMES.map(|name| format!("`{name}`")).join(", ")
                    ),
                ));
                continue;
            };
            match defined.get_mut(kind as usize) {
                Some(true) => diagnostics.push(Diagnostic::error(
                    Code::EntryName,
                    name.span,
                    format!("entry `{}` is defined twice", name.name),
                )),
                Some(slot) => {
                    *slot = true;
                    entry_kinds.push(kind as usize);
                }
                None => {}
            }
            if name.number.is_some() {
                entries.insert(name.name.to_string(), kind);
            }
        }
        headers.push(Some(entry_kinds));
    }
    let lowering = Scope {
        names: &scope.names,
        catalog,
        texts: &scope.texts,
        entries: &entries,
    };
    let mut scripts = Vec::new();
    let mut kinds = [None; 16];
    for (node, header) in file.nodes.iter().zip(headers) {
        let (syntax::Node::Block { body, .. }, Some(entry_kinds)) = (node, header) else {
            continue;
        };
        let nodes = structure::parse_body(
            &file,
            source,
            &DIALECT,
            body,
            &mut |words, span| statement::parse(words, span),
            &expr::parse,
            &mut diagnostics,
        );
        match lower::lower(&nodes, &lowering) {
            Ok((bytes, mut warnings)) => {
                diagnostics.append(&mut warnings);
                for kind in entry_kinds {
                    if let Some(slot) = kinds.get_mut(kind) {
                        *slot = Some(scripts.len());
                    }
                }
                scripts.push(bytes);
            }
            Err(mut found) => diagnostics.append(&mut found),
        }
    }
    if diagnostics
        .iter()
        .any(|diagnostic| diagnostic.severity == Severity::Error)
    {
        return Err(diagnostics);
    }
    Ok((AiGroupScripts { scripts, kinds }, diagnostics))
}

/// Returns the text of an owner's `definitions.aiasm` without saved memory: the header and the generated declarations.
fn definitions_prefix(owner: &Owner) -> String {
    let mut out = String::from(".language battle_ai 1\n");
    if !owner.declarations.is_empty() {
        out.push('\n');
        for line in owner.declarations.values() {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// Returns the text of an owner's `definitions.aiasm`: generated declarations and saved memory.
///
/// `placement` decides which saved memory the catalog declares.
fn definitions_text(owner: &Owner, placement: &Placement) -> String {
    let mut out = definitions_prefix(owner);
    let saved = placement.owner_declarations(&owner.saved);
    if !saved.is_empty() {
        out.push('\n');
        out.push_str(&saved);
    }
    out
}

/// Returns the text of an owner's `en.fftext`; text `N` is `textN`.
fn texts_text(owner: &Owner) -> String {
    let mut out = String::from(".language text battle 1\n");
    for (index, body) in owner.texts.iter().enumerate() {
        out.push_str(&format!("\ntext text{index} {{\n{body}\n}}\n"));
    }
    out
}

/// Returns the names of the battle AI commands, for the reference check.
pub fn command_names() -> Vec<&'static str> {
    lower::COMMANDS.iter().map(|(name, _)| *name).collect()
}

/// Rebuilds the stock AI arenas and compares them with the stock bytes.
pub fn rebuild_all(vfs: &VFS) -> Result<Report> {
    let mut report = Report::default();
    let ids = IdNames::load(vfs)?;
    for unit in units(vfs)? {
        let outcome =
            rebuild(&unit, &ids).unwrap_or_else(|error| Outcome::Failed(format!("{error:#}")));
        report.units.push((unit.name, outcome));
    }
    let outcome = rebuild_kernel(vfs).unwrap_or_else(|error| Outcome::Failed(format!("{error:#}")));
    report
        .units
        .push(("KERNEL.BIN gameplay sections".to_string(), outcome));
    let outcome = rebuild_texts(vfs).unwrap_or_else(|error| Outcome::Failed(format!("{error:#}")));
    report
        .units
        .push(("kernel2.bin text tables".to_string(), outcome));
    match rebuild_files(vfs) {
        Ok(units) => report.units.extend(units),
        Err(error) => report.units.push((
            "battle data files".to_string(),
            Outcome::Failed(format!("{error:#}")),
        )),
    }
    Ok(report)
}

/// Decompiles the battle AI and data into a scratch catalog, compiles it, and
/// compares `scene.bin`, `KERNEL.BIN`, and `kernel2.bin` with the stock files.
///
/// Collections and sections compare decompressed; `kernel2.bin` compares
/// compressed, because the LZSS encoder reproduces its stream. The `KERNEL.BIN`
/// block lookup follows the canonical scene packing, and its text sections
/// hold the `kernel2.bin` text; both are documented normalizations.
fn rebuild_files(vfs: &VFS) -> Result<Vec<(String, Outcome)>> {
    let scratch = env::temp_dir().join(format!("test2-battle-{}", process::id()));
    let catalog = scratch.join("catalog");
    let built = scratch.join("build");
    let mut placement = Placement::default();
    let definitions = project::decompile_all(vfs, &catalog, &mut placement)?;
    for file in &definitions {
        file.write(&placement)?;
    }
    fs::write(catalog.join("definitions.def"), placement.render_catalog())?;
    let mut output = Output::new(Some(&built));
    let checked = project::compile_all(&catalog, &mut output)?;
    let errors = checked
        .iter()
        .flat_map(|file| &file.diagnostics)
        .any(|diagnostic| diagnostic.severity == Severity::Error);
    let read = |path: &str| fs::read(built.join(path));
    let files = (
        read("lang-en/battle/scene.bin"),
        read("lang-en/kernel/KERNEL.BIN"),
        read("lang-en/kernel/kernel2.bin"),
    );
    // The scratch folder holds only files that this run wrote.
    let _ = fs::remove_dir_all(&scratch);
    if errors {
        bail!("the decompiled battle catalog has errors");
    }
    let (Ok(scene), Ok(kernel), Ok(texts)) = files else {
        bail!("the compilation did not write all three battle files");
    };
    let stock = |path: &str| vfs.get(VFSPath::from(path));
    let mut units = Vec::new();
    let stock_scene = decompressed_collections(&stock("ff7/data/lang-en/battle/scene.bin")?)?;
    units.push((
        "scene.bin".to_string(),
        match decompressed_collections(&scene)? == stock_scene {
            true => Outcome::Identical,
            false => Outcome::Failed("a collection differs".to_string()),
        },
    ));
    let stock_kernel = KernelFile::from_packed(&stock("ff7/data/lang-en/kernel/kernel.bin")?)?;
    let mut rebuilt = KernelFile::from_packed(&kernel)?;
    let lookup_differs = rebuilt.characters.scene_lookup != stock_kernel.characters.scene_lookup;
    rebuilt.characters.scene_lookup = stock_kernel.characters.scene_lookup;
    let gameplay = stock_kernel
        .section_payloads()?
        .iter()
        .zip(rebuilt.section_payloads()?)
        .take(9)
        .position(|(stock, rebuilt)| *stock != rebuilt);
    units.push((
        "KERNEL.BIN".to_string(),
        match gameplay {
            Some(index) => Outcome::Failed(format!("section {index} differs")),
            None => Outcome::Normalized(format!(
                "text sections hold the kernel2.bin text{}",
                if lookup_differs {
                    "; the scene block lookup follows the canonical packing"
                } else {
                    ""
                }
            )),
        },
    ));
    let stock_bytes = stock("ff7/data/lang-en/kernel/kernel2.bin")?;
    let stock_texts = TextArchive::from_compressed(&stock_bytes)?;
    units.push((
        "kernel2.bin".to_string(),
        match (
            TextArchive::from_compressed(&texts)?.tables == stock_texts.tables,
            first_difference(&stock_bytes, &texts),
        ) {
            (false, _) => Outcome::Failed("a text table differs".to_string()),
            (true, None) => Outcome::Identical,
            (true, Some(offset)) => Outcome::Failed(format!(
                "the compressed stream differs from byte {offset:#x}"
            )),
        },
    ));
    Ok(units)
}

/// Rebuilds the text tables of `kernel2.bin` through the kernel text files.
fn rebuild_texts(vfs: &VFS) -> Result<Outcome> {
    let stock = TextArchive::from_compressed(
        &vfs.get(VFSPath::from("ff7/data/lang-en/kernel/kernel2.bin"))?,
    )?;
    let scratch = env::temp_dir().join(format!("test2-kernel-texts-{}", process::id()));
    kernel_data::texts::decompile(&stock, &scratch)?;
    let compiled = kernel_data::texts::compile(&scratch);
    // The scratch folder holds only files that this run wrote.
    let _ = fs::remove_dir_all(&scratch);
    let compiled = match compiled? {
        Ok(compiled) => compiled,
        Err(files) => {
            let message = files
                .first()
                .and_then(|file| {
                    file.diagnostics
                        .first()
                        .map(|d| format!("{}: {}", file.source.path.display(), d.message))
                })
                .unwrap_or_default();
            return Ok(Outcome::Failed(format!(
                "the text files do not compile: {message}"
            )));
        }
    };
    for (index, (stock, rebuilt)) in stock
        .tables
        .iter()
        .zip(&compiled.kernel2.tables)
        .enumerate()
    {
        if let Some(offset) = first_difference(stock, rebuilt) {
            return Ok(Outcome::Failed(format!(
                "table {index} differs from byte {offset:#x}"
            )));
        }
    }
    Ok(Outcome::Identical)
}

/// Rebuilds the gameplay sections of `KERNEL.BIN` through the kernel record files.
///
/// The attacks, party AI, scene lookup, and texts come from the stock file,
/// so that the unit covers only the record files.
fn rebuild_kernel(vfs: &VFS) -> Result<Outcome> {
    let stock =
        KernelFile::from_packed(&vfs.get(VFSPath::from("ff7/data/lang-en/kernel/kernel.bin"))?)?;
    let texts = TextArchive::from_compressed(
        &vfs.get(VFSPath::from("ff7/data/lang-en/kernel/kernel2.bin"))?,
    )?;
    let scratch = env::temp_dir().join(format!("test2-kernel-{}", process::id()));
    kernel_data::decompile(&stock, &texts, &IdNames::default(), &scratch)?;
    let inputs = kernel_data::KernelInputs {
        attacks: stock.attacks.clone(),
        party_ai: stock.characters.party_ai,
        scene_lookup: stock.characters.scene_lookup,
        texts: stock.texts.clone(),
    };
    let compiled = kernel_data::compile(&scratch, inputs);
    // The scratch folder holds only files that this run wrote.
    let _ = fs::remove_dir_all(&scratch);
    let compiled = match compiled {
        Ok(compiled) => compiled,
        Err(files) => {
            let message = files
                .first()
                .and_then(|file| {
                    file.diagnostics
                        .first()
                        .map(|d| format!("{}: {}", file.source.path.display(), d.message))
                })
                .unwrap_or_default();
            return Ok(Outcome::Failed(format!(
                "the kernel files do not compile: {message}"
            )));
        }
    };
    for (index, (stock, rebuilt)) in stock
        .section_payloads()?
        .iter()
        .zip(compiled.section_payloads()?)
        .enumerate()
    {
        if let Some(offset) = first_difference(stock, &rebuilt) {
            return Ok(Outcome::Failed(format!(
                "section {index} differs from byte {offset:#x}"
            )));
        }
    }
    Ok(Outcome::Identical)
}

/// Returns the sources of the groups of a stock arena and the owner state they share.
fn raise_unit(
    layout: &AiArenaLayout,
    bytes: &[u8],
    name: &str,
    ids: &IdNames,
) -> Result<(Vec<Option<String>>, Owner)> {
    let unit = Unit {
        name: name.to_string(),
        layout: *layout,
        bytes: bytes.to_vec(),
    };
    let mut owner = Owner::new();
    let mut sources = Vec::new();
    for (index, group) in split(&unit)?.iter().enumerate() {
        sources.push(match group {
            Some(group) => Some(
                render_group(group, &mut owner, ids).with_context(|| format!("group {index}"))?,
            ),
            None => None,
        });
    }
    Ok((sources, owner))
}

/// Rebuilds an arena from its stock bytes.
///
/// All groups of the arena share one owner, with every saved byte declared
/// in the owner.
fn rebuild(unit: &Unit, ids: &IdNames) -> Result<Outcome> {
    let (sources, owner) = raise_unit(&unit.layout, &unit.bytes, &unit.name, ids)?;
    let catalog = SavedNames::default();
    let definitions = SourceFile::new(
        "definitions.aiasm".into(),
        definitions_text(&owner, &Placement::default()),
    );
    let texts = SourceFile::new("en.fftext".into(), texts_text(&owner));
    let (scope, checked) = owner_scope(Some(definitions), Some(texts), &catalog);
    if let Some(file) = checked.first() {
        bail!(
            "the decompiled {} does not compile: {}",
            file.source.path.display(),
            first_message(&file.source, &file.diagnostics)
        );
    }
    let mut groups = Vec::with_capacity(sources.len());
    for (index, source) in sources.iter().enumerate() {
        let Some(source) = source else {
            groups.push(None);
            continue;
        };
        let (group, _) = compile_group(source, &scope, &catalog).map_err(|found| {
            let file = SourceFile::new("ai.aiasm".into(), source.clone());
            anyhow!(
                "group {index}: the decompiled source does not compile: {}",
                first_message(&file, &found)
            )
        })?;
        groups.push(Some(group));
    }
    let rebuilt = AiScriptArena::write(&groups, &unit.layout)?;
    let Some(offset) = first_difference(&unit.bytes, &rebuilt) else {
        return Ok(Outcome::Identical);
    };
    let (again, _) = raise_unit(&unit.layout, &rebuilt, &unit.name, ids)?;
    Ok(match again == sources {
        true => Outcome::Normalized(format!(
            "the bytes differ from byte {offset:#x}; every group decodes to the same source"
        )),
        false => Outcome::Failed(format!(
            "the bytes differ from byte {offset:#x}, and the groups decode differently"
        )),
    })
}

/// Returns the line and message of the first error of a file.
fn first_message(file: &SourceFile, diagnostics: &[Diagnostic]) -> String {
    diagnostics
        .iter()
        .find(|diagnostic| diagnostic.severity == Severity::Error)
        .map_or_else(String::new, |diagnostic| {
            let (line, _) = file.line_column(diagnostic.span.start);
            format!("line {line}: {}", diagnostic.message)
        })
}
