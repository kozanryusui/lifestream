//! Selects world resources from arrival context and persistent story inputs.
//!
//! Selection runs once before scene initialization. The selected appearance, music, and
//! artwork choices remain fixed for that scene even if story memory later changes.

use crate::audio::WorldEarlyMainTheme;
use crate::state::{WorldArrival, WorldMapKind};

use lifestream_state::{
    HighwindModel, WorldMapArtwork, WorldMusicProfile, WorldResourceSelection, WorldStory,
};

/// Resolves arrival and story branches before a world scene is created.
///
/// From game moment 1000 the surface plays the later main theme, unless
/// `early_main_theme` keeps the early one.
pub(crate) fn select(
    arrival: &WorldArrival,
    story: &WorldStory,
    early_main_theme: WorldEarlyMainTheme,
) -> WorldResourceSelection {
    let family = match arrival {
        WorldArrival::Resume { selection } => return selection.clone(),
        WorldArrival::Other { family } | WorldArrival::Return { family, .. } => *family,
        WorldArrival::FamilyTransition { family } => *family,
        WorldArrival::Field { destination } => match destination {
            0x1e | 0x1f | 0x2a | 0x38 => WorldMapKind::Underwater,
            0..0x3c => WorldMapKind::Surface,
            _ => WorldMapKind::Glacier,
        },
    };
    match family {
        WorldMapKind::Surface => WorldResourceSelection {
            family: WorldMapKind::Surface,
            highwind: if story.progress > 1619 {
                HighwindModel::Alternate
            } else {
                HighwindModel::Original
            },
            music: if story.progress < 1000 {
                WorldMusicProfile::EarlySurface
            } else if early_main_theme.enabled {
                WorldMusicProfile::RestoredSurface
            } else {
                WorldMusicProfile::Surface
            },
            map_artwork: Some(if story.progress < 1000 {
                WorldMapArtwork::Original
            } else {
                WorldMapArtwork::Updated
            }),
        },
        WorldMapKind::Underwater => WorldResourceSelection {
            family: WorldMapKind::Underwater,
            highwind: HighwindModel::Original,
            music: WorldMusicProfile::Underwater,
            map_artwork: Some(WorldMapArtwork::Original),
        },
        WorldMapKind::Glacier => WorldResourceSelection {
            family: WorldMapKind::Glacier,
            highwind: HighwindModel::Original,
            music: WorldMusicProfile::Glacier,
            map_artwork: None,
        },
    }
}
