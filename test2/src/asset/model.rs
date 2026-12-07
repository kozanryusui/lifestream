//! Decompiles and compiles the field and world model families: skeletons,
//! parts, meshes, textures, and animations of `field/char.lgp` and
//! `wm/world_us.lgp`, and the textures of `field/flevel.lgp`.
//!
//! | Module | Content |
//! | --- | --- |
//! | [`skeleton`] | `skeleton.toml`: HRC skeletons |
//! | [`part`] | `<part>.toml`: RSD resource descriptors |
//! | [`mesh`] | `<part>.mesh`: P meshes |
//! | [`texture`] | `<stem>.toml` and `<stem>.png`: TEX textures |
//! | [`animation`] | `<stem>.anim`: A animations |
//!
//! # Catalog layout
//!
//! `<family>` is `field` or `world`, see [`Family`].
//!
//! ```text
//! models/<family>/<model>/model.toml       native HRC stem
//! models/<family>/<model>/skeleton.toml
//! models/<family>/<model>/parts/<part>.toml, <part>.mesh
//! models/<family>/<model>/textures/<stem>.toml, <stem>.png
//! parts/<family>/<stem>.toml, <stem>.mesh        parts of several models
//! textures/<family>/<stem>.toml, <stem>.png      textures of several models or of none
//! textures/flevel/<stem>.toml, <stem>.png        textures of field/flevel.lgp
//! animations/field/<stem>.anim
//! animations/world/<model>/<stem>.anim
//! ```
//!
//! Model folder names are readable. A field model takes the most common
//! model label of the fields that use the skeleton, without the field prefix
//! and `.char`; colliding names get `__<stem>`. A world model takes its name
//! in the world model registry. A part is named after its joint, with
//! `_<n>` when the joint has several parts. Textures and animations keep
//! their native stems, because the game data has no readable names for them.

pub mod animation;
pub mod mesh;
pub mod part;
pub mod skeleton;
pub mod texture;

use crate::asset::reader::load;
use crate::diagnostic::{Code, Diagnostic};
use crate::output::Output;
use crate::project::CheckedFile;
use crate::rebuild::{first_difference, Outcome, Report};
use crate::source::SourceFile;

use anyhow::{Context, Result};
use lifestream_formats::fld::FieldFile;
use lifestream_formats::world::model_registry;
use lifestream_formats::{
    AnimationFile, MapList, MeshFile, Parsable, ResourceFile, SkeletonFile, TextureFile,
};
use lifestream_vfs::{VFSPath, VFS};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::{env, process};
use toml_edit::DocumentMut;

/// Selects the model family that a decompilation, compilation, or rebuild covers.
pub struct Family {
    /// Catalog folder name below `models/`, `parts/`, `textures/`, and `animations/`.
    pub name: &'static str,
    /// Game data folder of the archive.
    pub folder: &'static str,
    /// Archive of the skeletons, parts, meshes, textures, and animations.
    pub archive: &'static str,
    /// Returns the model folder name of each skeleton stem.
    names: fn(&VFS, &BTreeMap<String, SkeletonFile>) -> Result<BTreeMap<String, String>>,
    /// Returns the model folder that holds the animation with a stem, if the family groups animations by model.
    clip_owner: fn(&str) -> Option<String>,
}

/// Selects the field models of `field/char.lgp` and the textures of `field/flevel.lgp`.
pub const FIELD: Family = Family {
    name: "field",
    folder: "field",
    archive: "char.lgp",
    names: field_names,
    clip_owner: |_| None,
};

/// Selects the world models and textures of `wm/world_us.lgp`.
pub const WORLD: Family = Family {
    name: "world",
    folder: "wm",
    archive: "world_us.lgp",
    names: registry_names,
    clip_owner: |stem| {
        model_registry::MODELS
            .iter()
            .find(|model| model.animations.iter().any(|clip| self::stem(clip) == stem))
            .map(|model| model.name.to_string())
    },
};

/// Native resources of a model family, by member name.
struct Members {
    /// Skeletons by stem.
    skeletons: BTreeMap<String, SkeletonFile>,
    /// Resource descriptors by stem.
    resources: BTreeMap<String, ResourceFile>,
    /// Meshes by stem.
    meshes: BTreeMap<String, MeshFile>,
    /// Textures of the family archive by stem.
    textures: BTreeMap<String, TextureFile>,
    /// Textures of `flevel.lgp` by stem.
    flevel_textures: BTreeMap<String, TextureFile>,
    /// Animations by stem.
    animations: BTreeMap<String, AnimationFile>,
}

/// Returns the stem of a member name.
fn stem(name: &str) -> String {
    name.rsplit_once('.')
        .map_or(name, |(stem, _)| stem)
        .to_lowercase()
}

/// Reads the model resources of a family from the game data.
fn read_members(vfs: &VFS, family: &Family) -> Result<Members> {
    let mut members = Members {
        skeletons: BTreeMap::new(),
        resources: BTreeMap::new(),
        meshes: BTreeMap::new(),
        textures: BTreeMap::new(),
        flevel_textures: BTreeMap::new(),
        animations: BTreeMap::new(),
    };
    let prefix = format!("ff7/data/{}/", family.folder);
    let mut paths: Vec<&VFSPath> = vfs
        .file_list()
        .filter(|path| path.as_str().starts_with(&prefix))
        .collect();
    paths.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    for path in paths {
        let archive = vfs
            .archive_of(path)
            .and_then(Path::file_name)
            .map(|name| name.to_string_lossy().to_lowercase());
        let key = stem(path.filename());
        let context = || format!("reading {}", path.as_str());
        let own = archive.as_deref() == Some(family.archive);
        match (
            own,
            archive.as_deref(),
            path.extension().to_lowercase().as_str(),
        ) {
            (true, _, "hrc") => {
                members
                    .skeletons
                    .insert(key, vfs.get_parsed(path).with_context(context)?);
            }
            (true, _, "rsd") => {
                members
                    .resources
                    .insert(key, vfs.get_parsed(path).with_context(context)?);
            }
            (true, _, "p") => {
                members
                    .meshes
                    .insert(key, vfs.get_parsed(path).with_context(context)?);
            }
            (true, _, "tex") => {
                members
                    .textures
                    .insert(key, vfs.get_parsed(path).with_context(context)?);
            }
            (false, Some("flevel.lgp"), "tex") => {
                members
                    .flevel_textures
                    .insert(key, vfs.get_parsed(path).with_context(context)?);
            }
            (true, _, "a") => {
                members
                    .animations
                    .insert(key, vfs.get_parsed(path).with_context(context)?);
            }
            _ => {}
        }
    }
    Ok(members)
}

/// Returns the readable field model name of each skeleton stem.
///
/// For each model record of the fields, the label without `.char` and the
/// field name prefix counts for its skeleton; the most common label wins,
/// ties go to the lexically first, and colliding names get `__<stem>`.
fn field_names(
    vfs: &VFS,
    skeletons: &BTreeMap<String, SkeletonFile>,
) -> Result<BTreeMap<String, String>> {
    let maplist = vfs.get_parsed::<MapList>(&VFSPath::from("ff7/data/field/maplist"))?;
    let mut counts: BTreeMap<String, BTreeMap<String, usize>> = BTreeMap::new();
    for field in &maplist.fields {
        let path = VFSPath::from(format!("ff7/data/field/{field}").as_str());
        if !vfs.file_exists(&path) {
            continue;
        }
        let file = FieldFile::from_compressed(&vfs.get(&path)?)
            .with_context(|| format!("field {field}"))?;
        for model in &file.models.models {
            let label = model.name.strip_suffix(".char").unwrap_or(&model.name);
            let label = label.strip_prefix(field.as_str()).unwrap_or(label);
            *counts
                .entry(stem(&model.hrc))
                .or_default()
                .entry(label.to_ascii_lowercase())
                .or_default() += 1;
        }
    }
    let mut chosen: BTreeMap<String, String> = BTreeMap::new();
    for key in skeletons.keys() {
        let name = counts
            .get(key)
            .and_then(|labels| {
                // The highest count wins; among equal counts the lexically first label.
                labels
                    .iter()
                    .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)))
                    .map(|(label, _)| label.clone())
            })
            .unwrap_or_else(|| key.clone());
        chosen.insert(key.clone(), name);
    }
    let mut uses: BTreeMap<String, usize> = BTreeMap::new();
    for name in chosen.values() {
        *uses.entry(name.clone()).or_default() += 1;
    }
    Ok(chosen
        .into_iter()
        .map(
            |(key, name)| match uses.get(&name).copied().unwrap_or(0) > 1 {
                true => (key.clone(), format!("{name}__{key}")),
                false => (key, name),
            },
        )
        .collect())
}

/// Returns the registry name of each world skeleton stem; skeletons outside the registry keep their stem.
fn registry_names(
    _vfs: &VFS,
    skeletons: &BTreeMap<String, SkeletonFile>,
) -> Result<BTreeMap<String, String>> {
    Ok(skeletons
        .keys()
        .map(|key| {
            let name = model_registry::MODELS
                .iter()
                .find(|model| stem(model.skeleton) == *key)
                .map_or_else(|| key.clone(), |model| model.name.to_string());
            (key.clone(), name)
        })
        .collect())
}

/// Writes a file below `root`, creating its folder.
fn write(root: &Path, path: &Path, bytes: &[u8]) -> Result<()> {
    let target = root.join(path);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&target, bytes).with_context(|| format!("writing {}", target.display()))
}

/// Writes the settings and PNG of a texture into `folder`.
fn write_texture(root: &Path, folder: &Path, key: &str, texture: &TextureFile) -> Result<()> {
    let (settings, png) =
        texture::render(&texture.to_bytes()?).with_context(|| format!("texture {key}"))?;
    write(
        root,
        &folder.join(format!("{key}.toml")),
        settings.as_bytes(),
    )?;
    write(root, &folder.join(format!("{key}.png")), &png)
}

/// Writes the settings and mesh of a part into `folder` under `name`.
fn write_part(
    root: &Path,
    folder: &Path,
    name: &str,
    key: &str,
    members: &Members,
    texture_refs: &dyn Fn(&str) -> String,
) -> Result<()> {
    let resource = members
        .resources
        .get(key)
        .with_context(|| format!("the RSD {key} is missing"))?;
    let part = part::parse_resource(resource).with_context(|| format!("part {key}"))?;
    let refs: Vec<String> = part
        .textures
        .iter()
        .map(|texture| texture_refs(texture))
        .collect();
    write(
        root,
        &folder.join(format!("{name}.toml")),
        part::render(key, &part, &refs).as_bytes(),
    )?;
    let mesh = members
        .meshes
        .get(&part.mesh)
        .with_context(|| format!("the mesh {} is missing", part.mesh))?;
    let text = mesh::render(mesh).with_context(|| format!("mesh {}", part.mesh))?;
    write(root, &folder.join(format!("{name}.mesh")), text.as_bytes())
}

/// Decompiles every model resource of a family into `catalog/`.
pub fn decompile_all(vfs: &VFS, catalog: &Path, family: &Family) -> Result<()> {
    let members = read_members(vfs, family)?;
    let names = (family.names)(vfs, &members.skeletons)?;
    let models = Path::new("models").join(family.name);
    let shared_parts = Path::new("parts").join(family.name);
    let shared_textures = Path::new("textures").join(family.name);
    // Owners of each part (skeletons) and of each texture (models, or "" for shared parts).
    let mut part_owners: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (key, skeleton) in &members.skeletons {
        for joint in &skeleton.joints {
            for part in &joint.parts {
                part_owners
                    .entry(part.to_lowercase())
                    .or_default()
                    .insert(key.clone());
            }
        }
    }
    let mut texture_owners: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (part, owners) in &part_owners {
        let Some(resource) = members.resources.get(part) else {
            continue;
        };
        let content = part::parse_resource(resource).with_context(|| format!("part {part}"))?;
        let owner = match owners.len() {
            1 => owners.iter().next().cloned().unwrap_or_default(),
            _ => String::new(),
        };
        for texture in content.textures {
            texture_owners
                .entry(texture)
                .or_default()
                .insert(owner.clone());
        }
    }
    let local_texture = |texture: &str| -> Option<String> {
        let owners = texture_owners.get(texture)?;
        match owners.len() {
            1 => owners
                .iter()
                .next()
                .filter(|owner| !owner.is_empty())
                .cloned(),
            _ => None,
        }
    };

    for (key, skeleton) in &members.skeletons {
        let name = names.get(key).cloned().unwrap_or_else(|| key.clone());
        let folder = models.join(&name);
        write(
            catalog,
            &folder.join("model.toml"),
            format!("schema_version = 1\nnative = \"{key}\"\n").as_bytes(),
        )?;
        let refs = |texture: &str| match local_texture(texture) {
            Some(_) => texture.to_string(),
            None => format!("@{texture}"),
        };
        let mut joint_refs = Vec::new();
        for joint in &skeleton.joints {
            let mut list = Vec::new();
            for (index, reference) in joint.parts.iter().enumerate() {
                let part_key = reference.to_lowercase();
                let shared = part_owners
                    .get(&part_key)
                    .is_some_and(|owners| owners.len() > 1);
                if shared {
                    list.push(format!("@{part_key}"));
                    continue;
                }
                let part_name = match joint.parts.len() {
                    1 => joint.name.clone(),
                    _ => format!("{}_{index}", joint.name),
                };
                write_part(
                    catalog,
                    &folder.join("parts"),
                    &part_name,
                    &part_key,
                    &members,
                    &refs,
                )?;
                list.push(part_name);
            }
            joint_refs.push(list);
        }
        let text =
            skeleton::render(skeleton, &joint_refs).with_context(|| format!("skeleton {key}"))?;
        write(catalog, &folder.join("skeleton.toml"), text.as_bytes())?;
    }
    for (part_key, owners) in &part_owners {
        if owners.len() > 1 {
            let refs = |texture: &str| format!("@{texture}");
            write_part(catalog, &shared_parts, part_key, part_key, &members, &refs)?;
        }
    }
    for (key, texture) in &members.textures {
        let folder = match local_texture(key) {
            Some(owner) => {
                let name = names.get(&owner).cloned().unwrap_or(owner);
                models.join(name).join("textures")
            }
            None => shared_textures.clone(),
        };
        write_texture(catalog, &folder, key, texture)?;
    }
    for (key, texture) in &members.flevel_textures {
        write_texture(catalog, Path::new("textures/flevel"), key, texture)?;
    }
    for (key, clip) in &members.animations {
        let text = animation::render(clip).with_context(|| format!("animation {key}"))?;
        let mut folder = Path::new("animations").join(family.name);
        if let Some(owner) = (family.clip_owner)(key) {
            folder.push(owner);
        }
        write(
            catalog,
            &folder.join(format!("{key}.anim")),
            text.as_bytes(),
        )?;
    }
    Ok(())
}

/// Returns the files of a folder with an extension, sorted; an empty list when the folder is missing.
fn files(folder: &Path, extension: &str) -> Result<Vec<PathBuf>> {
    if !folder.is_dir() {
        return Ok(Vec::new());
    }
    let mut paths: Vec<PathBuf> = fs::read_dir(folder)?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|found| found == extension))
        .collect();
    paths.sort();
    Ok(paths)
}

/// Returns the file stem of a path.
fn file_stem(path: &Path) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().to_string())
        .unwrap_or_default()
}

/// Collects the native members that a compilation produces, and the checked files with problems.
struct Compilation<'a> {
    /// Family of the compiled models.
    family: &'a Family,
    /// Members by archive path and member name.
    members: Vec<(PathBuf, Vec<u8>)>,
    /// Files with problems.
    checked: Vec<CheckedFile>,
    /// Texture references of the compiled parts: part file and the references of its slots.
    texture_refs: Vec<(PathBuf, Vec<String>)>,
}

impl Compilation<'_> {
    /// Records a member of an archive of the family folder.
    fn member(&mut self, archive: &str, name: String, bytes: Vec<u8>) {
        self.members.push((
            Path::new(self.family.folder).join(archive).join(name),
            bytes,
        ));
    }

    /// Records a problem of a file without a source location.
    fn problem(&mut self, path: &Path, message: String) {
        let text = fs::read_to_string(path).unwrap_or_default();
        self.checked.push(CheckedFile {
            source: SourceFile::new(path.to_path_buf(), text),
            diagnostics: vec![Diagnostic::error(Code::Name, 0..0, message)],
        });
    }

    /// Compiles the parts of `folder` and returns the native RSD stem of each part name.
    fn parts(&mut self, folder: &Path) -> Result<BTreeMap<String, String>> {
        let mut natives = BTreeMap::new();
        for path in files(folder, "toml")? {
            let name = file_stem(&path);
            let source = match load(folder, &format!("{name}.toml")) {
                Ok(source) => source,
                Err(file) => {
                    self.checked.push(file);
                    continue;
                }
            };
            let (native, content, refs) = match part::read(&source) {
                Ok(read) => read,
                Err(file) => {
                    self.checked.push(file);
                    continue;
                }
            };
            match load(folder, &format!("{name}.mesh")).and_then(|source| mesh::read(&source)) {
                Ok(mesh) => self.member(
                    self.family.archive,
                    format!("{}.p", content.mesh),
                    mesh.to_bytes()?,
                ),
                Err(file) => self.checked.push(file),
            }
            self.member(
                self.family.archive,
                format!("{native}.rsd"),
                part::build(&content).to_text().into_bytes(),
            );
            self.texture_refs.push((path.clone(), refs));
            natives.insert(name, native);
        }
        Ok(natives)
    }

    /// Compiles the textures of `folder` into members of `archive` in the family folder.
    fn textures(&mut self, folder: &Path, archive: &str) -> Result<()> {
        for path in files(folder, "toml")? {
            let name = file_stem(&path);
            let source = match load(folder, &format!("{name}.toml")) {
                Ok(source) => source,
                Err(file) => {
                    self.checked.push(file);
                    continue;
                }
            };
            let png = folder.join(format!("{name}.png"));
            match fs::read(&png) {
                Ok(bytes) => match texture::read(&source, &bytes) {
                    Ok(texture) => self.member(archive, format!("{name}.tex"), texture),
                    Err(file) => self.checked.push(file),
                },
                Err(error) => {
                    self.problem(&path, format!("cannot read {}: {error}", png.display()))
                }
            }
        }
        Ok(())
    }
}

/// Compiles the model resources of a family in `catalog/` into members of
/// its archive, and for the field family of `field/flevel.lgp`.
///
/// Returns the diagnostics of every file that has any.
pub fn compile_all(
    catalog: &Path,
    output: &mut Output,
    family: &Family,
) -> Result<Vec<CheckedFile>> {
    let shared_folder = Path::new("textures").join(family.name);
    let mut compilation = Compilation {
        family,
        members: Vec::new(),
        checked: Vec::new(),
        texture_refs: Vec::new(),
    };
    let shared_textures: BTreeSet<String> = files(&catalog.join(&shared_folder), "toml")?
        .iter()
        .map(|path| file_stem(path))
        .collect();
    let shared_parts = compilation.parts(&catalog.join("parts").join(family.name))?;
    let shared_refs: Vec<(PathBuf, Vec<String>)> = compilation.texture_refs.clone();
    for (path, refs) in shared_refs {
        let missing: Vec<&str> = refs
            .iter()
            .filter(|reference| {
                reference
                    .strip_prefix('@')
                    .is_none_or(|shared| !shared_textures.contains(shared))
            })
            .map(String::as_str)
            .collect();
        if !missing.is_empty() {
            compilation.problem(
                &path,
                format!(
                    "a shared part can only use shared textures; missing {}",
                    missing.join(", ")
                ),
            );
        }
    }
    let models = catalog.join("models").join(family.name);
    let mut folders: Vec<PathBuf> = match models.is_dir() {
        true => fs::read_dir(&models)?
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.is_dir())
            .collect(),
        false => Vec::new(),
    };
    folders.sort();
    for folder in folders {
        let settings = folder.join("model.toml");
        let native = fs::read_to_string(&settings)
            .ok()
            .and_then(|text| text.parse::<DocumentMut>().ok())
            .and_then(|document| {
                document
                    .get("native")
                    .and_then(|item| item.as_str())
                    .map(str::to_string)
            });
        let Some(native) = native else {
            compilation.problem(
                &settings,
                "`model.toml` needs `native`, the HRC stem".to_string(),
            );
            continue;
        };
        let first_part = compilation.texture_refs.len();
        let local_parts = compilation.parts(&folder.join("parts"))?;
        compilation.textures(&folder.join("textures"), family.archive)?;
        let local_textures: BTreeSet<String> = files(&folder.join("textures"), "toml")?
            .iter()
            .map(|path| file_stem(path))
            .collect();
        let parts: Vec<(PathBuf, Vec<String>)> = compilation
            .texture_refs
            .get(first_part..)
            .unwrap_or_default()
            .to_vec();
        for (path, refs) in parts {
            let missing: Vec<&String> = refs
                .iter()
                .filter(|reference| match reference.strip_prefix('@') {
                    Some(shared) => !shared_textures.contains(shared),
                    None => !local_textures.contains(reference.as_str()),
                })
                .collect();
            if !missing.is_empty() {
                let names: Vec<&str> = missing.iter().map(|name| name.as_str()).collect();
                compilation.problem(&path, format!("no texture file for {}", names.join(", ")));
            }
        }
        let source = match load(&folder, "skeleton.toml") {
            Ok(source) => source,
            Err(file) => {
                compilation.checked.push(file);
                continue;
            }
        };
        let mut skeleton = match skeleton::read(&source) {
            Ok(skeleton) => skeleton,
            Err(file) => {
                compilation.checked.push(file);
                continue;
            }
        };
        let mut missing = Vec::new();
        for joint in &mut skeleton.joints {
            for reference in &mut joint.parts {
                let native = match reference.strip_prefix('@') {
                    Some(shared) => shared_parts
                        .contains_key(shared)
                        .then(|| shared.to_string()),
                    None => local_parts.get(reference.as_str()).cloned(),
                };
                match native {
                    Some(native) => *reference = native.to_uppercase(),
                    None => missing.push(reference.clone()),
                }
            }
        }
        if !missing.is_empty() {
            compilation.problem(
                &source.path,
                format!("no part file for {}", missing.join(", ")),
            );
            continue;
        }
        compilation.member(
            family.archive,
            format!("{native}.hrc"),
            skeleton.to_text().into_bytes(),
        );
    }
    compilation.textures(&catalog.join(&shared_folder), family.archive)?;
    compilation.textures(&catalog.join("textures/flevel"), "flevel.lgp")?;
    let clips = catalog.join("animations").join(family.name);
    let mut clip_folders = vec![clips.clone()];
    if clips.is_dir() {
        let mut owners: Vec<PathBuf> = fs::read_dir(&clips)?
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.is_dir())
            .collect();
        owners.sort();
        clip_folders.extend(owners);
    }
    for folder in clip_folders {
        for path in files(&folder, "anim")? {
            let name = file_stem(&path);
            match load(&folder, &format!("{name}.anim")).and_then(|source| animation::read(&source))
            {
                Ok(clip) => {
                    compilation.member(family.archive, format!("{name}.a"), clip.to_bytes()?)
                }
                Err(file) => compilation.checked.push(file),
            }
        }
    }
    let mut long_names = Vec::new();
    for (path, bytes) in &compilation.members {
        record_capacities(path, bytes, output)?;
        if path
            .file_name()
            .is_some_and(|name| name.len() > MAX_MEMBER_NAME)
        {
            long_names.push(path.clone());
        }
    }
    for path in long_names {
        compilation.problem(
            &path,
            format!("the member name is longer than {MAX_MEMBER_NAME} bytes"),
        );
    }
    for (path, bytes) in compilation.members {
        output.write(path, bytes)?;
    }
    Ok(compilation.checked)
}

/// Skeletons and animations of a catalog, for the reference checks of field models.
pub struct ModelIndex {
    /// Bone count of each skeleton, by native HRC stem.
    pub bones: BTreeMap<String, usize>,
    /// Joint count of each animation, by native stem.
    pub joints: BTreeMap<String, usize>,
}

/// Returns the skeletons and animations of `catalog/`, or `None` when the
/// catalog has no field models; the archives then keep the stock members.
pub fn index(catalog: &Path) -> Result<Option<ModelIndex>> {
    let models = catalog.join("models/field");
    if !models.is_dir() {
        return Ok(None);
    }
    let mut index = ModelIndex {
        bones: BTreeMap::new(),
        joints: BTreeMap::new(),
    };
    for entry in fs::read_dir(&models)? {
        let folder = entry?.path();
        let native = fs::read_to_string(folder.join("model.toml"))
            .ok()
            .and_then(|text| text.parse::<DocumentMut>().ok())
            .and_then(|document| {
                document
                    .get("native")
                    .and_then(|item| item.as_str())
                    .map(str::to_string)
            });
        let skeleton = load(&folder, "skeleton.toml")
            .ok()
            .and_then(|source| skeleton::read(&source).ok());
        if let (Some(native), Some(skeleton)) = (native, skeleton) {
            index.bones.insert(native, skeleton.declared_bones as usize);
        }
    }
    let clips = catalog.join("animations/field");
    for path in files(&clips, "anim")? {
        let joints = fs::read_to_string(&path)?
            .lines()
            .find_map(|line| line.strip_prefix("joints "))
            .and_then(|count| count.trim().parse().ok())
            .unwrap_or(0);
        index.joints.insert(file_stem(&path), joints);
    }
    Ok(Some(index))
}

/// Longest LGP member name that the game's runtime lookup keeps, in bytes.
const MAX_MEMBER_NAME: usize = 15;

/// Records the capacity use of a compiled member in `output`.
fn record_capacities(path: &Path, bytes: &[u8], output: &mut Output) -> Result<()> {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default();
    match name.rsplit_once('.').map(|(_, extension)| extension) {
        Some("hrc") => {
            let skeleton = SkeletonFile::parse(&String::from_utf8_lossy(bytes))?;
            // Hierarchy indexes are signed 16-bit values.
            output.capacity(
                "skeleton joints",
                skeleton.joints.len() as u64,
                32_768,
                &name,
            );
            let parts = skeleton
                .joints
                .iter()
                .map(|joint| joint.parts.len())
                .max()
                .unwrap_or(0);
            output.capacity("parts of a joint", parts as u64, u64::from(u16::MAX), &name);
        }
        Some("p") => {
            let mesh = MeshFile::from_bytes(bytes)?;
            let vertices = mesh
                .groups
                .iter()
                .map(|group| group.vertex_count)
                .max()
                .unwrap_or(0);
            // Triangle vertex indexes are 16-bit values local to their group.
            output.capacity(
                "vertices of a mesh group",
                u64::from(vertices),
                65_536,
                &name,
            );
        }
        Some("a") => {
            let clip = AnimationFile::from_bytes(bytes)?;
            let frame = 24 + 12 * u64::from(clip.joint_count);
            // The frame payload size must stay within signed 32 bits.
            output.capacity(
                "animation frames",
                clip.frames.len() as u64,
                i32::MAX as u64 / frame,
                &name,
            );
        }
        _ => {}
    }
    Ok(())
}

/// Returns the byte offsets of the normalized address words of a member.
fn address_offsets(name: &str) -> Vec<usize> {
    match name.rsplit_once('.').map(|(_, extension)| extension) {
        Some("p") => mesh::address_offsets(),
        Some("tex") => vec![texture::PALETTE_ADDRESS, texture::PIXEL_ADDRESS],
        Some("a") => vec![animation::FRAME_ADDRESSES, animation::FRAME_ADDRESSES + 4],
        _ => Vec::new(),
    }
}

/// Decompiles every model resource of a family into a scratch catalog,
/// compiles it, and compares every member with the stock member.
pub fn rebuild_all(vfs: &VFS, family: &Family) -> Result<Report> {
    let scratch = env::temp_dir().join(format!("test2-{}-models-{}", family.name, process::id()));
    let _ = fs::remove_dir_all(&scratch);
    decompile_all(vfs, &scratch, family)?;
    let mut output = Output::new(None);
    let checked = compile_all(&scratch, &mut output, family)?;
    // The scratch folder holds only files that this run wrote.
    let _ = fs::remove_dir_all(&scratch);
    let mut report = Report::default();
    if let Some(file) = checked.first() {
        let message = file
            .diagnostics
            .first()
            .map_or(String::new(), |diagnostic| diagnostic.message.clone());
        report.units.push((
            file.source.path.display().to_string(),
            Outcome::Failed(format!("the source does not compile: {message}")),
        ));
    }
    let mut compiled: BTreeMap<String, &Vec<u8>> = BTreeMap::new();
    for archive in output.archives.values() {
        for (name, bytes) in archive {
            compiled.insert(name.clone(), bytes);
        }
    }
    let prefix = format!("ff7/data/{}/", family.folder);
    let mut paths: Vec<&VFSPath> = vfs
        .file_list()
        .filter(|path| {
            path.as_str().starts_with(&prefix)
                && matches!(
                    path.extension().to_lowercase().as_str(),
                    "hrc" | "rsd" | "p" | "tex" | "a"
                )
        })
        .collect();
    paths.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    for path in paths {
        let name = path.filename().to_lowercase();
        let stock = vfs.get(path)?;
        let outcome = match compiled.remove(&name) {
            None => Outcome::Failed("the catalog does not produce this member".to_string()),
            Some(rebuilt) => compare(&stock, rebuilt, &address_offsets(&name)),
        };
        report.units.push((name, outcome));
    }
    for name in compiled.keys() {
        report.units.push((
            name.clone(),
            Outcome::Failed("the stock data has no such member".to_string()),
        ));
    }
    Ok(report)
}

/// Returns the outcome of a rebuild whose only allowed difference is zeroed address words.
pub fn compare(stock: &[u8], rebuilt: &[u8], addresses: &[usize]) -> Outcome {
    let mut masked = stock.to_vec();
    for offset in addresses {
        if let Some(word) = masked.get_mut(*offset..offset + 4) {
            word.fill(0);
        }
    }
    match (
        first_difference(stock, rebuilt),
        first_difference(&masked, rebuilt),
    ) {
        (None, _) => Outcome::Identical,
        (Some(_), None) => Outcome::Normalized("stored memory addresses are 0".to_string()),
        (Some(_), Some(offset)) => {
            Outcome::Failed(format!("the rebuilt member differs from byte {offset:#x}"))
        }
    }
}
