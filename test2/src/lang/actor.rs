//! Decompiles and compiles the `actor 1` language.
//!
//! Each battle model with streams has an actor member: `<stem>ab` for the
//! two-letter models, `<stem>.b` for summons and other models. The
//! decompiler writes `models/battle/<name>/actor.basm` and a `model.toml`
//! whose `kind` and `id` say which model of the game the folder is (see
//! [`ModelId`]). Enemy models take the name of their enemy; other models keep
//! their file stem. The compiler derives the native file names from `kind`
//! and `id`.
//!
//! The member header (model settings and camera anchors) is the `[battle]`
//! section of `model.toml`. Effect models have 24 header bytes that the
//! game never reads; the compiler writes the stock values from
//! [`EFFECT_MODELS`].
//!
//! | Module | Content |
//! | --- | --- |
//! | [`commands`] | Operations with a fixed opcode and operands |
//! | [`raise`] | Decompiler |
//! | [`lower`] | Compiler, layout, and scan checks |
//! | [`settings`] | `[battle]` section of `model.toml` |

mod commands;
mod lower;
mod raise;
mod settings;

use crate::diagnostic::{Code, Diagnostic, Severity};
use crate::lang::identifier;
use crate::output::Output;
use crate::project::CheckedFile;
use crate::rebuild::{first_difference, Outcome, Report};
use crate::source::SourceFile;
use crate::syntax;

use anyhow::{anyhow, bail, Context, Result};
use lifestream_formats::battle::{
    ActorScriptLayout, ActorScriptMetadata, ActorScripts, ModelDescriptor,
};
use lifestream_formats::{Parsable, Scene};
use lifestream_vfs::{VFSPath, VFS};
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use toml_edit::{Document, Item};

/// Lists the operations that are written without parentheses.
const KEYWORDS: [&str; 3] = ["finish", "hold", "nop"];

/// Header bytes of the effect models whose first word is 100 (`0x64`).
///
/// The game never reads the 24 header bytes of effect models, so
/// `model.toml` has no keys for them. The compiler writes the stock values so
/// that compiled effect models stay identical to the stock files. Effect model names are fixed, so
/// each name in [`EFFECT_MODELS`] has its stock header.
const EFFECT_HEADER_100: [u8; 24] = [
    0x64, 0x00, 0x00, 0x08, 0x00, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x03, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
];

/// Header bytes of the effect models whose first word is 500 (`0x1f4`).
const EFFECT_HEADER_500: [u8; 24] = [
    0xf4, 0x01, 0x00, 0x10, 0x00, 0x10, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x03, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
];

/// Lists the models that effects load by name, such as summons, by native file
/// stem, with their header bytes.
///
/// The names are fixed: the compiler accepts no other effect model, and every
/// one of them must have a folder in the catalog.
const EFFECT_MODELS: [(&str, &[u8; 24]); 23] = [
    ("5dethdat", &EFFECT_HEADER_100),
    ("alexdat", &EFFECT_HEADER_500),
    ("angeldat", &EFFECT_HEADER_100),
    ("bahamdat", &EFFECT_HEADER_500),
    ("bahamrda", &EFFECT_HEADER_500),
    ("bahamzda", &EFFECT_HEADER_500),
    ("confdat", &EFFECT_HEADER_100),
    ("cyvadat", &EFFECT_HEADER_500),
    ("deathdat", &EFFECT_HEADER_100),
    ("debcyoda", &EFFECT_HEADER_500),
    ("hadesdat", &EFFECT_HEADER_500),
    ("ifreetda", &EFFECT_HEADER_500),
    ("kujatada", &EFFECT_HEADER_500),
    ("lamdat", &EFFECT_HEADER_500),
    ("mogdat", &EFFECT_HEADER_100),
    ("mogurida", &EFFECT_HEADER_500),
    ("odin_gda", &EFFECT_HEADER_500),
    ("odin_zda", &EFFECT_HEADER_500),
    ("pheonixd", &EFFECT_HEADER_500),
    ("rivadat", &EFFECT_HEADER_500),
    ("titandat", &EFFECT_HEADER_500),
    ("toydat", &EFFECT_HEADER_100),
    ("tupondat", &EFFECT_HEADER_500),
];

/// Lists the folder names of party models 460 to 480.
///
/// The game loads them from `FROG.DAT`, `CLOUD.DAT`, `TIFA.DAT`, `EARITH.DAT`,
/// `RED13.DAT`, `YUFI.DAT`, `KETCY.DAT`, `CID1.DAT`, `SEFIROS.DAT`,
/// `BARRETT.DAT` to `BARRETT4.DAT`, `VINSENT.DAT` to `VINSENT3.DAT`,
/// `HICLOUD.DAT`, `GALL.DAT`, `DEATHGIG.DAT`, `HELLMASK.DAT`, and `CHAOS.DAT`.
const PARTY_MODELS: [&str; 21] = [
    "frog",
    "cloud",
    "tifa",
    "aerith",
    "red_xiii",
    "yuffie",
    "cait_sith",
    "cid",
    "sephiroth",
    "barret",
    "barret_2",
    "barret_3",
    "barret_4",
    "vincent",
    "vincent_2",
    "vincent_3",
    "hicloud",
    "galian_beast",
    "death_gigas",
    "hellmasker",
    "chaos",
];

/// Identifies a battle model in the game; `model.toml` holds it as `kind` and `id`.
#[derive(Clone, Debug, PartialEq, Eq)]
enum ModelId {
    /// An enemy model, 0 to 459; the enemies of `scene.bin` use the same number.
    Enemy(u16),
    /// A party model, 460 to 480.
    Party(u16),
    /// A model that an effect loads by name, such as a summon.
    Effect {
        /// Native file stem, a name of [`EFFECT_MODELS`].
        name: &'static str,
        /// Header bytes of the actor member.
        header: &'static [u8; 24],
    },
}

impl ModelId {
    /// Returns the model of a native file stem: two letters, or a name of [`EFFECT_MODELS`].
    fn from_stem(stem: &str) -> Option<Self> {
        match stem.as_bytes() {
            // Two letters `a` to `z` give the model number in base 26.
            [a @ b'a'..=b'z', b @ b'a'..=b'z'] => {
                let number = u16::from(a - b'a') * 26 + u16::from(b - b'a');
                Self::number(number)
            }
            _ => Self::effect(stem),
        }
    }

    /// Returns the effect model `name`, or `None` if [`EFFECT_MODELS`] does not list it.
    fn effect(name: &str) -> Option<Self> {
        EFFECT_MODELS
            .iter()
            .find(|(effect, _)| *effect == name)
            .map(|(name, header)| Self::Effect { name, header })
    }

    /// Returns the numbered model `number`, or `None` above 480.
    fn number(number: u16) -> Option<Self> {
        match number {
            0..=459 => Some(Self::Enemy(number)),
            460..=480 => Some(Self::Party(number)),
            _ => None,
        }
    }

    /// Reads `kind` and `id` of a `model.toml`, or returns what is wrong.
    fn from_settings(document: &Document<&str>) -> Result<Self, String> {
        let kind = document
            .as_item()
            .get("kind")
            .and_then(|item| item.as_str());
        let id = document.as_item().get("id");
        let number = id
            .and_then(|item| item.as_integer())
            .and_then(|number| u16::try_from(number).ok());
        match (kind, number) {
            (Some("enemy"), Some(number @ 0..=459)) => Ok(Self::Enemy(number)),
            (Some("enemy"), _) => Err("an enemy model needs `id` from 0 to 459".to_string()),
            (Some("party"), Some(number @ 460..=480)) => Ok(Self::Party(number)),
            (Some("party"), _) => Err("a party model needs `id` from 460 to 480".to_string()),
            (Some("effect"), _) => id
                .and_then(|item| item.as_str())
                .and_then(Self::effect)
                .ok_or_else(|| {
                    let names: Vec<_> = EFFECT_MODELS.iter().map(|(name, _)| *name).collect();
                    format!(
                        "an effect model needs `id` set to one of {}",
                        names.join(", ")
                    )
                }),
            _ => Err("`model.toml` needs `kind` set to `enemy`, `party`, or `effect`".to_string()),
        }
    }

    /// Returns the `kind` and `id` lines of `model.toml`.
    fn settings(&self) -> String {
        match self {
            Self::Enemy(number) => format!("kind = \"enemy\"\nid = {number}\n"),
            Self::Party(number) => format!("kind = \"party\"\nid = {number}\n"),
            Self::Effect { name, .. } => format!("kind = \"effect\"\nid = \"{name}\"\n"),
        }
    }

    /// Returns the stem of the native files: two letters, or the effect model name.
    fn stem(&self) -> String {
        match self {
            Self::Enemy(number) | Self::Party(number) => {
                let letter = |value: u16| char::from(b'a' + (value % 26) as u8);
                format!("{}{}", letter(number / 26), letter(*number))
            }
            Self::Effect { name, .. } => name.to_string(),
        }
    }

    /// Returns the stream table layout of the model.
    fn layout(&self) -> ActorScriptLayout {
        match self {
            // The unused enemy models 365 to 369 have 24 streams.
            Self::Enemy(365..=369) => ActorScriptLayout::UnusedEnemyTail,
            Self::Enemy(_) => ActorScriptLayout::Enemy,
            Self::Party(_) => ActorScriptLayout::Party,
            Self::Effect { .. } => ActorScriptLayout::Auxiliary,
        }
    }

    /// Returns the file name of the actor member.
    fn file_name(&self) -> String {
        match self {
            Self::Effect { name, .. } => format!("{name}.b"),
            _ => format!("{}ab", self.stem()),
        }
    }

    /// Returns the output path of the actor member: in `battle.lgp`, or in `magic.lgp` for effect models.
    fn output_path(&self) -> PathBuf {
        let archive = match self {
            Self::Effect { .. } => "battle/magic.lgp",
            _ => "battle/battle.lgp",
        };
        Path::new(archive).join(self.file_name())
    }

    /// Returns the VFS path of the stock actor member.
    fn path(&self) -> VFSPath {
        VFSPath::from(format!("ff7/data/battle/{}", self.file_name()))
    }
}

/// Describes a battle model with streams and its catalog folder name.
struct Member {
    /// Folder name of the model in the catalog.
    name: String,
    /// Model in the game.
    id: ModelId,
}

/// Returns whether `text` is a valid source name.
fn is_name(text: &str) -> bool {
    syntax::is_identifier(text)
}

/// Returns the actor members of the stock battle models, with their catalog names.
fn members(vfs: &VFS) -> Result<Vec<Member>> {
    let scene: Scene = vfs.get_parsed(VFSPath::from("ff7/data/lang-en/battle/scene.bin"))?;
    // Enemy `n` of `scene.bin` uses model `n`.
    let mut enemies: HashMap<u16, String> = HashMap::new();
    for collection in &scene.battle_collections {
        for (id, enemy) in collection.enemy_ids.iter().zip(&collection.enemy_data) {
            let name = identifier(&enemy.name.to_utf8());
            if !name.is_empty() {
                enemies.entry(*id).or_insert(name);
            }
        }
    }
    let mut paths: Vec<VFSPath> = vfs
        .file_list()
        .filter(|path| {
            path.as_str().starts_with("ff7/data/battle/")
                && ModelDescriptor::is_supported_file_name(path.filename())
        })
        .cloned()
        .collect();
    paths.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    let mut used = BTreeSet::new();
    let mut members = Vec::new();
    for path in &paths {
        let descriptor: ModelDescriptor = vfs
            .get_parsed(path)
            .with_context(|| format!("reading {}", path.as_str()))?;
        if !descriptor.has_scripts || descriptor.stage_mesh_count > 0 {
            continue;
        }
        let filename = path.filename();
        let stem = match filename.strip_suffix(".d") {
            Some(stem) => stem,
            None => filename.get(..2).unwrap_or(filename),
        };
        let id = ModelId::from_stem(stem)
            .with_context(|| format!("{} is no known battle model", path.as_str()))?;
        let mut name = match &id {
            ModelId::Enemy(number) => enemies.get(number).cloned(),
            ModelId::Party(number) => PARTY_MODELS
                .get(usize::from(number.saturating_sub(460)))
                .map(|name| name.to_string()),
            ModelId::Effect { .. } => None,
        }
        .unwrap_or_else(|| identifier(stem));
        if used.contains(&name) {
            name = format!("{name}_{}", identifier(stem));
        }
        used.insert(name.clone());
        members.push(Member { name, id });
    }
    Ok(members)
}

/// Returns the catalog folder name of each battle model with streams, by its native stem: two letters, or the effect model name.
pub fn package_folders(vfs: &VFS) -> Result<HashMap<String, String>> {
    Ok(members(vfs)?
        .into_iter()
        .map(|member| (member.id.stem(), member.name))
        .collect())
}

/// Returns the native stem of the model of a `model.toml`: two letters, or the effect model name.
pub fn package_stem(document: &Document<&str>) -> Result<String, String> {
    Ok(ModelId::from_settings(document)?.stem())
}

/// Decompiles the actor streams of the stock battle models into `catalog/models/battle/`.
///
/// Returns the members that do not decompile, with the reason.
pub fn decompile_all(vfs: &VFS, catalog: &Path) -> Result<Vec<(String, String)>> {
    let folder = catalog.join("models").join("battle");
    let mut failed = Vec::new();
    for member in members(vfs)? {
        let decompiled = vfs
            .get(member.id.path())
            .and_then(|bytes| ActorScripts::from_bytes(&bytes, &member.id.layout()))
            .and_then(|scripts| {
                Ok((
                    raise::raise(&scripts, member.id.layout().sizes().1)?,
                    settings_text(&member.id, &scripts.metadata)?,
                ))
            });
        match decompiled {
            Ok((source, settings)) => {
                let target = folder.join(&member.name);
                fs::create_dir_all(&target)?;
                fs::write(target.join("actor.basm"), source)?;
                fs::write(target.join("model.toml"), settings)?;
            }
            Err(error) => failed.push((member.id.file_name(), format!("{error:#}"))),
        }
    }
    Ok(failed)
}

/// Returns the `model.toml` text of a model: `kind`, `id`, and the `[battle]` section.
fn settings_text(id: &ModelId, metadata: &ActorScriptMetadata) -> Result<String> {
    let mut text = id.settings();
    if let ActorScriptMetadata::Actor { model, camera, .. } = metadata {
        text.push_str(&settings::render(model, camera)?);
    }
    Ok(text)
}

/// Returns the model of a parsed `model.toml` and its member header.
///
/// Effect models take their header from [`EFFECT_MODELS`].
fn header(document: &Document<&str>) -> Result<(ModelId, ActorScriptMetadata), Vec<Diagnostic>> {
    let id = ModelId::from_settings(document)
        .map_err(|message| vec![Diagnostic::error(Code::Entry, 0..0, message)])?;
    let metadata = match (&id, document.as_item().get("battle")) {
        (ModelId::Effect { header, .. }, _) => {
            ActorScriptMetadata::Auxiliary { reserved: **header }
        }
        (_, Some(battle)) => {
            let (model, camera) = settings::read(battle)?;
            ActorScriptMetadata::Actor {
                model,
                camera,
                render_streams: Vec::new(),
            }
        }
        (_, None) => {
            return Err(vec![Diagnostic::error(
                Code::Entry,
                0..0,
                "an enemy or party model needs a `[battle]` section",
            )])
        }
    };
    Ok((id, metadata))
}

/// Compiles the `actor.basm` at `path` into an actor member with `metadata`.
///
/// Returns the member when the source has no errors, and the file when it has diagnostics.
fn compile_member(
    path: &Path,
    metadata: &ActorScriptMetadata,
    layout: &ActorScriptLayout,
) -> Result<(Option<Vec<u8>>, Option<CheckedFile>)> {
    let source = fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let (file, mut diagnostics) = syntax::parse(&source);
    let mut bytes = None;
    if diagnostics.is_empty() {
        match lower::lower(&file, &source, layout) {
            Ok((compiled, mut warnings)) => {
                bytes = Some(ActorScripts::write(
                    metadata,
                    layout,
                    &compiled.streams,
                    &compiled.render_streams,
                    &compiled.payload,
                )?);
                diagnostics.append(&mut warnings);
            }
            Err(mut found) => diagnostics.append(&mut found),
        }
    }
    let errors = diagnostics
        .iter()
        .any(|diagnostic| diagnostic.severity == Severity::Error);
    let file = (!diagnostics.is_empty()).then(|| CheckedFile {
        source: SourceFile::new(path.to_path_buf(), source),
        diagnostics,
    });
    Ok((bytes.filter(|_| !errors), file))
}

/// Returns the `actor.basm` text and the `[battle]` section of an enemy actor member, such as the actor section of a direct enemy package.
pub fn decompile_enemy_member(bytes: &[u8]) -> Result<(String, String)> {
    let layout = ActorScriptLayout::Enemy;
    let scripts = ActorScripts::from_bytes(bytes, &layout)?;
    let source = raise::raise(&scripts, layout.sizes().1)?;
    let settings = match &scripts.metadata {
        ActorScriptMetadata::Actor { model, camera, .. } => settings::render(model, camera)?,
        ActorScriptMetadata::Auxiliary { .. } => bail!("the member has no enemy header"),
    };
    Ok((source, settings))
}

/// Compiles the `actor.basm` of `folder` with the `[battle]` table `battle` into an enemy actor member.
///
/// Returns the member when the sources have no errors, and the files with diagnostics.
pub fn compile_enemy_member(
    folder: &Path,
    battle: Option<&Item>,
) -> Result<(Option<Vec<u8>>, Vec<CheckedFile>)> {
    let settings_path = folder.join("model.toml");
    let metadata = match battle.map(settings::read) {
        Some(Ok((model, camera))) => ActorScriptMetadata::Actor {
            model,
            camera,
            render_streams: Vec::new(),
        },
        Some(Err(diagnostics)) => {
            let text = fs::read_to_string(&settings_path).unwrap_or_default();
            return Ok((
                None,
                vec![CheckedFile {
                    source: SourceFile::new(settings_path, text),
                    diagnostics,
                }],
            ));
        }
        None => {
            let text = fs::read_to_string(&settings_path).unwrap_or_default();
            return Ok((
                None,
                vec![CheckedFile {
                    source: SourceFile::new(settings_path, text),
                    diagnostics: vec![Diagnostic::error(
                        Code::Entry,
                        0..0,
                        "a direct enemy package needs a `[battle]` section",
                    )],
                }],
            ));
        }
    };
    let (bytes, file) = compile_member(
        &folder.join("actor.basm"),
        &metadata,
        &ActorScriptLayout::Enemy,
    )?;
    Ok((bytes, file.into_iter().collect()))
}

/// Compiles `catalog/models/battle/` into the actor members of `battle/battle.lgp` and `battle/magic.lgp`.
///
/// Fails if a model of [`EFFECT_MODELS`] has no folder, because the game
/// loads these models by name. Returns the diagnostics of every file that has any.
pub fn compile_all(catalog: &Path, output: &mut Output) -> Result<Vec<CheckedFile>> {
    let folder = catalog.join("models").join("battle");
    let mut models: Vec<_> = fs::read_dir(&folder)
        .with_context(|| format!("reading {}", folder.display()))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.join("actor.basm").is_file())
        .collect();
    models.sort();
    let mut checked = Vec::new();
    // Effect models that have no folder, unless a `model.toml` fails to read.
    let mut missing: BTreeSet<&str> = EFFECT_MODELS.iter().map(|(name, _)| *name).collect();
    for model in models {
        let settings_path = model.join("model.toml");
        let settings = fs::read_to_string(&settings_path)
            .with_context(|| format!("reading {}", settings_path.display()))?;
        let parsed = match Document::parse(settings.as_str()) {
            Ok(document) => header(&document),
            Err(error) => Err(vec![Diagnostic::error(
                Code::Syntax,
                error.span().unwrap_or(0..0),
                error.message().to_string(),
            )]),
        };
        let (id, metadata) = match parsed {
            Ok(parsed) => parsed,
            Err(diagnostics) => {
                // The folder may hold a missing effect model, so the check
                // waits until this file is fixed.
                missing.clear();
                checked.push(CheckedFile {
                    source: SourceFile::new(settings_path, settings),
                    diagnostics,
                });
                continue;
            }
        };
        if let ModelId::Effect { name, .. } = &id {
            missing.remove(name);
        }
        let (bytes, file) = compile_member(&model.join("actor.basm"), &metadata, &id.layout())?;
        if let Some(bytes) = bytes {
            output.write(id.output_path(), bytes)?;
        }
        checked.extend(file);
    }
    if !missing.is_empty() {
        let names: Vec<_> = missing.into_iter().collect();
        bail!(
            "the game loads the effect models {} by name, but {} has no folder for them",
            names.join(", "),
            folder.display()
        );
    }
    Ok(checked)
}

/// Returns the names of the actor operations and blocks, for the reference check.
pub fn command_names() -> Vec<&'static str> {
    commands::COMMANDS
        .iter()
        .map(|command| command.name)
        .chain([
            "restart",
            "motion",
            "motion.loop_staggered",
            "wait",
            "wait.set",
            "loop",
            "while",
            "unless",
            "party_only",
        ])
        .collect()
}

/// Rebuilds the stock actor members and compares them with the stock files.
pub fn rebuild_all(vfs: &VFS) -> Result<Report> {
    let mut report = Report::default();
    for member in members(vfs)? {
        let outcome = vfs
            .get(member.id.path())
            .and_then(|stock| rebuild(&member.id, &stock))
            .unwrap_or_else(|error| Outcome::Failed(format!("{error:#}")));
        report.units.push((member.id.file_name(), outcome));
    }
    Ok(report)
}

/// Rebuilds a member from its stock bytes.
fn rebuild(id: &ModelId, stock: &[u8]) -> Result<Outcome> {
    let layout = id.layout();
    let scripts = ActorScripts::from_bytes(stock, &layout)?;
    let source = raise::raise(&scripts, layout.sizes().1)?;
    let settings = settings_text(id, &scripts.metadata)?;
    let document = Document::parse(settings.as_str())?;
    let (_, metadata) = header(&document).map_err(|found| {
        anyhow!(
            "the decompiled `model.toml` does not compile: {}",
            found
                .first()
                .map_or("", |diagnostic| diagnostic.message.as_str())
        )
    })?;
    let (file, diagnostics) = syntax::parse(&source);
    if let Some(diagnostic) = diagnostics.first() {
        bail!(
            "the decompiled source does not parse: {}",
            diagnostic.message
        );
    }
    let (compiled, _) = lower::lower(&file, &source, &layout).map_err(|found| {
        let first = found.first();
        let line = first.map_or(0, |diagnostic| {
            SourceFile::new("actor.basm".into(), source.clone())
                .line_column(diagnostic.span.start)
                .0
        });
        anyhow!(
            "the decompiled source does not compile: line {line}: {}",
            first.map_or("", |diagnostic| diagnostic.message.as_str())
        )
    })?;
    let rebuilt = ActorScripts::write(
        &metadata,
        &layout,
        &compiled.streams,
        &compiled.render_streams,
        &compiled.payload,
    )?;
    let Some(offset) = first_difference(stock, &rebuilt) else {
        return Ok(Outcome::Identical);
    };
    let again = ActorScripts::from_bytes(&rebuilt, &layout)?;
    if settings_text(id, &again.metadata)? != settings {
        return Ok(Outcome::Failed(format!(
            "the bytes differ from byte {offset:#x}, and the header decodes differently"
        )));
    }
    // With the stock length and the same source, only the gap bytes before
    // a 4-byte block start can differ; the game does not read them.
    Ok(match raise::raise(&again, layout.sizes().1)? == source && rebuilt.len() == stock.len() {
        true => Outcome::Normalized(format!(
            "the gap bytes before a block from byte {offset:#x} are zero; the game does not read them"
        )),
        false => Outcome::Failed(format!(
            "the bytes differ from byte {offset:#x}, and the streams decode differently"
        )),
    })
}
