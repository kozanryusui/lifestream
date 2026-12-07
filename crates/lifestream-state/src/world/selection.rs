//! Names the resource choices retained when a world scene is created.
//!
//! The engine resolves these choices from story memory and arrival context.
//! Autosaves retain the chosen values for position resumes, where current story
//! memory may differ from the memory used at scene entry.

use super::snapshot::WorldMapKind;

use serde::{Deserialize, Serialize};

/// Selects the Highwind model resource used by a surface scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HighwindModel {
    /// The `highwind` resource.
    Original,
    /// The `highwind02` resource.
    Alternate,
}

/// Selects the track table used by world music requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorldMusicProfile {
    /// Early surface track table.
    EarlySurface,
    /// Later surface track table.
    Surface,
    /// Later surface track table with the early main theme as its first
    /// state, for games that keep the early world music at a later moment.
    RestoredSurface,
    /// Underwater track table.
    Underwater,
    /// Great Glacier track table.
    Glacier,
}

/// Selects the expanded navigation image shown outside the Glacier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorldMapArtwork {
    /// The `midlmap` image.
    Original,
    /// The `midlmap2` image.
    Updated,
}

/// Retains the choices made when a world scene starts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldResourceSelection {
    /// Terrain and event family selected for the scene.
    pub family: WorldMapKind,
    /// Highwind appearance selected when the scene starts.
    pub highwind: HighwindModel,
    /// Music track table used by script requests.
    pub music: WorldMusicProfile,
    /// Expanded navigation artwork, absent in the Great Glacier.
    pub map_artwork: Option<WorldMapArtwork>,
}
