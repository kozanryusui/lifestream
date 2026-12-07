//! Resolves world music selectors against the chosen map track table.
//!
//! The VM host checks each selection before queuing it. The audio owner uses
//! the same mapping when issuing backend playback commands.

use anyhow::{Context, Result};
use lifestream_state::WorldMusicProfile;
use lifestream_vm_world::host::presentation::MusicSelection;

/// Early surface music IDs for states 1 through 8.
const EARLY_TRACKS: [Option<u16>; 8] = [
    Some(0x0d),
    Some(0x33),
    Some(0x2f),
    Some(0x07),
    Some(0x2c),
    None,
    None,
    None,
];
/// Later surface music IDs for states 1 through 8.
const SURFACE_TRACKS: [Option<u16>; 8] = [
    Some(0x47),
    Some(0x33),
    Some(0x2f),
    Some(0x07),
    Some(0x2c),
    Some(0x46),
    Some(0x48),
    None,
];
/// Later surface music IDs with the early main theme (`0x0d`) for state 1.
const RESTORED_TRACKS: [Option<u16>; 8] = [
    Some(0x0d),
    Some(0x33),
    Some(0x2f),
    Some(0x07),
    Some(0x2c),
    Some(0x46),
    Some(0x48),
    None,
];
/// Underwater music IDs for states 1 through 8.
const UNDERWATER_TRACKS: [Option<u16>; 8] =
    [Some(0x55), None, None, Some(0x07), None, None, None, None];
/// Glacier music IDs for states 1 through 8.
const GLACIER_TRACKS: [Option<u16>; 8] =
    [Some(0x4d), None, None, Some(0x07), None, None, None, None];

/// Resolves a script music state against the selected track table.
pub(crate) fn track_for(
    profile: &WorldMusicProfile,
    state: &MusicSelection,
) -> Result<Option<u16>> {
    let tracks = match profile {
        WorldMusicProfile::EarlySurface => &EARLY_TRACKS,
        WorldMusicProfile::Surface => &SURFACE_TRACKS,
        WorldMusicProfile::RestoredSurface => &RESTORED_TRACKS,
        WorldMusicProfile::Underwater => &UNDERWATER_TRACKS,
        WorldMusicProfile::Glacier => &GLACIER_TRACKS,
    };
    Ok(match state {
        MusicSelection::Stop => None,
        MusicSelection::Primary => tracks[0],
        MusicSelection::Other { index } => *tracks
            .get(*index)
            .context("world music selection outside track table")?,
    })
}
