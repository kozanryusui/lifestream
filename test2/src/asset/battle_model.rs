//! Decompiles and compiles the battle model packages of `battle/battle.lgp`
//! and `battle/magic.lgp`, and the Limit motion banks of `magic.lgp`.
//!
//! A `battle.lgp` package is a two-letter stem, the package number in base 26
//! (`aa` = 0). Its members add two letters for the section: `.D` = 0 (`aa`),
//! `.B` = 1 (`ab`), `.Tnn` = 2 + nn, `.Pnn` = 12 + nn, `.Wnn` = 62 + nn, and
//! `.A` = 78 (`da`). Packages 0 to 369 are enemy models, 370 to 459 stages,
//! and 460 to 480 party models. A `magic.lgp` package is a name, such as
//! `bahamdat`, whose members have the extensions `.d`, `.b`, `.tnn`, `.pnn`,
//! and `.a00`: the 23 effect models and the 13 Knights of the Round models.
//! The actor language owns the actor members (`ab` and `.b`) of the models;
//! this module owns the stage `ab` members and the other members.
//!
//! # Catalog layout
//!
//! ```text
//! models/battle/<model>/skeleton.toml                    joint forest and base motion slots
//! models/battle/<model>/textures/t<nn>.toml, t<nn>.png   texture member nn
//! models/battle/<model>/parts/p<nn>.mesh                 mesh of joint nn
//! models/battle/<model>/weapons/w<nn>.mesh               weapon mesh nn
//! models/battle/<model>/clips/anim_<n>.motion            motion slot n
//! models/battle/knight_<nn>/model.toml                   kind = "knight" and id
//! models/stage/stage_<nn>/model.toml                     kind, id, and [stage]
//! models/stage/stage_<nn>/textures/, parts/              stage textures and meshes
//! limits/<stem>/clips/anim_<n>.motion                    Limit motion bank `<stem>.a00`
//! ```
//!
//! Model folders have the names that the actor language gives them; the
//! Knights folders use the Knight number. Stage folders use the stage number,
//! and Limit banks their native stem, because the game data has no names for
//! them. The descriptor derives from `skeleton.toml` and the files of the
//! folder (see [`skeleton`]); stages have no skeleton. Numbered files start
//! at 0 without gaps, except the parts, which follow the joints.

pub mod clip;
pub mod skeleton;

use crate::asset::model::{compare, mesh, texture};
use crate::asset::reader::{load, parse, Reader};
use crate::diagnostic::{Code, Diagnostic, Severity};
use crate::lang::actor;
use crate::output::Output;
use crate::project::CheckedFile;
use crate::rebuild::{first_difference, Outcome, Report};
use crate::source::SourceFile;

use anyhow::{bail, ensure, Context, Result};
use lifestream_formats::battle::{
    DescriptorFile, MotionBank, MotionPayload, StageDrawStyle, StagePresentation,
};
use lifestream_formats::{MeshFile, Parsable};
use lifestream_vfs::{VFSPath, VFS};
use skeleton::{Counts, Kind, Skeleton};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::{env, process};
use toml_edit::Document;

/// First package number of the stages.
const FIRST_STAGE: u16 = 370;

/// First package number after the stages.
const END_STAGE: u16 = 460;

/// First package number of the party models.
const FIRST_PARTY: u16 = 460;

/// Section of the first texture member.
const TEXTURE_SECTION: u32 = 2;
/// Section of the first part mesh member.
const PART_SECTION: u32 = 12;
/// Section of the first weapon mesh member.
const WEAPON_SECTION: u32 = 62;
/// Section of the motion bank member.
const MOTION_SECTION: u32 = 78;

/// Texture members a `battle.lgp` package can have: sections 2 to 11.
const MAX_TEXTURES: u32 = PART_SECTION - TEXTURE_SECTION;
/// Part mesh members a `battle.lgp` package can have: sections 12 to 61.
const MAX_PARTS: u32 = WEAPON_SECTION - PART_SECTION;
/// Weapon mesh members a `battle.lgp` package can have: sections 62 to 77.
const MAX_WEAPONS: u32 = MOTION_SECTION - WEAPON_SECTION;
/// Members of each role a `magic.lgp` package can have: two decimal digits.
const MAX_NAMED: u32 = 100;

/// Joints that the motion decoder holds, the root included.
const MAX_MOTION_JOINTS: u32 = 50;

/// Slots of a Limit motion bank.
const LIMIT_SLOTS: u32 = 16;

/// Byte offset of the descriptor word that the loader replaces with the joint address.
const JOINT_ADDRESS: usize = 0x30;

/// Archive of the two-letter packages.
const BATTLE_ARCHIVE: &str = "battle/battle.lgp";

/// Archive of the named packages and the Limit banks.
const MAGIC_ARCHIVE: &str = "battle/magic.lgp";

/// Names of the stage draw styles in `model.toml`, by style number.
pub(crate) const STYLES: [&str; 6] = [
    "scrolling_layers",
    "partitioned",
    "scrolling_pairs",
    "rotating_layers",
    "planetary",
    "alternate_partitioned",
];

/// Returns the source name of the draw style of a stage record.
pub(crate) fn style_name(record: &StagePresentation) -> Option<&'static str> {
    STYLES.get(usize::from(record.to_bytes()[0])).copied()
}

/// Returns the draw style of a source name.
pub(crate) fn style(name: &str) -> Option<StageDrawStyle> {
    match STYLES.iter().position(|known| *known == name)? {
        0 => Some(StageDrawStyle::ScrollingLayers),
        1 => Some(StageDrawStyle::Partitioned),
        2 => Some(StageDrawStyle::ScrollingPairs),
        3 => Some(StageDrawStyle::RotatingLayers),
        4 => Some(StageDrawStyle::Planetary),
        5 => Some(StageDrawStyle::AlternatePartitioned),
        _ => None,
    }
}

/// Identifies a package and the naming of its members.
#[derive(Clone, Debug)]
enum Package {
    /// A `battle.lgp` package: a two-letter stem and section letters.
    Converted {
        /// Two-letter stem.
        stem: String,
        /// Package number, 0 to 675.
        number: u16,
    },
    /// A `magic.lgp` package: a name and member extensions.
    Named {
        /// Native name, such as `bahamdat`.
        name: String,
        /// Whether the package is a Knights of the Round model, without actor streams.
        knight: bool,
    },
}

/// Role of a package member.
#[derive(Clone, Debug)]
enum Role {
    /// Descriptor member: section 0 of a converted package, `.d` of a named one.
    Descriptor,
    /// The actor or stage record.
    Record,
    /// Texture `n`.
    Texture(u32),
    /// Part mesh `n`.
    Part(u32),
    /// Weapon mesh `n`.
    Weapon(u32),
    /// The motion bank.
    Motion,
}

/// Returns the package number of a two-letter stem.
fn number(stem: &str) -> Option<u16> {
    match stem.as_bytes() {
        [a @ b'a'..=b'z', b @ b'a'..=b'z'] => Some(u16::from(a - b'a') * 26 + u16::from(b - b'a')),
        _ => None,
    }
}

impl Package {
    /// Returns the package of a native stem: two letters, or a `magic.lgp` name.
    fn from_stem(stem: &str) -> Self {
        match number(stem) {
            Some(number) => Self::Converted {
                stem: stem.to_string(),
                number,
            },
            None => Self::Named {
                name: stem.to_string(),
                knight: stem.starts_with("knight"),
            },
        }
    }

    /// Returns the two-letter package of a package number.
    fn converted(number: u16) -> Self {
        let letter = |value: u16| char::from(b'a' + (value % 26) as u8);
        Self::Converted {
            stem: format!("{}{}", letter(number / 26), letter(number)),
            number,
        }
    }

    /// Returns the native stem.
    fn stem(&self) -> &str {
        match self {
            Self::Converted { stem, .. } => stem,
            Self::Named { name, .. } => name,
        }
    }

    /// Returns the member name of a role.
    fn member(&self, role: &Role) -> String {
        match self {
            Self::Converted { stem, .. } => {
                let section = match role {
                    Role::Descriptor => 0,
                    Role::Record => 1,
                    Role::Texture(n) => TEXTURE_SECTION + n,
                    Role::Part(n) => PART_SECTION + n,
                    Role::Weapon(n) => WEAPON_SECTION + n,
                    Role::Motion => MOTION_SECTION,
                };
                let letter = |value: u32| char::from(b'a' + (value % 26) as u8);
                format!("{stem}{}{}", letter(section / 26), letter(section))
            }
            Self::Named { name, .. } => match role {
                Role::Descriptor => format!("{name}.d"),
                Role::Record => format!("{name}.b"),
                Role::Texture(n) => format!("{name}.t{n:02}"),
                Role::Part(n) => format!("{name}.p{n:02}"),
                Role::Weapon(n) => format!("{name}.w{n:02}"),
                Role::Motion => format!("{name}.a00"),
            },
        }
    }

    /// Returns the archive of the members.
    fn archive(&self) -> &'static str {
        match self {
            Self::Converted { .. } => BATTLE_ARCHIVE,
            Self::Named { .. } => MAGIC_ARCHIVE,
        }
    }

    /// Returns the kind of the package.
    fn kind(&self) -> Kind {
        match self {
            Self::Converted { number, .. } => match number {
                FIRST_STAGE..END_STAGE => Kind::Stage,
                FIRST_PARTY.. => Kind::Party,
                _ => Kind::Enemy,
            },
            Self::Named { knight: true, .. } => Kind::Knight,
            Self::Named { knight: false, .. } => Kind::Effect,
        }
    }

    /// Returns the most textures, part slots, and weapons of the package.
    fn limits(&self) -> (u32, u32, u32) {
        match self {
            Self::Converted { .. } => (MAX_TEXTURES, MAX_PARTS, MAX_WEAPONS),
            Self::Named { .. } => (MAX_NAMED, MAX_NAMED, MAX_NAMED),
        }
    }
}

/// Returns the VFS path of a member.
fn path(name: &str) -> VFSPath {
    VFSPath::from(format!("ff7/data/battle/{name}").as_str())
}

/// Returns the names of the members of the battle folder, without subfolders.
fn root_members(vfs: &VFS) -> Vec<String> {
    let mut names: Vec<String> = vfs
        .file_list()
        .filter_map(|path| path.as_str().strip_prefix("ff7/data/battle/"))
        .filter(|name| !name.contains('/'))
        .map(str::to_string)
        .collect();
    names.sort();
    names
}

/// Returns every package of `battle.lgp` and `magic.lgp`, sorted by stem.
fn packages(vfs: &VFS) -> Vec<Package> {
    root_members(vfs)
        .iter()
        .filter_map(|name| {
            let stem = name.strip_suffix(".d").or_else(|| {
                name.strip_suffix("aa")
                    .filter(|stem| number(stem).is_some())
            })?;
            Some(Package::from_stem(stem))
        })
        .collect()
}

/// Returns the stems of the Limit motion banks: `.a00` members of `magic.lgp` without a descriptor.
fn limit_banks(vfs: &VFS) -> Vec<String> {
    let names = root_members(vfs);
    names
        .iter()
        .filter_map(|name| name.strip_suffix(".a00"))
        .filter(|stem| !names.contains(&format!("{stem}.d")))
        .map(str::to_string)
        .collect()
}

/// Writes a file below `folder`, creating its folder.
fn write(folder: &Path, name: &str, bytes: &[u8]) -> Result<()> {
    let target = folder.join(name);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&target, bytes).with_context(|| format!("writing {}", target.display()))
}

/// Returns the `model.toml` text of a stage.
fn stage_settings(index: u16, record: &StagePresentation) -> Result<String> {
    ensure!(
        record.reserved == [0; 6],
        "the stage record has nonzero bytes after the partition"
    );
    let name = style_name(record).context("the stage style is unknown")?;
    Ok(format!(
        "kind = \"stage\"\nid = {index}\n\n[stage]\nstyle = \"{name}\"\npartition = {}\n",
        record.partition
    ))
}

/// Returns the stream bit positions after the last frame of each packed record that another record reads and that are 1.
fn read_tails(bytes: &[u8]) -> Result<Vec<Vec<u32>>> {
    let bank = MotionBank::from_bytes(bytes)?;
    let (mask, streams) = MotionBank::read_mask(bytes)?;
    let mut tails = Vec::with_capacity(bank.records.len());
    for (record, stream) in bank.records.iter().zip(&streams) {
        let mut tail = Vec::new();
        if let Some(stream) = stream {
            for bit in record.consumed_bits()?..8 * stream.length {
                let position = 8 * stream.start + bit;
                let set = bytes
                    .get(position / 8)
                    .is_some_and(|byte| byte & (0x80 >> (position % 8)) != 0);
                if set && mask.get(position).copied().unwrap_or(false) {
                    tail.push(u32::try_from(bit)?);
                }
            }
        }
        tails.push(tail);
    }
    Ok(tails)
}

/// Writes the clips of a motion bank into `folder/clips/` and returns the clip count.
fn write_clips(folder: &Path, bytes: &[u8], label: &str) -> Result<u32> {
    let bank = MotionBank::from_bytes(bytes)?;
    let tails = read_tails(bytes)?;
    for (slot, (record, tail)) in bank.records.iter().zip(&tails).enumerate() {
        let text =
            clip::render(record, tail).with_context(|| format!("motion {slot} of {label}"))?;
        write(
            folder,
            &format!("clips/anim_{slot}.motion"),
            text.as_bytes(),
        )?;
    }
    Ok(u32::try_from(bank.records.len())?)
}

/// Returns the catalog folder of a package, and writes the `model.toml` of stages and Knights models.
fn package_folder(
    vfs: &VFS,
    catalog: &Path,
    package: &Package,
    folders: &HashMap<String, String>,
) -> Result<PathBuf> {
    let stem = package.stem();
    Ok(match (package, package.kind()) {
        (Package::Converted { number, .. }, Kind::Stage) => {
            let index = number - FIRST_STAGE;
            let folder = catalog
                .join("models/stage")
                .join(format!("stage_{index:02}"));
            let record =
                StagePresentation::from_bytes(&vfs.get(path(&package.member(&Role::Record)))?)?;
            write(
                &folder,
                "model.toml",
                stage_settings(index, &record)
                    .with_context(|| format!("stage {index}"))?
                    .as_bytes(),
            )?;
            folder
        }
        (_, Kind::Knight) => {
            let index: u32 = stem
                .strip_prefix("knight")
                .and_then(|digits| digits.parse().ok())
                .with_context(|| format!("{stem} is no Knights model name"))?;
            let folder = catalog
                .join("models/battle")
                .join(format!("knight_{index:02}"));
            write(
                &folder,
                "model.toml",
                format!("kind = \"knight\"\nid = {index}\n").as_bytes(),
            )?;
            folder
        }
        _ => catalog.join("models/battle").join(
            folders
                .get(stem)
                .with_context(|| format!("package {stem} has no actor folder"))?,
        ),
    })
}

/// Decompiles the packages of `battle.lgp` and `magic.lgp` into `catalog/models/`, and the Limit banks into `catalog/limits/`.
///
/// Model folders take the names of the actor language.
pub fn decompile_all(vfs: &VFS, catalog: &Path) -> Result<()> {
    let folders = actor::package_folders(vfs)?;
    for package in packages(vfs) {
        let stem = package.stem();
        let descriptor =
            DescriptorFile::from_bytes(&vfs.get(path(&package.member(&Role::Descriptor)))?)
                .with_context(|| format!("descriptor of package {stem}"))?;
        let folder = package_folder(vfs, catalog, &package, &folders)?;
        for index in 0..descriptor.texture_count {
            let name = package.member(&Role::Texture(index));
            let (settings, png) = texture::render(&vfs.get(path(&name))?)
                .with_context(|| format!("texture {name}"))?;
            write(
                &folder,
                &format!("textures/t{index:02}.toml"),
                settings.as_bytes(),
            )?;
            write(&folder, &format!("textures/t{index:02}.png"), &png)?;
        }
        let mut meshes = Vec::new();
        for (index, joint) in descriptor.joints.iter().enumerate() {
            if joint.geometry > 0 {
                let index = u32::try_from(index)?;
                meshes.push((format!("parts/p{index:02}.mesh"), Role::Part(index)));
            }
        }
        for index in 0..descriptor.stage_mesh_count {
            meshes.push((format!("parts/p{index:02}.mesh"), Role::Part(index)));
        }
        for index in 0..descriptor.weapon_count {
            meshes.push((format!("weapons/w{index:02}.mesh"), Role::Weapon(index)));
        }
        for (file, role) in meshes {
            let name = package.member(&role);
            let mesh = MeshFile::from_bytes(&vfs.get(path(&name))?)?;
            let text = mesh::render(&mesh).with_context(|| format!("mesh {name}"))?;
            write(&folder, &file, text.as_bytes())?;
        }
        let mut clips = 0;
        if package.kind() != Kind::Stage {
            write(
                &folder,
                "skeleton.toml",
                skeleton::render(&descriptor).as_bytes(),
            )?;
            let bank = vfs.get(path(&package.member(&Role::Motion)))?;
            clips = write_clips(&folder, &bank, &format!("package {stem}"))?;
        }
        // The source holds only what the descriptor rules cannot derive; check that they match.
        let geometry: Vec<bool> = descriptor
            .joints
            .iter()
            .map(|joint| joint.geometry > 0)
            .collect();
        let derived = skeleton::descriptor(
            stem,
            &package.kind(),
            &Skeleton {
                base_motions: descriptor.base_motion_count,
                joints: descriptor
                    .joints
                    .iter()
                    .map(|joint| (joint.parent, joint.length))
                    .collect(),
            },
            &geometry,
            &Counts {
                stage_meshes: descriptor.stage_mesh_count,
                textures: descriptor.texture_count,
                weapons: descriptor.weapon_count,
                clips,
            },
        )?;
        let mut stock = descriptor.to_bytes()?;
        if let Some(word) = stock.get_mut(JOINT_ADDRESS..JOINT_ADDRESS + 4) {
            word.fill(0);
        }
        ensure!(
            stock == derived.to_bytes()?
                && descriptor
                    .joints
                    .iter()
                    .all(|joint| matches!(joint.geometry, 0 | 1)),
            "the descriptor of package {stem} does not follow the derivation rules"
        );
    }
    for stem in limit_banks(vfs) {
        let bank = vfs.get(path(&format!("{stem}.a00")))?;
        write_clips(
            &catalog.join("limits").join(&stem),
            &bank,
            &format!("Limit bank {stem}"),
        )?;
    }
    Ok(())
}

/// Returns the files of `folder` with a name `<prefix><nn>.<extension>`, by `nn`.
fn numbered(folder: &Path, prefix: &str, extension: &str) -> Result<BTreeMap<u32, PathBuf>> {
    let mut files = BTreeMap::new();
    if !folder.is_dir() {
        return Ok(files);
    }
    for entry in fs::read_dir(folder).with_context(|| format!("reading {}", folder.display()))? {
        let path = entry?.path();
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        let index = name
            .strip_suffix(&format!(".{extension}"))
            .and_then(|stem| stem.strip_prefix(prefix))
            .and_then(|digits| digits.parse::<u32>().ok());
        if let Some(index) = index {
            files.insert(index, path);
        }
    }
    Ok(files)
}

/// Compiles battle model packages and collects their problems.
struct Compilation<'a> {
    /// Output that receives the members.
    output: &'a mut Output,
    /// Files with problems.
    checked: Vec<CheckedFile>,
}

impl Compilation<'_> {
    /// Records a problem of a file without a source location.
    fn problem(&mut self, path: &Path, message: String) {
        self.diagnostic(path, Diagnostic::error(Code::Capacity, 0..0, message));
    }

    /// Records a diagnostic of a file.
    fn diagnostic(&mut self, path: &Path, diagnostic: Diagnostic) {
        let text = fs::read_to_string(path).unwrap_or_default();
        self.checked.push(CheckedFile {
            source: SourceFile::new(path.to_path_buf(), text),
            diagnostics: vec![diagnostic],
        });
    }

    /// Warns about the clips that `actor.basm` plays but the package does not have.
    ///
    /// Party models take clips 44 to 51 from the Limit bank of the active
    /// Limit, so they need no package clip.
    fn clip_references(&mut self, folder: &Path, kind: &Kind, clips: u32) {
        let path = folder.join("actor.basm");
        let Ok(text) = fs::read_to_string(&path) else {
            return;
        };
        let mut offset = 0;
        for line in text.split_inclusive('\n') {
            let code = line.split('#').next().unwrap_or_default();
            for (position, _) in code.match_indices("clip=anim_") {
                let start = position + "clip=anim_".len();
                let digits: String = code
                    .get(start..)
                    .unwrap_or_default()
                    .chars()
                    .take_while(char::is_ascii_digit)
                    .collect();
                let Ok(clip) = digits.parse::<u32>() else {
                    continue;
                };
                let limit_bank = *kind == Kind::Party && (44..=51).contains(&clip);
                if clip >= clips && !limit_bank {
                    let span = offset + position..offset + start + digits.len();
                    self.diagnostic(
                        &path,
                        Diagnostic::warning(
                            Code::Name,
                            span,
                            format!("the package has no clip `anim_{clip}`; it has {clips} clips"),
                        ),
                    );
                }
            }
            offset += line.len();
        }
    }

    /// Writes the member of `role` of a package.
    fn member(&mut self, package: &Package, role: Role, bytes: Vec<u8>) -> Result<()> {
        self.output.write(
            Path::new(package.archive()).join(package.member(&role)),
            bytes,
        )
    }

    /// Returns the indexes of `<prefix><nn>.<extension>` files, and reports them when they do not start at 0 without gaps or reach `limit`.
    fn sequence(
        &mut self,
        folder: &Path,
        prefix: &str,
        extension: &str,
        limit: u32,
    ) -> Result<BTreeMap<u32, PathBuf>> {
        let files = numbered(folder, prefix, extension)?;
        for (position, (index, path)) in files.iter().enumerate() {
            if *index != position as u32 {
                self.problem(
                    path,
                    format!("`{prefix}` files are numbered from 0 without gaps"),
                );
            } else if *index >= limit {
                self.problem(
                    path,
                    format!("a package has at most {limit} `{prefix}` files"),
                );
            }
        }
        Ok(files)
    }

    /// Compiles the meshes of `files` into the members of a role.
    fn meshes(
        &mut self,
        folder: &Path,
        prefix: &str,
        files: &BTreeMap<u32, PathBuf>,
        package: &Package,
        role: fn(u32) -> Role,
    ) -> Result<()> {
        for index in files.keys() {
            match load(folder, &format!("{prefix}{index:02}.mesh"))
                .and_then(|source| mesh::read(&source))
            {
                Ok(mesh) => self.member(package, role(*index), mesh.to_bytes()?)?,
                Err(file) => self.checked.push(file),
            }
        }
        Ok(())
    }

    /// Compiles a package folder: its descriptor, textures, meshes, weapons, and motion bank.
    fn package(&mut self, folder: &Path, package: &Package) -> Result<()> {
        let kind = package.kind();
        let stem = package.stem().to_string();
        let (max_textures, max_parts, max_weapons) = package.limits();
        let textures = folder.join("textures");
        let texture_files = self.sequence(&textures, "t", "toml", max_textures)?;
        for (index, path) in &texture_files {
            let name = format!("t{index:02}");
            let source = match load(&textures, &format!("{name}.toml")) {
                Ok(source) => source,
                Err(file) => {
                    self.checked.push(file);
                    continue;
                }
            };
            let png = textures.join(format!("{name}.png"));
            match fs::read(&png) {
                Ok(bytes) => match texture::read(&source, &bytes) {
                    Ok(texture) => self.member(package, Role::Texture(*index), texture)?,
                    Err(file) => self.checked.push(file),
                },
                Err(error) => self.problem(path, format!("cannot read {}: {error}", png.display())),
            }
        }
        let parts = folder.join("parts");
        let part_files = match kind {
            Kind::Stage => self.sequence(&parts, "p", "mesh", max_parts)?,
            _ => numbered(&parts, "p", "mesh")?,
        };
        self.meshes(&parts, "p", &part_files, package, Role::Part)?;
        let weapons = folder.join("weapons");
        let weapon_files = self.sequence(&weapons, "w", "mesh", max_weapons)?;
        self.meshes(&weapons, "w", &weapon_files, package, Role::Weapon)?;

        let mut skeleton = Skeleton {
            base_motions: 0,
            joints: Vec::new(),
        };
        let mut clips = 0;
        if kind != Kind::Stage {
            match load(folder, "skeleton.toml").and_then(|source| skeleton::read(&source)) {
                Ok(read) => skeleton = read,
                Err(file) => {
                    self.checked.push(file);
                    return Ok(());
                }
            }
            if let Some((index, path)) = part_files.iter().find(|(index, _)| {
                **index as usize >= skeleton.joints.len() || **index >= max_parts
            }) {
                self.problem(
                    path,
                    format!(
                        "part {index} has no joint slot; the skeleton has {} joints and the package at most {max_parts} parts",
                        skeleton.joints.len()
                    ),
                );
            }
            clips = match self.motions(&folder.join("clips"), &stem, u32::MAX)? {
                Some((count, bytes)) => {
                    self.member(package, Role::Motion, bytes)?;
                    count
                }
                None => 0,
            };
            self.clip_references(folder, &kind, clips);
            let slots = part_files
                .keys()
                .max()
                .map_or(0, |index| u64::from(*index) + 1);
            self.output.capacity(
                "battle model part slots",
                slots,
                u64::from(max_parts),
                &stem,
            );
        }
        self.output.capacity(
            "battle model textures",
            texture_files.len() as u64,
            u64::from(max_textures),
            &stem,
        );
        self.output.capacity(
            "battle model weapons",
            weapon_files.len() as u64,
            u64::from(max_weapons),
            &stem,
        );
        let geometry: Vec<bool> = (0..skeleton.joints.len() as u32)
            .map(|index| part_files.contains_key(&index))
            .collect();
        let counts = Counts {
            stage_meshes: match kind {
                Kind::Stage => part_files.len() as u32,
                _ => 0,
            },
            textures: texture_files.len() as u32,
            weapons: weapon_files.len() as u32,
            clips,
        };
        match skeleton::descriptor(&stem, &kind, &skeleton, &geometry, &counts) {
            Ok(descriptor) => self.member(package, Role::Descriptor, descriptor.to_bytes()?)?,
            Err(error) => self.problem(&folder.join("skeleton.toml"), format!("{error:#}")),
        }
        Ok(())
    }

    /// Compiles the clips of `folder` into a motion bank and returns the clip count and the bank; `None` when a clip has errors.
    ///
    /// A final frame can read past its record into the next record or past
    /// the end of the bank. The compiler decodes the written bank and reports
    /// each clip whose poses then differ from its source.
    fn motions(
        &mut self,
        folder: &Path,
        label: &str,
        slots: u32,
    ) -> Result<Option<(u32, Vec<u8>)>> {
        let files = self.sequence(folder, "anim_", "motion", slots)?;
        let mut records = Vec::with_capacity(files.len());
        let mut poses = Vec::with_capacity(files.len());
        for (index, path) in &files {
            match load(folder, &format!("anim_{index}.motion"))
                .and_then(|source| clip::read(&source))
            {
                Ok((record, frames)) => {
                    records.push(record);
                    poses.push((path.clone(), frames));
                }
                Err(file) => self.checked.push(file),
            }
        }
        if records.len() != files.len() {
            return Ok(None);
        }
        for (record, (path, _)) in records.iter().zip(&poses) {
            if record.joint_count > MAX_MOTION_JOINTS {
                self.problem(
                    path,
                    format!(
                        "the clip has {} joints; the decoder holds {MAX_MOTION_JOINTS}, the root included",
                        record.joint_count
                    ),
                );
            }
            self.output.capacity(
                "battle motion joints",
                u64::from(record.joint_count),
                u64::from(MAX_MOTION_JOINTS),
                label,
            );
        }
        let bytes = MotionBank { records }.to_bytes()?;
        let written = MotionBank::from_bytes(&bytes)?;
        for (record, (path, frames)) in written.records.iter().zip(&poses) {
            if matches!(record.payload, MotionPayload::Packed { .. })
                && record.decode().ok().as_ref() != Some(frames)
            {
                self.problem(
                    path,
                    "the final frame reads bytes after the clip, and those bytes no longer give the poses of the clip".to_string(),
                );
            }
        }
        Ok(Some((files.len() as u32, bytes)))
    }

    /// Compiles a stage folder: its record and its package members.
    fn stage(&mut self, folder: &Path) -> Result<()> {
        let source = match load(folder, "model.toml") {
            Ok(source) => source,
            Err(file) => {
                self.checked.push(file);
                return Ok(());
            }
        };
        let document = match parse(&source) {
            Ok(document) => document,
            Err(file) => {
                self.checked.push(file);
                return Ok(());
            }
        };
        let root = document.as_table();
        let mut reader = Reader::new();
        reader.known_keys(root, &["kind", "id", "stage"]);
        let kind = reader.string(root, "kind");
        if kind != "stage" {
            reader.error(root.get("kind"), root, "a stage needs `kind = \"stage\"`");
        }
        let index = reader.integer(root, "id", 0, i64::from(END_STAGE - FIRST_STAGE - 1)) as u16;
        let record = match root.get("stage").and_then(|item| item.as_table()) {
            Some(table) => {
                reader.known_keys(table, &["style", "partition"]);
                let name = reader.string(table, "style");
                let style = match style(&name) {
                    Some(style) => style,
                    None => {
                        reader.error(
                            table.get("style"),
                            table,
                            format!("`style` is one of {}", STYLES.join(", ")),
                        );
                        StageDrawStyle::ScrollingLayers
                    }
                };
                Some(StagePresentation {
                    style,
                    partition: reader.integer(table, "partition", 0, 255) as u8,
                    reserved: [0; 6],
                })
            }
            None => {
                reader.error(None, root, "a stage needs a `[stage]` table");
                None
            }
        };
        if let Some(file) = reader.finish(&source) {
            self.checked.push(file);
            return Ok(());
        }
        let package = Package::converted(FIRST_STAGE + index);
        if let Some(record) = record {
            self.member(&package, Role::Record, record.to_bytes().to_vec())?;
        }
        self.package(folder, &package)
    }

    /// Returns the package of a model folder, or `None` for a folder that no package owns.
    ///
    /// The actor language reports errors of the `model.toml` of models with streams.
    fn model_package(&mut self, folder: &Path) -> Result<Option<Package>> {
        let Ok(text) = fs::read_to_string(folder.join("model.toml")) else {
            return Ok(None);
        };
        let Ok(document) = Document::parse(text.as_str()) else {
            return Ok(None);
        };
        if document
            .as_item()
            .get("kind")
            .and_then(|item| item.as_str())
            != Some("knight")
        {
            return Ok(actor::package_stem(&document)
                .ok()
                .map(|stem| Package::from_stem(&stem)));
        }
        let source = match load(folder, "model.toml") {
            Ok(source) => source,
            Err(file) => {
                self.checked.push(file);
                return Ok(None);
            }
        };
        let document = match parse(&source) {
            Ok(document) => document,
            Err(file) => {
                self.checked.push(file);
                return Ok(None);
            }
        };
        let root = document.as_table();
        let mut reader = Reader::new();
        reader.known_keys(root, &["kind", "id"]);
        let index = reader.integer(root, "id", 1, 13);
        if let Some(file) = reader.finish(&source) {
            self.checked.push(file);
            return Ok(None);
        }
        Ok(Some(Package::from_stem(&format!("knight{index:02}"))))
    }
}

/// Returns the subfolders of `folder`, sorted; none when it does not exist.
fn subfolders(folder: &Path) -> Result<Vec<PathBuf>> {
    if !folder.is_dir() {
        return Ok(Vec::new());
    }
    let mut folders: Vec<PathBuf> = fs::read_dir(folder)
        .with_context(|| format!("reading {}", folder.display()))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.is_dir())
        .collect();
    folders.sort();
    Ok(folders)
}

/// Compiles `catalog/models/battle/`, `catalog/models/stage/`, and `catalog/limits/` into members of `battle/battle.lgp` and `battle/magic.lgp`.
///
/// Returns the diagnostics of every file that has any.
pub fn compile_all(catalog: &Path, output: &mut Output) -> Result<Vec<CheckedFile>> {
    let mut compilation = Compilation {
        output,
        checked: Vec::new(),
    };
    for folder in subfolders(&catalog.join("models/battle"))? {
        if let Some(package) = compilation.model_package(&folder)? {
            compilation.package(&folder, &package)?;
        }
    }
    for folder in subfolders(&catalog.join("models/stage"))? {
        compilation.stage(&folder)?;
    }
    for folder in subfolders(&catalog.join("limits"))? {
        let stem = folder
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        if let Some((_, bytes)) = compilation.motions(&folder.join("clips"), &stem, LIMIT_SLOTS)? {
            compilation
                .output
                .write(Path::new(MAGIC_ARCHIVE).join(format!("{stem}.a00")), bytes)?;
        }
    }
    Ok(compilation.checked)
}

/// Returns the byte offsets of the normalized address words of a role.
fn address_offsets(role: &Role) -> Vec<usize> {
    match role {
        Role::Descriptor => vec![JOINT_ADDRESS],
        Role::Texture(_) => vec![texture::PALETTE_ADDRESS, texture::PIXEL_ADDRESS],
        Role::Part(_) | Role::Weapon(_) => mesh::address_offsets(),
        Role::Record | Role::Motion => Vec::new(),
    }
}

/// Returns every role whose member a package can have, in member order.
fn roles(package: &Package) -> Vec<Role> {
    let (textures, parts, weapons) = package.limits();
    let mut roles = vec![Role::Descriptor, Role::Record];
    roles.extend((0..textures).map(Role::Texture));
    roles.extend((0..parts).map(Role::Part));
    roles.extend((0..weapons).map(Role::Weapon));
    roles.push(Role::Motion);
    roles
}

/// Decompiles every package and Limit bank into a scratch catalog, compiles it, and compares every member with the stock member.
///
/// The actor language rebuilds the actor members of the models.
pub fn rebuild_all(vfs: &VFS) -> Result<Report> {
    let scratch = env::temp_dir().join(format!("test2-battle-models-{}", process::id()));
    let _ = fs::remove_dir_all(&scratch);
    actor::decompile_all(vfs, &scratch)?;
    decompile_all(vfs, &scratch)?;
    let mut output = Output::new(None);
    let checked = compile_all(&scratch, &mut output)?;
    // The scratch folder holds only files that this run wrote.
    let _ = fs::remove_dir_all(&scratch);
    let mut report = Report::default();
    let error = checked.iter().find_map(|file| {
        file.diagnostics
            .iter()
            .find(|diagnostic| diagnostic.severity == Severity::Error)
            .map(|diagnostic| (file, diagnostic))
    });
    if let Some((file, diagnostic)) = error {
        let message = diagnostic.message.clone();
        report.units.push((
            file.source.path.display().to_string(),
            Outcome::Failed(format!("the source does not compile: {message}")),
        ));
    }
    let mut compiled: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for archive in [BATTLE_ARCHIVE, MAGIC_ARCHIVE] {
        compiled.extend(
            output
                .archives
                .remove(Path::new(archive))
                .unwrap_or_default(),
        );
    }
    let mut check = |name: String, role: Role, report: &mut Report| -> Result<()> {
        let stock = vfs.get(path(&name))?;
        let outcome = match compiled.remove(&name) {
            None => Outcome::Failed("the catalog does not produce this member".to_string()),
            Some(rebuilt) if matches!(role, Role::Motion) => motion_outcome(&stock, &rebuilt)?,
            Some(rebuilt) => compare(&stock, &rebuilt, &address_offsets(&role)),
        };
        report.units.push((name, outcome));
        Ok(())
    };
    for package in packages(vfs) {
        for role in roles(&package) {
            let name = package.member(&role);
            // Actor members belong to the actor language; stage records to this module.
            let actor_record = matches!(role, Role::Record) && package.kind() != Kind::Stage;
            if actor_record || !vfs.file_exists(path(&name)) {
                continue;
            }
            check(name, role, &mut report)?;
        }
    }
    for stem in limit_banks(vfs) {
        check(format!("{stem}.a00"), Role::Motion, &mut report)?;
    }
    for name in compiled.keys() {
        report.units.push((
            name.clone(),
            Outcome::Failed("the stock data has no such member".to_string()),
        ));
    }
    if report.units.is_empty() {
        bail!("the game data has no battle model packages");
    }
    Ok(report)
}

/// Returns the outcome of a rebuilt motion bank.
///
/// The bank may differ from the stock bank only in the two motion
/// normalizations: the first payload word of a packed record is its frame
/// count, and the stream bits after the last decoded frame that no record
/// reads are 0.
fn motion_outcome(stock: &[u8], rebuilt: &[u8]) -> Result<Outcome> {
    if stock == rebuilt {
        return Ok(Outcome::Identical);
    }
    let bank = MotionBank::from_bytes(stock)?;
    let (mask, streams) = MotionBank::read_mask(stock)?;
    let mut normalized = stock.to_vec();
    for (record, stream) in bank.records.iter().zip(&streams) {
        let Some(stream) = stream else {
            continue;
        };
        // The first payload word precedes the precision byte and the threshold word.
        let word = u16::try_from(record.frame_count)?.to_le_bytes();
        if let Some(target) = normalized.get_mut(stream.start - 5..stream.start - 3) {
            target.copy_from_slice(&word);
        }
        for bit in record.consumed_bits()?..8 * stream.length {
            let position = 8 * stream.start + bit;
            if mask.get(position).copied().unwrap_or(false) {
                continue;
            }
            if let Some(byte) = normalized.get_mut(position / 8) {
                *byte &= !(0x80 >> (position % 8));
            }
        }
    }
    Ok(match first_difference(&normalized, rebuilt) {
        None => Outcome::Normalized(
            "the first payload words are frame counts and the unread bits after the last frames are 0"
                .to_string(),
        ),
        Some(offset) => Outcome::Failed(format!("the rebuilt bank differs from byte {offset:#x}")),
    })
}
