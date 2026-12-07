//! Checks battle descriptors and their stage companion records.
//!
//! The scanner consumes production parsers and reports resource counts through
//! the compatibility tool. Battle paths constrain filename matching to the
//! model archive and its named effect packages. Descriptors, and the
//! textures and meshes of four-letter packages, must write back byte for byte.

use super::actor::inspect_streams;
use super::compare;
use super::report::CheckOutcome;

use anyhow::{ensure, Context, Result};
use lifestream_formats::battle::{
    ActorScriptLayout, ActorScripts, DescriptorFile, JointParent, ModelDescriptor,
    StagePresentation, StreamSlot,
};

use lifestream_formats::{MeshFile, Parsable, TextureFile, TEX};
use lifestream_vfs::{VFSPath, VFS};

/// Recognizes descriptor names for the battle model scan.
pub(super) fn matches_name(filename: &str) -> bool {
    ModelDescriptor::is_supported_file_name(filename)
}

/// Recognizes named descriptors by extension.
pub(super) fn matches_extension(extension: &str) -> bool {
    extension.eq_ignore_ascii_case("d")
}

/// Reports descriptor and companion failures to the compatibility summary.
pub(super) fn check(vfs: &VFS, path: &VFSPath) -> CheckOutcome {
    if !path.as_str().starts_with("ff7/data/battle/") {
        return CheckOutcome::Skipped;
    }
    match inspect(vfs, path) {
        Ok(()) => CheckOutcome::Passed,
        Err(error) => CheckOutcome::Failed(error),
    }
}

/// Returns the path of section `section` of the four-letter package of descriptor `source`.
fn member(source: &str, section: u32) -> Result<VFSPath> {
    let prefix = source.strip_suffix("aa").context("descriptor suffix")?;
    ensure!(section < 26 * 26, "section exceeds filename range");
    Ok(VFSPath::from(format!(
        "{prefix}{}{}",
        char::from(b'a' + u8::try_from(section / 26)?),
        char::from(b'a' + u8::try_from(section % 26)?)
    )))
}

/// Checks that the descriptor, textures, and meshes of a four-letter package write back byte for byte.
fn roundtrip_package(vfs: &VFS, path: &VFSPath, descriptor: &ModelDescriptor) -> Result<()> {
    let stock = vfs.get(path)?;
    compare(&stock, &DescriptorFile::from_bytes(&stock)?.to_bytes()?)?;
    let source = path.as_str();
    if !source.ends_with("aa") {
        return Ok(());
    }
    // Sections: `.Tnn` = 2 + nn, `.Pnn` = 12 + nn, `.Wnn` = 62 + nn.
    let mut members = Vec::new();
    for index in 0..descriptor.texture_count {
        members.push((member(source, 2 + index)?, true));
    }
    for (index, joint) in descriptor.joints.iter().enumerate() {
        if joint.has_geometry {
            members.push((member(source, 12 + u32::try_from(index)?)?, false));
        }
    }
    for index in 0..descriptor.stage_mesh_count {
        members.push((member(source, 12 + index)?, false));
    }
    for index in 0..descriptor.weapon_count {
        members.push((member(source, 62 + index)?, false));
    }
    for (member, texture) in members {
        let stock = vfs.get(&member)?;
        let written = match texture {
            true => TextureFile::from_bytes(&stock)?.to_bytes()?,
            false => MeshFile::from_bytes(&stock)?.to_bytes()?,
        };
        compare(&stock, &written).with_context(|| member.as_str().to_string())?;
    }
    Ok(())
}

/// Checks native joint forests and stage presentation when the package supplies stage meshes.
fn inspect(vfs: &VFS, path: &VFSPath) -> Result<()> {
    let descriptor = vfs.get_parsed::<ModelDescriptor>(path)?;
    roundtrip_package(vfs, path, &descriptor)?;
    let roots = descriptor
        .joints
        .iter()
        .filter(|joint| joint.parent == JointParent::Root)
        .count();
    println!(
        "{}: {} joints, {roots} roots, {} textures, {} base + {} additional motions",
        path.filename(),
        descriptor.joints.len(),
        descriptor.texture_count,
        descriptor.base_motion_count,
        descriptor.additional_motion_count
    );
    let source = path.as_str();
    for index in 0..descriptor.texture_count {
        let texture = if let Some(prefix) = source.strip_suffix(".d") {
            format!("{prefix}.t{index:02}")
        } else {
            let prefix = source.strip_suffix("aa").context("descriptor suffix")?;
            let section = index.checked_add(2).context("texture section overflow")?;
            ensure!(section < 26 * 26, "texture section exceeds filename range");
            format!(
                "{prefix}{}{}",
                char::from(b'a' + u8::try_from(section / 26)?),
                char::from(b'a' + u8::try_from(section % 26)?)
            )
        };
        let tex = vfs.get_parsed::<TEX>(&VFSPath::from(texture))?;
        ensure!(tex.width > 0 && tex.height > 0, "empty battle texture");
    }
    let companion = if let Some(prefix) = source.strip_suffix(".d") {
        format!("{prefix}.b")
    } else {
        let prefix = source.strip_suffix("aa").context("descriptor suffix")?;
        format!("{prefix}ab")
    };
    if descriptor.stage_mesh_count > 0 {
        let presentation = vfs.get_parsed::<StagePresentation>(&VFSPath::from(companion))?;
        println!(
            "  stage: {} meshes, {:?}, partition {}",
            descriptor.stage_mesh_count, presentation.style, presentation.partition
        );
    } else if descriptor.has_scripts {
        let name = path.filename();
        let layout = if name.ends_with(".d") {
            ActorScriptLayout::Auxiliary
        } else {
            let prefix = name.as_bytes().get(..2).context("model name prefix")?;
            let first = prefix.first().context("first model letter")?;
            let second = prefix.get(1).context("second model letter")?;
            let first = first
                .checked_sub(b'a')
                .context("first model letter range")?;
            let second = second
                .checked_sub(b'a')
                .context("second model letter range")?;
            let model_id = u16::from(first) * 26 + u16::from(second);
            match model_id {
                365..=369 => ActorScriptLayout::UnusedEnemyTail,
                460..=480 => ActorScriptLayout::Party,
                _ => ActorScriptLayout::Enemy,
            }
        };
        let bytes = vfs.get(VFSPath::from(companion))?;
        let scripts = ActorScripts::from_bytes(&bytes, &layout)?;
        let stats = inspect_streams(&scripts)?;
        println!(
            "  instructions: {} sites across {} entries",
            stats.instructions, stats.entries
        );
        let absent = scripts
            .streams
            .iter()
            .filter(|slot| **slot == StreamSlot::Absent)
            .count();
        let empty = scripts
            .streams
            .iter()
            .filter(|slot| **slot == StreamSlot::Empty)
            .count();
        println!(
            "  scripts: {layout:?}, {} slots, {absent} absent, {empty} empty",
            scripts.streams.len()
        );
    }
    Ok(())
}
