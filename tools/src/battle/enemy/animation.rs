//! Coordinates motion-record and actor-stream inspection.

use super::motion::print_motion_record_summary;
use super::names::legacy_enemy_prefix;
use super::streams::print_actor_streams;

use anyhow::Result;
use lifestream_vfs::VFS;

/// Animation stream selection requested for an enemy package.
pub(super) enum AnimationSelection {
    /// Do not inspect actor animation streams.
    None,
    /// Print every stream listed by the skeleton stream table.
    All,
    /// Print the streams referenced by the selected formation's enemy actions.
    Streams {
        /// Actor animation stream ids from `scene.bin` action records.
        stream_ids: Vec<u8>,
    },
}
/// Prints actor animation stream data for a legacy split enemy package.
pub(super) fn print_animation_data(
    vfs: &VFS,
    enemy_id: u16,
    selection: &AnimationSelection,
) -> Result<()> {
    match selection {
        AnimationSelection::None => return Ok(()),
        AnimationSelection::All | AnimationSelection::Streams { .. } => {}
    }

    println!();
    println!("animation data:");
    let Some(prefix) = legacy_enemy_prefix(enemy_id)? else {
        println!("  present: no");
        println!("  reason: enemy id does not fit the two-letter legacy package prefix");
        return Ok(());
    };

    print_motion_record_summary(vfs, prefix.as_str())?;
    print_actor_streams(vfs, prefix.as_str(), selection)?;

    Ok(())
}
