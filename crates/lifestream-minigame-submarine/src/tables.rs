//! Defines the types of the submarine tables in [`crate::data`].
//!
//! The tables come from the executable: `tools gen submarine-tables` reads
//! the data section and runs the module's initialisation code to recover
//! the tables that code builds from immediate operands.
//!
//! # Units
//!
//! Map positions use map units of 64 world units; the game shifts them left
//! by 18 bits into Q12 world units (`64 * 4096 = 1 << 18`). Angles use
//! `0x1000` units per turn. World Y points down.

/// Holds the player start of a mission.
#[derive(Debug)]
pub(crate) struct PlayerStart {
    /// Position in map units.
    pub position: [i32; 3],
    /// Hull points.
    pub hull: i32,
    /// Pitch, yaw and roll in angle units.
    pub angles: [i16; 3],
    /// Speed scale in 1/16: each speed step multiplies by `scale / 16`.
    pub speed_scale: i32,
    /// Camera preset index into [`crate::data::CAMERA_PRESETS`].
    pub camera: i32,
    /// Model index into [`crate::data::MODELS`].
    pub model: i32,
}

/// Holds the mission header that every mission uses.
///
/// The executable carries a header per mission, but the module reads the
/// header of the data section for every mission.
#[derive(Debug)]
pub(crate) struct MissionHeader {
    /// Time limit in 1/60 second ticks.
    pub time_limit: i32,
    /// Offset added to every height digit of the map, `0..=15`.
    pub height_offset: i32,
    /// Lowest Y the player reaches, in map units.
    pub floor: i32,
    /// Number of mines the module scatters over the map.
    pub mine_count: i32,
    /// Speed of player torpedoes in Q12 world units per tick.
    pub player_torpedo_speed: i32,
    /// Speed of enemy torpedoes in Q12 world units per tick.
    pub enemy_torpedo_speed: i32,
    /// Player start.
    pub player: PlayerStart,
}

/// Holds the start of an enemy submarine.
#[derive(Debug)]
pub(crate) struct EnemyStart {
    /// Position in map units.
    pub position: [i32; 3],
    /// Hull points.
    pub hull: i32,
    /// Pitch, yaw and roll in angle units.
    pub angles: [i16; 3],
    /// Speed in Q12 world units per tick.
    pub speed: i32,
    /// Speed the enemy approaches.
    pub target_speed: i32,
    /// Whether the slot holds an enemy that moves at the start.
    pub active: bool,
    /// Model index into [`crate::data::MODELS`].
    pub model: i32,
    /// First path node index.
    pub node: i32,
}

/// Holds a path node of a mission.
#[derive(Debug)]
pub(crate) struct PathNode {
    /// Position in map units.
    pub position: [i32; 3],
    /// Next node index.
    pub next: i32,
}

/// Holds the arrival distance and speed of a path node slot.
///
/// The module keeps these values in its working path array and never
/// replaces them per mission.
#[derive(Debug)]
pub(crate) struct PathParameters {
    /// Distance in world units below which an enemy takes the next node.
    pub radius: i32,
    /// Target speed an enemy takes at the node.
    pub speed: i32,
}

/// Holds a mission: the map, the enemies and the enemy path.
#[derive(Debug)]
pub(crate) struct Mission {
    /// Height digit per map cell, rows from north to south; the module adds
    /// [`MissionHeader::height_offset`].
    pub heights: [[u8; 64]; 64],
    /// Enemy starts; slots with flag `0` stay empty.
    pub enemies: [EnemyStart; 12],
    /// Path nodes.
    pub path: [PathNode; 128],
}

/// Holds a flat-shaded model.
#[derive(Debug)]
pub(crate) struct Model {
    /// Vertices in world units.
    pub vertices: &'static [[i16; 3]],
    /// Triangles as vertex indices.
    pub triangles: &'static [[u8; 3]],
    /// Vertex colors per triangle: `0x00BBGGRR`.
    pub colors: &'static [[u32; 3]],
}

/// Holds a camera preset.
#[derive(Debug)]
pub(crate) struct CameraPreset {
    /// Camera pitch, yaw and roll relative to the submarine in angle units.
    pub angles: [i32; 3],
    /// Distance behind the submarine in world units.
    pub distance: i32,
    /// Focal length in pixels.
    pub focal_length: i32,
    /// Whether the camera follows the submarine tilt.
    pub follow_tilt: i32,
    /// Whether the camera looks backwards.
    pub rear: i32,
    /// Sideways torpedo tube offset.
    pub tube_side: i32,
    /// Upward torpedo tube offset.
    pub tube_up: i32,
    /// Lock-on distance in world units.
    pub lock_range: i32,
    /// Sonar pulse width in world units.
    pub pulse_width: i32,
    /// Sonar pulse growth per tick in world units.
    pub pulse_speed: i32,
}

/// Names the texture and blend of a HUD sprite.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SpriteSheet {
    /// `hud.tex`, half-alpha additive.
    Hud,
    /// `hud.tex`, opaque.
    HudOpaque,
    /// `hud.tex`, half-alpha additive, drawn after [`Self::Hud`].
    HudLate,
    /// `text.tex`, half-alpha additive.
    Text,
    /// `text.tex`, opaque.
    TextOpaque,
}

/// Holds the HUD records and the text groups of a language.
///
/// Text groups are a first record and a record count. Each language shows
/// other words, so these indices differ per language.
#[derive(Debug)]
pub(crate) struct HudLanguage {
    /// HUD sprite records at start.
    pub sprites: &'static [HudSprite],
    /// Pause menu labels.
    pub pause_menu: (usize, usize),
    /// First of the pause menu cursor and its two option labels.
    pub pause_cursor: usize,
    /// Pause text without options.
    pub pause_text: (usize, usize),
    /// Mission success text.
    pub success_text: (usize, usize),
    /// Mission failure text.
    pub failure_text: (usize, usize),
    /// First record and count of the time-up text, shown with overlay bit `0x20`.
    pub time_up_text: (usize, usize),
    /// Enemy tally text.
    pub tally_text: (usize, usize),
    /// First record and count of the score text, shown with overlay bit `0x80`.
    pub score_text: (usize, usize),
    /// First warning record: collision, mine, lock-on and torpedo.
    pub warnings: usize,
    /// Records of the sunk enemy count: tens and ones.
    pub sunk_digits: [usize; 2],
    /// Records of the enemy count: tens and ones.
    pub enemy_digits: [usize; 2],
    /// Record of the first of five score digits.
    pub first_score_digit: usize,
}

/// Holds a HUD sprite record.
///
/// Positions are pixels of the 640 by 480 frame relative to `(320, 270)`.
/// Texture coordinates are texels of the 256 by 256 sheet.
#[derive(Debug, Clone)]
pub(crate) struct HudSprite {
    /// Position of the top-left corner.
    pub position: [i16; 2],
    /// Size in pixels.
    pub size: [i16; 2],
    /// Texture coordinate of the top-left corner.
    pub uv: [i16; 2],
    /// Palette of the sheet.
    pub palette: i16,
    /// Corner colors `0xAARRGGBB`: top-left, bottom-left, top-right, bottom-right.
    pub colors: [u32; 4],
    /// Sheet and blend.
    pub sheet: SpriteSheet,
}
