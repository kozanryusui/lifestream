//! Decompiles and compiles the `world 1` language and the world messages.
//!
//! | Unit | Source | Catalog |
//! | --- | --- | --- |
//! | `wm0.ev`, `wm2.ev`, `wm3.ev` | The event programs `surface`, `underwater`, `glacier` | `world/<program>/events/*.wmasm`, `definitions.wmasm` |
//! | `mes` | The messages of all programs | `world/en.fftext` |
//!
//! An event file has 256 directory records (the sentinel, the events
//! sorted by key, then unused records) and 13,824 code words: `return` at
//! word 0, the blocks, a `return` after the last block, and zero words.
//! The compiler places the blocks in file order (`system`, the models by
//! number, `meshes`); stock files have another order, which has no effect.
//!
//! | Module | Content |
//! | --- | --- |
//! | [`names`] | Commands, system values, models, events, memory |
//! | [`raise`] | Decompiler |
//! | [`lower`] | Compiler |
//! | [`check`] | Turn rules of event bodies |
//! | [`notes`] | Comments that name IDs |

mod check;
mod lower;
mod names;
mod notes;
mod raise;

use crate::diagnostic::{Code, Diagnostic, Severity};
use crate::lang::statement;
use crate::lang::text::{decode_field, encode_field, FieldDomain};
use crate::memory::{self, PendingDefinitions, Placement, SavedDeclaration, SavedNames};
use crate::output::Output;
use crate::print::{noted, Writer};
use crate::project::CheckedFile;
use crate::rebuild::{first_difference, Outcome, Report};
use crate::source::{SourceFile, Span};
use crate::structure::{self, Dialect, Printer};
use crate::syntax::{self, declaration, expr};
use lower::Scope;
use names::{event_name, model_name, model_number, Names};
use notes::WorldIds;
use raise::Owner;

use anyhow::{anyhow, bail, Context, Result};
use lifestream_formats::world::events::key::WorldEventKey;
use lifestream_formats::world::events::{WorldEventRecord, WorldEvents};
use lifestream_formats::world::messages::WorldMessages;
use lifestream_formats::Parsable;
use lifestream_vfs::{VFSPath, VFS};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::Cursor;
use std::num::NonZeroU16;
use std::path::{Path, PathBuf};

/// Holds the keywords of world scripts that the shared control flow uses.
const DIALECT: Dialect = Dialect { end: "return" };

/// Lists the world programs: event file number and folder name.
pub(crate) const PROGRAMS: [(u8, &str); 3] = [(0, "surface"), (2, "underwater"), (3, "glacier")];

/// Number of code words of an event file.
const CODE_WORDS: usize = 13_824;

/// Identifies the file of an event block.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum FileKey {
    /// `events/system.wmasm`.
    System,
    /// `events/models/<model>.wmasm`.
    Model(u8),
    /// `events/meshes.wmasm`.
    Meshes,
}

impl FileKey {
    /// Returns the path of the file below the program folder.
    fn path(&self) -> PathBuf {
        match self {
            Self::System => PathBuf::from("events/system.wmasm"),
            Self::Meshes => PathBuf::from("events/meshes.wmasm"),
            Self::Model(number) => {
                let name =
                    model_name(u16::from(*number)).unwrap_or_else(|| format!("model{number}"));
                PathBuf::from(format!("events/models/{name}.wmasm"))
            }
        }
    }
}

/// Holds the decompiled source of a world program.
struct RaisedProgram {
    /// Source of each event file.
    files: BTreeMap<FileKey, String>,
    /// Generated declarations and saved memory.
    owner: Owner,
}

/// Returns the raw bytes of each message of `mes`, each with its `0xff` terminator.
fn message_bytes(bytes: &[u8]) -> Result<Vec<Vec<u8>>> {
    let count = usize::from(u16::from_le_bytes([
        *bytes.first().context("empty mes")?,
        *bytes.get(1).context("empty mes")?,
    ]));
    let mut messages = Vec::with_capacity(count);
    for index in 0..count {
        let at = 2 + index * 2;
        let offset = usize::from(u16::from_le_bytes([
            *bytes.get(at).context("mes offset table")?,
            *bytes.get(at + 1).context("mes offset table")?,
        ]));
        let mut end = offset;
        loop {
            let byte = *bytes
                .get(end)
                .with_context(|| format!("message {index} has no terminator"))?;
            end += match byte {
                0xff => break,
                0xfa..=0xfd => 2,
                0xfe => match bytes.get(end + 1) {
                    Some(0xdd) => 4,
                    Some(0xe2) => 6,
                    _ => 2,
                },
                _ => 1,
            };
        }
        messages.push(
            bytes
                .get(offset..=end)
                .with_context(|| format!("message {index} exceeds mes"))?
                .to_vec(),
        );
    }
    Ok(messages)
}

/// Returns the text of `world/en.fftext` for the raw messages; message `N` is `messageN`.
fn texts_text(messages: &[Vec<u8>]) -> Result<String> {
    let mut out = String::from(".language text world 1\n");
    for (index, message) in messages.iter().enumerate() {
        let text = message.split_last().map_or(&[][..], |(_, text)| text);
        let body = decode_field(text, &FieldDomain::World)
            .with_context(|| format!("L017: message {index} has bytes without a source form"))?;
        out.push_str(&format!("\ntext message{index} {{\n{body}\n}}\n"));
    }
    Ok(out)
}

/// Returns the encoded messages of `world/en.fftext` in file order and the index of each name.
///
/// Returns the diagnostics of the file when it has errors.
fn read_texts(
    source: &SourceFile,
) -> Result<(Vec<Vec<u8>>, HashMap<String, u16>), Vec<Diagnostic>> {
    let (file, mut diagnostics) = syntax::text::parse(&source.text);
    if file.domain.as_deref() != Some("world") && diagnostics.is_empty() {
        diagnostics.push(Diagnostic::error(
            Code::Header,
            0..0,
            "world messages use the `world` domain",
        ));
    }
    let mut messages = Vec::new();
    let mut index = HashMap::new();
    for block in &file.blocks {
        match encode_field(&source.text, &block.body, &FieldDomain::World) {
            Ok(mut bytes) => {
                bytes.push(0xff);
                let number = messages.len() as u16;
                if index.insert(block.name.clone(), number).is_some() {
                    diagnostics.push(Diagnostic::error(
                        Code::Name,
                        block.name_span.clone(),
                        format!("text `{}` is defined twice", block.name),
                    ));
                }
                messages.push(bytes);
            }
            Err(mut found) => diagnostics.append(&mut found),
        }
    }
    match diagnostics.is_empty() {
        true => Ok((messages, index)),
        false => Err(diagnostics),
    }
}

/// Returns the directory records and code words of an event file.
fn parse_events(bytes: &[u8]) -> Result<WorldEvents> {
    WorldEvents::from_reader(&mut Cursor::new(bytes))
}

/// Returns the decompiled source of an event file.
fn raise_program(bytes: &[u8], ids: &WorldIds) -> Result<RaisedProgram> {
    let events = parse_events(bytes)?;
    let words = &events.words;
    if words.first() != Some(&0x203) {
        bail!("code word 0 is not `return`");
    }
    // The code ends with a `return` after the last block; zero words follow.
    let trailer = words
        .iter()
        .rposition(|word| *word != 0)
        .context("the event file has no code")?;
    if words.get(trailer) != Some(&0x203) {
        bail!("the code does not end with a `return` after the last block");
    }
    let mut blocks: BTreeMap<u16, Vec<WorldEventKey>> = BTreeMap::new();
    for record in &events.directory {
        if let WorldEventRecord::Event {
            key,
            entry: Some(pc),
        } = record
        {
            blocks.entry(pc.get()).or_default().push(*key);
        }
    }
    let starts: Vec<u16> = blocks.keys().copied().collect();
    let mut owner = Owner::default();
    let mut writers: BTreeMap<FileKey, Writer> = BTreeMap::new();
    for (position, (start, keys)) in blocks.iter().enumerate() {
        let end = starts
            .get(position + 1)
            .map_or(trailer, |next| usize::from(*next));
        let block = words
            .get(usize::from(*start)..end)
            .with_context(|| format!("block at word {start:#06x} exceeds the code"))?;
        let Some(first) = keys.first() else {
            continue;
        };
        let file = file_key(first)?;
        let header = header(keys, &file)?;
        let nodes = raise::raise(block, *start, &mut owner).with_context(|| header.clone())?;
        let writer = writers.entry(file).or_insert_with(|| {
            let mut writer = Writer::default();
            writer.line(".language world 1");
            writer
        });
        writer.blank();
        writer.open(&header);
        structure::print_body(
            writer,
            &DIALECT,
            &nodes,
            &Printer {
                statement: &|line| {
                    noted(&statement::print(line), &notes::statement_note(line, ids))
                },
                condition: &expr::print,
                condition_note: &structure::no_note,
            },
        );
        writer.close();
    }
    Ok(RaisedProgram {
        files: writers
            .into_iter()
            .map(|(file, writer)| (file, writer.finish()))
            .collect(),
        owner,
    })
}

/// Returns the file of an event key.
fn file_key(key: &WorldEventKey) -> Result<FileKey> {
    match key {
        WorldEventKey::System { .. } => Ok(FileKey::System),
        WorldEventKey::Model { model, .. } => Ok(FileKey::Model(*model)),
        WorldEventKey::Mesh { .. } => Ok(FileKey::Meshes),
        WorldEventKey::Unclassified { raw } => bail!("event key {raw:#06x} has no owner"),
    }
}

/// Returns the block header of the keys that share a block in `file`.
fn header(keys: &[WorldEventKey], file: &FileKey) -> Result<String> {
    if let [WorldEventKey::Mesh { mesh, event }] = keys {
        return Ok(format!(
            "mesh x={}, z={}, event={event}",
            mesh % 36,
            mesh / 36
        ));
    }
    let mut names = Vec::new();
    for key in keys {
        let (owner, name) = match key {
            WorldEventKey::System { event } => (FileKey::System, event_name(*event)),
            WorldEventKey::Model { model, event } => (FileKey::Model(*model), event_name(*event)),
            _ => bail!("a mesh event shares its code with another event"),
        };
        names.push(match (&owner == file, &owner) {
            (true, _) => name,
            (false, FileKey::Model(model)) => format!(
                "{}.{name}",
                model_name(u16::from(*model)).unwrap_or_else(|| format!("model{model}"))
            ),
            (false, _) => format!("system.{name}"),
        });
    }
    Ok(format!("entry {}", names.join(", ")))
}

/// Returns the text of a program's `definitions.wmasm` without saved memory.
fn definitions_prefix(owner: &Owner) -> String {
    let mut out = String::from(".language world 1\n");
    if !owner.declarations.is_empty() {
        out.push('\n');
        for line in owner.declarations.values() {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// Holds the sources of a world program for the compiler.
struct ProgramSources {
    /// `definitions.wmasm`, if present.
    definitions: Option<SourceFile>,
    /// Event files with their keys, in layout order.
    files: Vec<(FileKey, SourceFile)>,
}

/// Compiles a world program; returns the event file bytes and the files that have diagnostics.
///
/// `saved` receives the saved declarations of the program for the overlap check.
fn compile_program(
    sources: ProgramSources,
    texts: &HashMap<String, u16>,
    catalog: &SavedNames,
    saved: &mut Vec<SavedDeclaration>,
) -> (Option<Vec<u8>>, Vec<CheckedFile>) {
    let mut names = Names::builtin();
    let mut checked = Vec::new();
    if let Some(source) = sources.definitions {
        let (file, mut diagnostics) = syntax::parse(&source.text);
        if diagnostics.is_empty() {
            check_header(&file, &mut diagnostics);
            for node in &file.nodes {
                let syntax::Node::Declaration(line) = node else {
                    diagnostics.push(Diagnostic::error(
                        Code::Syntax,
                        node.span(),
                        "`definitions.wmasm` contains declarations only",
                    ));
                    continue;
                };
                if let Err(diagnostic) = declaration::parse(&file, &source.text, line)
                    .and_then(|declaration| names.declare(&declaration, &source.path, catalog))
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
    saved.extend(names.saved.declarations.values().cloned());
    let scope = Scope {
        names: &names,
        catalog,
        texts,
    };
    let mut code = vec![0x203u16];
    let mut directory: Vec<(u16, u16)> = Vec::new();
    let mut failed = !checked.is_empty();
    for (owner, source) in sources.files {
        let mut diagnostics = Vec::new();
        compile_file(
            &owner,
            &source.text,
            &scope,
            &mut code,
            &mut directory,
            &mut diagnostics,
        );
        if diagnostics
            .iter()
            .any(|diagnostic| diagnostic.severity == Severity::Error)
        {
            failed = true;
        }
        if !diagnostics.is_empty() {
            checked.push(CheckedFile {
                source,
                diagnostics,
            });
        }
    }
    if failed {
        return (None, checked);
    }
    code.push(0x203);
    let mut errors = Vec::new();
    if code.len() > CODE_WORDS {
        errors.push(format!(
            "the events need {} code words; {CODE_WORDS} fit",
            code.len()
        ));
    }
    directory.sort();
    if directory
        .windows(2)
        .any(|pair| matches!(pair, [a, b] if a.0 == b.0))
    {
        errors.push("an event is defined twice".to_string());
    }
    if directory.len() > 255 {
        errors.push(format!(
            "the program has {} events; 255 fit",
            directory.len()
        ));
    }
    if !errors.is_empty() {
        checked.push(CheckedFile {
            source: SourceFile::new(PathBuf::from("events"), String::new()),
            diagnostics: errors
                .into_iter()
                .map(|message| Diagnostic::error(Code::Capacity, 0..0, message))
                .collect(),
        });
        return (None, checked);
    }
    code.resize(CODE_WORDS, 0);
    let mut records = vec![WorldEventRecord::Sentinel];
    for (key, pc) in directory {
        records.push(WorldEventRecord::Event {
            key: WorldEventKey::from(key),
            entry: NonZeroU16::new(pc),
        });
    }
    records.resize(256, WorldEventRecord::Unused);
    let Ok(directory) = <[WorldEventRecord; 256]>::try_from(records) else {
        return (None, checked);
    };
    let events = WorldEvents {
        directory,
        words: code,
    };
    (Some(events.to_bytes()), checked)
}

/// Reports a header that does not name `world`.
fn check_header(file: &syntax::SyntaxFile, diagnostics: &mut Vec<Diagnostic>) {
    if let Some(header) = &file.header {
        if header.language != "world" {
            diagnostics.push(Diagnostic::error(
                Code::Header,
                header.span.clone(),
                "world files use the `world` language",
            ));
        }
    }
}

/// Compiles the blocks of an event file into `code` and adds their keys to `directory`.
fn compile_file(
    owner: &FileKey,
    source: &str,
    scope: &Scope,
    code: &mut Vec<u16>,
    directory: &mut Vec<(u16, u16)>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let (file, found) = syntax::parse(source);
    if !found.is_empty() {
        diagnostics.extend(found);
        return;
    }
    check_header(&file, diagnostics);
    for node in &file.nodes {
        let syntax::Node::Block { head, body, .. } = node else {
            diagnostics.push(Diagnostic::error(
                Code::Entry,
                node.span(),
                "expected an `entry` or `mesh` block",
            ));
            continue;
        };
        let words = structure::tokens(&file, source, head);
        let keys = match block_keys(owner, &words, scope.names) {
            Ok(keys) => keys,
            Err(message) => {
                diagnostics.push(Diagnostic::error(Code::Entry, head.span.clone(), message));
                continue;
            }
        };
        let nodes = structure::parse_body(
            &file,
            source,
            &DIALECT,
            body,
            &mut |words, span| statement::parse(words, span),
            &expr::parse,
            diagnostics,
        );
        let Ok(base) = u16::try_from(code.len()) else {
            diagnostics.push(Diagnostic::error(
                Code::Capacity,
                head.span.clone(),
                "the code exceeds the word range",
            ));
            return;
        };
        check::loops(&nodes, diagnostics);
        let own = match owner {
            FileKey::Model(number) => model_name(u16::from(*number)),
            _ => None,
        };
        check::selected_waits(&nodes, own.as_deref(), diagnostics);
        match lower::lower(&nodes, scope, base) {
            Ok(mut words) => {
                for key in keys {
                    directory.push((key, base));
                }
                code.append(&mut words);
            }
            Err(mut found) => diagnostics.append(&mut found),
        }
    }
}

/// Returns the event keys of a block header in a file of `owner`.
fn block_keys(owner: &FileKey, words: &[(&str, Span)], names: &Names) -> Result<Vec<u16>, String> {
    let texts: Vec<&str> = words.iter().map(|(word, _)| *word).collect();
    if let ["mesh", "x", "=", x, ",", "z", "=", z, ",", "event", "=", event, "{"] = texts.as_slice()
    {
        if *owner != FileKey::Meshes {
            return Err("mesh events belong in `events/meshes.wmasm`".to_string());
        }
        let number = |text: &str, max: u16| text.parse::<u16>().ok().filter(|value| *value <= max);
        return match (number(x, 35), number(z, 27), number(event, 15)) {
            (Some(x), Some(z), Some(event)) => Ok(vec![0x8000 | ((z * 36 + x) << 4) | event]),
            _ => Err("a mesh has `x` 0 to 35, `z` 0 to 27, and `event` 0 to 15".to_string()),
        };
    }
    let ["entry", entries @ .., "{"] = texts.as_slice() else {
        return Err("expected `entry name {` or `mesh x=X, z=Z, event=E {`".to_string());
    };
    if *owner == FileKey::Meshes {
        return Err("`events/meshes.wmasm` holds `mesh` blocks".to_string());
    }
    let mut keys = Vec::new();
    for part in entries.split(|word| *word == ",") {
        let (entry_owner, event) = match part {
            [event] => (owner.clone(), *event),
            ["system", ".", event] => (FileKey::System, *event),
            [model, ".", event] => match model_number(model) {
                Some(number) => (FileKey::Model(number as u8), *event),
                None => return Err(format!("unknown world model `{model}`")),
            },
            _ => return Err("an entry name is `event` or `owner.event`".to_string()),
        };
        let number = names
            .event(event)
            .ok_or_else(|| format!("unknown event `{event}`"))?;
        keys.push(match entry_owner {
            FileKey::System => u16::from(number),
            FileKey::Model(model) => (u16::from(model | 0x40) << 8) | u16::from(number),
            FileKey::Meshes => return Err("mesh events have `mesh` blocks".to_string()),
        });
    }
    Ok(keys)
}

/// Returns the sources of a decompiled program as compiler input.
fn program_sources(raised: &RaisedProgram, root: &Path) -> ProgramSources {
    ProgramSources {
        definitions: Some(SourceFile::new(
            root.join("definitions.wmasm"),
            format!(
                "{}\n{}",
                definitions_prefix(&raised.owner),
                Placement::default().owner_declarations(&raised.owner.saved)
            ),
        )),
        files: raised
            .files
            .iter()
            .map(|(key, text)| {
                (
                    key.clone(),
                    SourceFile::new(root.join(key.path()), text.clone()),
                )
            })
            .collect(),
    }
}

/// Returns the sources of the event files with comment lines removed.
fn without_comments(files: &BTreeMap<FileKey, String>) -> BTreeMap<FileKey, String> {
    files
        .iter()
        .map(|(key, text)| {
            let kept: Vec<&str> = text
                .lines()
                .filter(|line| !line.trim_start().starts_with('#'))
                .collect();
            (key.clone(), kept.join("\n"))
        })
        .collect()
}

/// Returns the names of the world commands, for the reference check.
///
/// `nop` is a keyword statement of the manual, not a reference command.
pub fn command_names() -> Vec<&'static str> {
    names::COMMANDS
        .iter()
        .map(|command| command.name)
        .filter(|name| *name != "nop")
        .chain(["model.advance", "model.position", "request"])
        .collect()
}

/// Returns the native word and source name of each world command, for the opcode index check.
pub fn command_words() -> Vec<(u16, &'static str)> {
    names::COMMANDS
        .iter()
        .map(|command| (command.word, command.name))
        .collect()
}

/// Rebuilds the stock world programs and messages and compares them with the stock files.
pub fn rebuild_all(vfs: &VFS) -> Result<Report> {
    let mut report = Report::default();
    let stock_messages = vfs.get(VFSPath::from("ff7/data/wm/mes"))?;
    let outcome = rebuild_messages(&stock_messages);
    let texts = match &outcome {
        Ok((_, texts)) => texts.clone(),
        Err(_) => HashMap::new(),
    };
    report.units.push((
        "mes".to_string(),
        outcome.map_or_else(
            |error| Outcome::Failed(format!("{error:#}")),
            |(outcome, _)| outcome,
        ),
    ));
    let ids = WorldIds::load(vfs)?;
    for (number, _) in PROGRAMS {
        let stock = vfs.get(VFSPath::from(format!("ff7/data/wm/wm{number}.ev").as_str()))?;
        let outcome = rebuild_program(&stock, &texts, &ids)
            .unwrap_or_else(|error| Outcome::Failed(format!("{error:#}")));
        report.units.push((format!("wm{number}.ev"), outcome));
    }
    Ok(report)
}

/// Rebuilds `mes`; returns the outcome and the index of each text name.
fn rebuild_messages(stock: &[u8]) -> Result<(Outcome, HashMap<String, u16>)> {
    let text = texts_text(&message_bytes(stock)?)?;
    let source = SourceFile::new(PathBuf::from("en.fftext"), text);
    let (messages, texts) = read_texts(&source).map_err(|found| {
        anyhow!(
            "the decompiled messages do not compile: {}",
            first_message(&source, &found)
        )
    })?;
    let rebuilt = WorldMessages::write(&messages)?;
    let outcome = match first_difference(stock, &rebuilt) {
        None => Outcome::Identical,
        Some(offset) => Outcome::Failed(format!("the bytes differ from byte {offset:#x}")),
    };
    Ok((outcome, texts))
}

/// Rebuilds an event file.
fn rebuild_program(stock: &[u8], texts: &HashMap<String, u16>, ids: &WorldIds) -> Result<Outcome> {
    let raised = raise_program(stock, ids)?;
    let catalog = SavedNames::default();
    let mut saved = Vec::new();
    let (rebuilt, checked) = compile_program(
        program_sources(&raised, Path::new("")),
        texts,
        &catalog,
        &mut saved,
    );
    let Some(rebuilt) = rebuilt else {
        let message = checked
            .first()
            .map(|file| {
                format!(
                    "{}: {}",
                    file.source.path.display(),
                    first_message(&file.source, &file.diagnostics)
                )
            })
            .unwrap_or_default();
        bail!("the decompiled source does not compile: {message}");
    };
    let Some(offset) = first_difference(stock, &rebuilt) else {
        return Ok(Outcome::Identical);
    };
    let again = raise_program(&rebuilt, ids)?;
    let comments = raised
        .files
        .values()
        .map(|text| {
            text.lines()
                .filter(|line| line.trim_start().starts_with("# unused values"))
                .count()
        })
        .sum::<usize>();
    Ok(match without_comments(&again.files) == without_comments(&raised.files) {
        true => Outcome::Normalized(format!(
            "layout: the blocks are in file order (first difference at byte {offset:#x}); every event decodes to the same source; {comments} unused value comments"
        )),
        false => Outcome::Failed(format!(
            "the bytes differ from byte {offset:#x}, and the events decode differently"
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

/// Decompiles the stock world programs and messages into `catalog/world/`.
///
/// Adds the saved memory of each program to `placement` and returns the
/// `definitions.wmasm` files, which the caller writes once the placement of
/// all languages is known.
pub fn decompile_all(
    vfs: &VFS,
    catalog: &Path,
    placement: &mut Placement,
) -> Result<Vec<PendingDefinitions>> {
    let world = catalog.join("world");
    fs::create_dir_all(&world)?;
    let messages = vfs.get(VFSPath::from("ff7/data/wm/mes"))?;
    fs::write(
        world.join("en.fftext"),
        texts_text(&message_bytes(&messages)?)?,
    )?;
    let mut pending = Vec::new();
    let ids = WorldIds::load(vfs)?;
    for (number, folder) in PROGRAMS {
        let bytes = vfs.get(VFSPath::from(format!("ff7/data/wm/wm{number}.ev").as_str()))?;
        let raised = raise_program(&bytes, &ids).with_context(|| format!("wm{number}.ev"))?;
        let root = world.join(folder);
        for (key, text) in &raised.files {
            let path = root.join(key.path());
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(path, text)?;
        }
        placement.add(&format!("world:{folder}"), &raised.owner.saved);
        pending.push(PendingDefinitions {
            path: root.join("definitions.wmasm"),
            prefix: definitions_prefix(&raised.owner),
            uses: raised.owner.saved,
        });
    }
    Ok(pending)
}

/// Compiles `catalog/world/` into members of `wm/world_us.lgp`: `mes` and the event file of each program folder.
///
/// Returns the diagnostics of every file that has any.
pub fn compile_all(catalog: &Path, output: &mut Output) -> Result<Vec<CheckedFile>> {
    let (saved_catalog, catalog_file) = memory::read_catalog(catalog)?;
    let mut checked: Vec<CheckedFile> = catalog_file.into_iter().collect();
    let world = catalog.join("world");
    let target = Path::new("wm/world_us.lgp");
    let text_path = world.join("en.fftext");
    let text = fs::read_to_string(&text_path)
        .with_context(|| format!("reading {}", text_path.display()))?;
    let source = SourceFile::new(text_path, text);
    let texts = match read_texts(&source) {
        Ok((messages, texts)) => {
            output.write(target.join("mes"), WorldMessages::write(&messages)?)?;
            texts
        }
        Err(diagnostics) => {
            checked.push(CheckedFile {
                source,
                diagnostics,
            });
            return Ok(checked);
        }
    };
    let mut saved = Vec::new();
    for (number, folder) in PROGRAMS {
        let root = world.join(folder);
        if !root.is_dir() {
            continue;
        }
        let read = |path: PathBuf| -> Result<Option<SourceFile>> {
            match path.is_file() {
                true => {
                    let text = fs::read_to_string(&path)
                        .with_context(|| format!("reading {}", path.display()))?;
                    Ok(Some(SourceFile::new(path, text)))
                }
                false => Ok(None),
            }
        };
        let mut files = Vec::new();
        if let Some(file) = read(root.join("events/system.wmasm"))? {
            files.push((FileKey::System, file));
        }
        let models = root.join("events/models");
        let mut model_files = Vec::new();
        if models.is_dir() {
            for entry in fs::read_dir(&models)? {
                let path = entry?.path();
                let stem = path
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .unwrap_or("")
                    .to_string();
                match model_number(&stem) {
                    Some(model) => model_files.push((model, path)),
                    None => {
                        let text = fs::read_to_string(&path)?;
                        checked.push(CheckedFile {
                            source: SourceFile::new(path, text),
                            diagnostics: vec![Diagnostic::error(
                                Code::Entry,
                                0..0,
                                format!("`{stem}` is not a world model name"),
                            )],
                        });
                    }
                }
            }
        }
        model_files.sort();
        for (model, path) in model_files {
            if let Some(file) = read(path)? {
                files.push((FileKey::Model(model as u8), file));
            }
        }
        if let Some(file) = read(root.join("events/meshes.wmasm"))? {
            files.push((FileKey::Meshes, file));
        }
        let sources = ProgramSources {
            definitions: read(root.join("definitions.wmasm"))?,
            files,
        };
        let (bytes, mut found) = compile_program(sources, &texts, &saved_catalog, &mut saved);
        checked.append(&mut found);
        if let Some(bytes) = bytes {
            output.write(target.join(format!("wm{number}.ev")), bytes)?;
        }
    }
    let mut declarations: Vec<&SavedDeclaration> = saved_catalog.declarations.values().collect();
    declarations.extend(saved.iter());
    for (path, warning) in memory::check_overlaps(&declarations) {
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
