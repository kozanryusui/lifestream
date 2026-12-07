//! Builds the HRC consumer view from the lossless text layer and validates the parent graph.
//!
//! Comments and blank lines stay in [`SkeletonFile`]. Counts, unique names,
//! and acyclic parent links are required before returning a skeleton.

use super::{Joint, ParentJoint, SkeletonFile, HRC};

use anyhow::{anyhow, ensure, Context, Result};
use nom::combinator::all_consuming;
use nom::number::complete::float;
use nom::{IResult, Parser};
use std::collections::HashMap;

/// Parses skeleton headers and four-line joint records, then validates their graph.
pub(super) fn parse_skeleton(source: &str) -> Result<HRC> {
    from_file(&SkeletonFile::parse(source)?)
}

/// Validates the joints of a lossless skeleton file and links their parents.
pub(super) fn from_file(file: &SkeletonFile) -> Result<HRC> {
    // `:HEADER_BLOCK` counts the `:SKELETON` and `:BONES` lines.
    ensure!(
        file.header_blocks == 2,
        "HRC declares {} headers but contains 2",
        file.header_blocks
    );
    let name = file.name.clone();
    let expected = usize::try_from(file.declared_bones)?;
    ensure!(
        expected == file.joints.len() || (expected == 0 && file.joints.len() == 1),
        "HRC declares {expected} joints but contains {}",
        file.joints.len()
    );
    let mut joints = Vec::with_capacity(expected);
    for record in &file.joints {
        let parsed: IResult<&str, f32> = all_consuming(float).parse(record.length.as_str());
        let (_, size) = parsed.map_err(|error| anyhow!("invalid HRC joint length: {error}"))?;
        ensure!(size.is_finite(), "HRC joint length must be finite");
        joints.push(Joint {
            name: record.name.clone(),
            parent_name: record.parent.clone(),
            size,
            parent_joint: ParentJoint::Root,
            rsds: record.parts.clone(),
        });
    }
    // Static skeletons such as ateb.hrc declare no bones but retain a null root attachment.
    if expected == 0 && !joints.is_empty() {
        ensure!(
            joints
                .iter()
                .all(|joint| joint.name == "null" && joint.parent_name == "root"),
            "zero-bone HRC may only contain a null root attachment"
        );
    }
    let mut indices = HashMap::new();
    for (index, joint) in joints.iter().enumerate() {
        ensure!(
            joint.name != "root",
            "HRC joint uses reserved implicit-root name"
        );
        ensure!(
            indices.insert(joint.name.clone(), index).is_none(),
            "duplicate HRC joint {}",
            joint.name
        );
    }
    for joint in &mut joints {
        if joint.parent_name != "root" {
            let index = indices.get(&joint.parent_name).with_context(|| {
                format!(
                    "unknown HRC parent {} for {}",
                    joint.parent_name, joint.name
                )
            })?;
            joint.parent_joint = ParentJoint::Joint(*index);
        }
    }
    for start in 0..joints.len() {
        let mut current = Some(start);
        // A valid chain reaches the implicit root within the number of defined joints.
        for _ in 0..joints.len() {
            let Some(index) = current else {
                break;
            };
            let joint = joints
                .get(index)
                .context("HRC parent index is outside its joint table")?;
            current = match joint.parent_joint {
                ParentJoint::Root => None,
                ParentJoint::Joint(parent) => Some(parent),
            };
        }
        ensure!(
            current.is_none(),
            "HRC parent cycle reaches joint index {start}"
        );
    }
    Ok(HRC { name, joints })
}
