//! Writes and reads direct battle packages: `battle_files/<stem>/` folders for `ENEMYnnn.DAT` and `STAGEnn.DAT`.
//!
//! ```text
//! battle_files/<stem>/model.toml          kind, native file name, and [battle] or [stage]
//! battle_files/<stem>/actor.basm          enemy action and render streams
//! battle_files/<stem>/skeleton.toml       enemy joints: { parent, length }
//! battle_files/<stem>/parts/p<nn>.lmesh   mesh of enemy joint nn, or stage mesh nn
//! battle_files/<stem>/clips/anim_<n>.motion
//! battle_files/<stem>/texture.tim.toml, texture.tim.png
//! ```
//!
//! | `model.toml` key | Value |
//! | --- | --- |
//! | `kind` | `"direct_enemy"` or `"direct_stage"` |
//! | `native` | Native file name in `battle/`, case kept |
//! | `[battle]` | Enemy model settings, as in the actor language |
//! | `[stage]` | Stage `style` and `partition`, as for the split stages |
//! | `mesh_modes` | Stage meshes whose offset sets the render-request mode bit; default none |
//!
//! Enemy joint lengths are signed 16-bit native model units. The motion
//! clips are the packed payloads after the actor section, without record
//! headers; their joint count is the joint count plus the root.

use super::{lmesh, tim};
use crate::asset::battle_model::clip;
use crate::asset::battle_model::{style, style_name};
use crate::asset::reader::{load, parse, Reader};
use crate::diagnostic::{Code, Diagnostic};
use crate::lang::actor;
use crate::project::CheckedFile;
use crate::source::SourceFile;

use anyhow::{ensure, Context, Result};
use lifestream_formats::battle::{
    DirectFile, DirectJoint, DirectJoints, LmdMesh, PackedMotion, StagePresentation,
};
use lifestream_formats::{Parsable, TimFile};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs;
use std::path::Path;

/// Returns the source files of a direct package: paths relative to its folder, and bytes.
pub fn decompile(native: &str, bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>> {
    let file = DirectFile::from_bytes(bytes)?;
    let stage = native.to_ascii_lowercase().starts_with("stage");
    let count = file.sections.len();
    ensure!(count >= 3, "a direct package needs at least three sections");
    let texture = file
        .sections
        .last()
        .context("direct package has no sections")?;
    let tim_file = TimFile::from_section(texture)?;
    ensure!(
        tim_file.to_bytes()? == *texture,
        "the TIM texture does not write back unchanged"
    );
    let (tim_text, png) = tim::render(&tim_file)?;
    let mut files = vec![("texture.tim.toml".to_string(), tim_text.into_bytes())];
    if let Some(png) = png {
        files.push(("texture.tim.png".to_string(), png));
    }
    let mut settings = format!(
        "kind = \"{}\"\nnative = \"{native}\"\n",
        if stage {
            "direct_stage"
        } else {
            "direct_enemy"
        }
    );
    let check_mesh = |section: &[u8]| -> Result<LmdMesh> {
        let mesh = LmdMesh::from_bytes(section)?;
        ensure!(
            mesh.to_bytes()? == section,
            "the LMD mesh does not write back unchanged"
        );
        Ok(mesh)
    };
    if stage {
        let record = StagePresentation::from_bytes(file.sections.first().context("stage record")?)?;
        ensure!(
            record.reserved == [0; 6],
            "the stage record has nonzero bytes after the partition"
        );
        let modes: Vec<String> = file
            .modes
            .iter()
            .enumerate()
            .filter(|(index, mode)| **mode && *index > 0)
            .map(|(index, _)| (index - 1).to_string())
            .collect();
        ensure!(
            file.modes.first() == Some(&false),
            "the stage record offset sets the mode bit"
        );
        ensure!(
            file.modes.last() == Some(&false),
            "the texture offset sets the mode bit"
        );
        if !modes.is_empty() {
            let _ = writeln!(settings, "mesh_modes = [{}]", modes.join(", "));
        }
        let _ = write!(
            settings,
            "\n[stage]\nstyle = \"{}\"\npartition = {}\n",
            style_name(&record).context("the stage style is unknown")?,
            record.partition
        );
        for (index, section) in file.sections.iter().enumerate().take(count - 1).skip(1) {
            let mesh = check_mesh(section).with_context(|| format!("mesh section {index}"))?;
            files.push((
                format!("parts/p{:02}.lmesh", index - 1),
                lmesh::render(&mesh, false).into_bytes(),
            ));
        }
    } else {
        ensure!(
            file.modes.iter().all(|mode| !mode),
            "an enemy package offset sets the mode bit"
        );
        let joints_section = file.sections.first().context("joint table")?;
        let joints = DirectJoints::from_section(joints_section)?;
        ensure!(
            joints.to_section()? == *joints_section,
            "the joint table does not write back unchanged"
        );
        let mut skeleton = String::from("schema_version = 1\njoints = [\n");
        for (index, joint) in joints.joints.iter().enumerate() {
            let parent = joint.parent.map_or(-1, i32::from);
            let _ = writeln!(
                skeleton,
                "    {{ parent = {parent}, length = {} }},",
                joint.length
            );
            if let Some(mesh) = &joint.mesh {
                files.push((
                    format!("parts/p{index:02}.lmesh"),
                    lmesh::render(mesh, false).into_bytes(),
                ));
            }
        }
        skeleton.push_str("]\n");
        files.push(("skeleton.toml".to_string(), skeleton.into_bytes()));
        let (source, battle) =
            actor::decompile_enemy_member(file.sections.get(1).context("actor section")?)?;
        files.push(("actor.basm".to_string(), source.into_bytes()));
        settings.push_str(&battle);
        let joint_count = u32::try_from(joints.joints.len() + 1)?;
        for (slot, index) in (2..count - 1).enumerate() {
            let section = file.sections.get(index).context("motion section")?;
            let following: Vec<u8> = file
                .sections
                .iter()
                .skip(index + 1)
                .flatten()
                .copied()
                .collect();
            let record = PackedMotion::from_payload(joint_count, section, &following)
                .with_context(|| format!("motion section {index}"))?;
            let text =
                clip::render(&record, &[]).with_context(|| format!("motion section {index}"))?;
            files.push((format!("clips/anim_{slot}.motion"), text.into_bytes()));
        }
    }
    files.push(("model.toml".to_string(), settings.into_bytes()));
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

/// Returns the numbered files `<prefix><nn>.<extension>` of a folder by number.
fn numbered(folder: &Path, prefix: &str, extension: &str) -> Result<BTreeMap<usize, String>> {
    let mut files = BTreeMap::new();
    if !folder.is_dir() {
        return Ok(files);
    }
    for entry in fs::read_dir(folder)? {
        let name = entry?.file_name().to_string_lossy().to_string();
        let index = name
            .strip_suffix(&format!(".{extension}"))
            .and_then(|stem| stem.strip_prefix(prefix))
            .and_then(|digits| digits.parse::<usize>().ok());
        if let Some(index) = index {
            files.insert(index, name);
        }
    }
    Ok(files)
}

/// Returns the native file name and bytes of a direct package folder, or `None` with the files with problems.
pub fn compile(folder: &Path, checked: &mut Vec<CheckedFile>) -> Result<Option<(String, Vec<u8>)>> {
    let settings = match load(folder, "model.toml") {
        Ok(source) => source,
        Err(file) => {
            checked.push(file);
            return Ok(None);
        }
    };
    let document = match parse(&settings) {
        Ok(document) => document,
        Err(file) => {
            checked.push(file);
            return Ok(None);
        }
    };
    let root = document.as_table();
    let mut reader = Reader::new();
    reader.known_keys(root, &["kind", "native", "battle", "stage", "mesh_modes"]);
    let kind = reader.string(root, "kind");
    let native = reader.string(root, "native");
    let stage = match kind.as_str() {
        "direct_stage" => true,
        "direct_enemy" => false,
        _ => {
            reader.error(
                root.get("kind"),
                root,
                "`kind` is `direct_enemy` or `direct_stage`",
            );
            false
        }
    };
    let modes: Vec<usize> = reader
        .optional_list(root, "mesh_modes", 0, 255)
        .unwrap_or_default()
        .into_iter()
        .map(|value| value as usize)
        .collect();
    let record = match (stage, root.get("stage").and_then(|item| item.as_table())) {
        (true, Some(table)) => {
            reader.known_keys(table, &["style", "partition"]);
            let name = reader.string(table, "style");
            let partition = reader.integer(table, "partition", 0, 255) as u8;
            match style(&name) {
                Some(style) => Some(StagePresentation {
                    style,
                    partition,
                    reserved: [0; 6],
                }),
                None => {
                    reader.error(
                        table.get("style"),
                        table,
                        "`style` names a stage draw style",
                    );
                    None
                }
            }
        }
        (true, None) => {
            reader.error(None, root, "a direct stage needs a `[stage]` table");
            None
        }
        (false, _) => None,
    };
    if let Some(file) = reader.finish(&settings) {
        checked.push(file);
        return Ok(None);
    }
    let parts = folder.join("parts");
    let mut meshes = BTreeMap::new();
    for (index, name) in numbered(&parts, "p", "lmesh")? {
        match load(&parts, &name).and_then(|source| lmesh::read(&source)) {
            Ok((mesh, _)) => {
                meshes.insert(index, mesh);
            }
            Err(file) => checked.push(file),
        }
    }
    let texture_settings = match load(folder, "texture.tim.toml") {
        Ok(source) => source,
        Err(file) => {
            checked.push(file);
            return Ok(None);
        }
    };
    let png = fs::read(folder.join("texture.tim.png")).ok();
    let texture = match tim::read(&texture_settings, png.as_deref()) {
        Ok(texture) => texture.to_bytes()?,
        Err(file) => {
            checked.push(file);
            return Ok(None);
        }
    };
    let mut sections = Vec::new();
    let mut section_modes = Vec::new();
    if let Some(record) = record {
        sections.push(record.to_bytes().to_vec());
        section_modes.push(false);
        for (position, (index, mesh)) in meshes.into_iter().enumerate() {
            if index != position {
                checked.push(problem(
                    &parts,
                    "stage meshes are numbered from 0 without gaps".to_string(),
                ));
                return Ok(None);
            }
            sections.push(mesh.to_bytes()?);
            section_modes.push(modes.contains(&index));
        }
    } else if !stage {
        let skeleton = match load(folder, "skeleton.toml") {
            Ok(source) => source,
            Err(file) => {
                checked.push(file);
                return Ok(None);
            }
        };
        let joints = match read_joints(&skeleton, &mut meshes) {
            Ok(joints) => joints,
            Err(file) => {
                checked.push(file);
                return Ok(None);
            }
        };
        if let Some(index) = meshes.keys().next() {
            checked.push(problem(
                &parts.join(format!("p{index:02}.lmesh")),
                format!("part {index} has no joint"),
            ));
            return Ok(None);
        }
        let joint_count = u32::try_from(joints.joints.len() + 1)?;
        sections.push(joints.to_section()?);
        let (actor, mut files) = actor::compile_enemy_member(folder, root.get("battle"))?;
        checked.append(&mut files);
        let Some(actor) = actor else {
            return Ok(None);
        };
        sections.push(actor);
        let clips = folder.join("clips");
        for (position, (index, name)) in
            numbered(&clips, "anim_", "motion")?.into_iter().enumerate()
        {
            let path = clips.join(&name);
            if index != position {
                checked.push(problem(
                    &path,
                    "clips are numbered from 0 without gaps".to_string(),
                ));
                return Ok(None);
            }
            match load(&clips, &name).and_then(|source| clip::read(&source)) {
                Ok((record, _)) if record.joint_count == joint_count => {
                    sections.push(record.payload_bytes()?)
                }
                Ok((record, _)) => {
                    checked.push(problem(
                        &path,
                        format!("the clip has {} joints; the package has {joint_count}, the root included", record.joint_count),
                    ));
                    return Ok(None);
                }
                Err(file) => {
                    checked.push(file);
                    return Ok(None);
                }
            }
        }
        section_modes.resize(sections.len(), false);
    } else {
        return Ok(None);
    }
    sections.push(texture);
    section_modes.push(false);
    let file = DirectFile {
        sections,
        modes: section_modes,
    };
    Ok(Some((native, file.to_bytes()?)))
}

/// Returns the joint table of `skeleton.toml` with the meshes of `meshes`, which it removes.
fn read_joints(
    source: &SourceFile,
    meshes: &mut BTreeMap<usize, LmdMesh>,
) -> Result<DirectJoints, CheckedFile> {
    let document = parse(source)?;
    let root = document.as_table();
    let mut reader = Reader::new();
    reader.integer(root, "schema_version", 1, 1);
    reader.known_keys(root, &["schema_version", "joints"]);
    let mut joints = Vec::new();
    match root.get("joints").and_then(|item| item.as_array()) {
        Some(list) => {
            for (index, value) in list.iter().enumerate() {
                let table = value.as_inline_table();
                let parent = table
                    .and_then(|table| table.get("parent"))
                    .and_then(|value| value.as_integer());
                let length = table
                    .and_then(|table| table.get("length"))
                    .and_then(|value| value.as_integer());
                match (parent, length.and_then(|length| i16::try_from(length).ok())) {
                    (Some(parent), Some(length)) if parent == -1 || (0..index as i64).contains(&parent) => {
                        joints.push(DirectJoint {
                            parent: u16::try_from(parent).ok(),
                            length,
                            mesh: meshes.remove(&index),
                        });
                    }
                    _ => reader.error(
                        root.get("joints"),
                        root,
                        format!("joint {index} needs `{{ parent, length }}`: parent -1 or an earlier joint, and a 16-bit length"),
                    ),
                }
            }
        }
        None => reader.error(None, root, "`joints` needs a list of `{ parent, length }`"),
    }
    match reader.finish(source) {
        None => Ok(DirectJoints { joints }),
        Some(file) => Err(file),
    }
}
