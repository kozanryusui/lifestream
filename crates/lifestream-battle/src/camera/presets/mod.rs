//! Supplies the executable-resident preset camera scripts.
//!
//! The original executable keeps 103 eye and 103 focus scripts for camera id `-2`;
//! formation setup and actor opcode `0xb9` select them by preset index. The
//! scripts are typed tables in [`data`]. Entry offsets of the returned scripts
//! are instruction indices, used only in diagnostics.

mod data;

use anyhow::{Context, Result};
use lifestream_formats::battle::{CameraInstruction, CameraLane, CameraScript, CameraScriptEntry};

/// Returns the eye and focus scripts of preset `selector`, from 0 through 102.
pub(crate) fn scripts(selector: u8) -> Result<(CameraScript, CameraScript)> {
    let index = usize::from(selector);
    let eye = data::EYE
        .get(index)
        .context("camera preset exceeds its table")?;
    let focus = data::FOCUS
        .get(index)
        .context("camera preset exceeds its table")?;
    let script = |lane: CameraLane, instructions: &[CameraInstruction]| CameraScript {
        lane,
        entries: instructions
            .iter()
            .enumerate()
            .map(|(offset, instruction)| CameraScriptEntry {
                offset,
                opcode: None,
                instruction: instruction.clone(),
            })
            .collect(),
    };
    Ok((
        script(CameraLane::Eye, eye),
        script(CameraLane::Focus, focus),
    ))
}
