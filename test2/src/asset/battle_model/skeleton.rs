//! Writes and reads `skeleton.toml` of a battle model, and derives the package descriptor.
//!
//! | Key | Value |
//! | --- | --- |
//! | `base_motions` | Motion slots of the base bank; the clips after them are the additional slots |
//! | `joints` | Joints in order: `{ parent, length }`, with `parent = -1` for a root or the index of an earlier joint, and the bone length in native model units |
//!
//! The descriptor words that the source does not hold derive from the
//! package kind and the files of the package folder:
//!
//! | Word | Value |
//! | --- | --- |
//! | Class | 0 enemy, effect, and Knights model; 1 stage; 2 party |
//! | Stream and part flags | Stream flag 1, 0 for the Knights models, which have no actor streams; part flag 1 for models, 0 for stages |
//! | Counts | Joints, stage meshes, textures, weapons, and additional clips from the lists and files |
//! | Geometry flag of a joint | 1 when `parts/p<nn>.mesh` exists for joint `nn` |
//! | Count-like word | 0 for stages and the party packages `rs`, `sj`, `sk`, `sl`, `sm`; `base_motions + 2` otherwise |
//! | Joint address | 0; the loader replaces it |

use crate::asset::model::animation::{float_text, parse_float};
use crate::asset::reader::{parse, Reader};
use crate::project::CheckedFile;
use crate::source::SourceFile;

use anyhow::{ensure, Result};
use lifestream_formats::battle::{DescriptorFile, JointRecord};
use std::fmt::Write;

/// Party packages whose count-like descriptor word is 0 instead of `base_motions + 2`.
const ZERO_COUNT_WORD: [&str; 5] = ["rs", "sj", "sk", "sl", "sm"];

/// Kind of a battle model package.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// An enemy model, packages 0 to 369.
    Enemy,
    /// A stage, packages 370 to 459.
    Stage,
    /// A party model, packages 460 to 480.
    Party,
    /// A model of `magic.lgp` that effects load by name, with actor streams.
    Effect,
    /// A Knights of the Round model of `magic.lgp`, without actor streams.
    Knight,
}

/// Skeleton of a battle model: the source part of its descriptor.
pub struct Skeleton {
    /// Base motion slot count.
    pub base_motions: u32,
    /// Parent index and bone length of each joint; -1 is a root.
    pub joints: Vec<(i32, f32)>,
}

/// Counts of a package folder that the descriptor holds.
pub struct Counts {
    /// Stage mesh members.
    pub stage_meshes: u32,
    /// Texture members.
    pub textures: u32,
    /// Weapon mesh members.
    pub weapons: u32,
    /// Motion clips.
    pub clips: u32,
}

/// Returns the descriptor of a package.
///
/// `geometry` says for each joint whether it has a part mesh. Fails when the
/// clips are fewer than the base motion slots.
pub fn descriptor(
    stem: &str,
    kind: &Kind,
    skeleton: &Skeleton,
    geometry: &[bool],
    counts: &Counts,
) -> Result<DescriptorFile> {
    let additional = counts
        .clips
        .checked_sub(skeleton.base_motions)
        .filter(|_| *kind != Kind::Stage || counts.clips == 0);
    ensure!(
        additional.is_some(),
        "the package has {} clips, fewer than its {} base motion slots",
        counts.clips,
        skeleton.base_motions
    );
    let count_word = match (kind, ZERO_COUNT_WORD.contains(&stem)) {
        (Kind::Stage, _) | (_, true) => 0,
        _ => skeleton.base_motions + 2,
    };
    Ok(DescriptorFile {
        class: match kind {
            Kind::Enemy | Kind::Effect | Kind::Knight => 0,
            Kind::Stage => 1,
            Kind::Party => 2,
        },
        scripts: u32::from(*kind != Kind::Knight),
        actor_parts: u32::from(*kind != Kind::Stage),
        unused_10: 0,
        stage_mesh_count: counts.stage_meshes,
        texture_count: counts.textures,
        base_motion_count: skeleton.base_motions,
        unused_20: count_word,
        weapon_count: counts.weapons,
        additional_motion_count: additional.unwrap_or(0),
        unused_2c: 0,
        joint_address: 0,
        joints: skeleton
            .joints
            .iter()
            .enumerate()
            .map(|(index, (parent, length))| JointRecord {
                parent: *parent,
                length: *length,
                geometry: i32::from(geometry.get(index).copied().unwrap_or(false)),
            })
            .collect(),
    })
}

/// Returns the text of `skeleton.toml`.
pub fn render(file: &DescriptorFile) -> String {
    let mut out = String::from("schema_version = 1\n");
    let _ = writeln!(out, "base_motions = {}", file.base_motion_count);
    let _ = writeln!(out, "joints = [");
    for joint in &file.joints {
        let _ = writeln!(
            out,
            "    {{ parent = {}, length = {} }},",
            joint.parent,
            float_text(joint.length)
        );
    }
    let _ = writeln!(out, "]");
    out
}

/// Returns the skeleton of `skeleton.toml`.
pub fn read(source: &SourceFile) -> Result<Skeleton, CheckedFile> {
    let document = parse(source)?;
    let root = document.as_table();
    let mut reader = Reader::new();
    reader.integer(root, "schema_version", 1, 1);
    reader.known_keys(root, &["schema_version", "base_motions", "joints"]);
    let base_motions = reader.integer(root, "base_motions", 0, i64::from(u16::MAX)) as u32;
    let mut joints = Vec::new();
    let list = root.get("joints").and_then(|item| item.as_array());
    match list {
        Some(list) => {
            for (index, value) in list.iter().enumerate() {
                let joint = value.as_inline_table();
                let parent = joint
                    .and_then(|joint| joint.get("parent"))
                    .and_then(|value| value.as_integer());
                // Lengths are floats; a whole number can also be written as an integer.
                let length = joint
                    .and_then(|joint| joint.get("length"))
                    .and_then(|value| {
                        value
                            .as_float()
                            .map(|float| float as f32)
                            .or_else(|| value.as_integer().map(|integer| integer as f32))
                            .or_else(|| value.as_str().and_then(parse_float))
                    });
                match (parent, length) {
                    (Some(parent), Some(length))
                        if parent == -1 || (0..index as i64).contains(&parent) =>
                    {
                        joints.push((parent as i32, length));
                    }
                    _ => reader.error(
                        root.get("joints"),
                        root,
                        format!(
                            "joint {index} needs `{{ parent, length }}`, with `parent` -1 or an earlier joint"
                        ),
                    ),
                }
            }
        }
        None => reader.error(None, root, "`joints` needs a list of `{ parent, length }`"),
    }
    match reader.finish(source) {
        None => Ok(Skeleton {
            base_motions,
            joints,
        }),
        Some(file) => Err(file),
    }
}
