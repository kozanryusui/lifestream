//! Validates source animation clips.
//!
//! Model loading uses these checks before converting native clip transforms.

use anyhow::{ensure, Result};
use lifestream_formats::{A, HRC};

/// Requires finite clip transforms and compatible articulated joint counts.
pub(super) fn check_animation(skeleton: &HRC, clip: &A) -> Result<()> {
    let root_only = skeleton.joints.len() == 1
        && skeleton
            .joints
            .first()
            .is_some_and(|joint| joint.name == "null" && joint.parent_name == "root");
    let count = if root_only { 0 } else { skeleton.joints.len() };
    ensure!(
        usize::try_from(clip.joint_count)? == count,
        "animation joint count differs from skeleton"
    );
    ensure!(!clip.frames.is_empty(), "animation has no frames");
    let mut order = clip.rotation_order;
    order.sort();
    ensure!(
        order == [0, 1, 2],
        "animation rotation order is not an axis permutation"
    );
    for frame in &clip.frames {
        let root = &frame.root_joint_translation;
        ensure!(
            [root.x, root.y, root.z].iter().all(|v| v.is_finite()),
            "nonfinite animation root translation"
        );
        for rotation in frame
            .joint_rotations
            .iter()
            .chain([&frame.root_joint_rotation])
        {
            ensure!(
                [rotation.a, rotation.b, rotation.c]
                    .iter()
                    .all(|v| v.is_finite()),
                "nonfinite animation rotation"
            );
        }
    }
    Ok(())
}
