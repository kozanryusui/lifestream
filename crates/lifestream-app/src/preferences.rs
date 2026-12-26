//! Application preferences own audio levels, physical input bindings, graphics settings and the stream API access.
//!
//! Startup loads a user configuration file. Independent audio, input and
//! graphics consumers read these values; save slots do not replace them.
//! Changes are persisted after frame systems finish through [`publish_file`].
//! Missing graphics settings load their [`GraphicsPreferences::default`] values.

use crate::player_input::{InputButtonBinding, InputButtonConfig};
use crate::publication::{publish_file, Publication};
use crate::user_dirs;

use anyhow::Context;
use bevy::prelude::{App, DetectChanges, Last, Message, Real, Res, ResMut, Resource, Time};
use lifestream_vfs::Language;
use log::warn;
use serde::{Deserialize, Serialize};
use std::{fs, io::Write, path::PathBuf, time::Duration};

/// Owns application settings edited by Config and Options and consumed until process exit.
#[derive(Resource, Debug, Clone, Serialize, Deserialize)]
pub struct Preferences {
    /// Music gain in percent; loaded values are clamped to `0..=100`.
    pub music_volume: u8,
    /// Sound-effect gain in percent; loaded values are clamped to `0..=100`.
    pub effects_volume: u8,
    /// Whether the input consumer uses custom bindings instead of defaults.
    pub custom_controller: bool,
    /// Custom physical bindings retained even while defaults are selected.
    pub bindings: Vec<InputButtonBinding>,
    /// Window and anti-aliasing settings that the graphics consumers apply.
    #[serde(default)]
    pub graphics: GraphicsPreferences,
    /// Language that the next scene change applies when the data root holds it.
    #[serde(default)]
    pub language: Language,
    /// Game installation of the last successful start.
    ///
    /// The VFS loader writes it after a successful load and tries it when the
    /// command line names no game path.
    #[serde(default)]
    pub game_path: Option<PathBuf>,
    /// Local server for stream tools.
    #[serde(default)]
    pub stream_api: StreamApiPreferences,
}

impl Default for Preferences {
    /// Starts with full application gain, the default physical bindings and default graphics.
    fn default() -> Self {
        Self {
            music_volume: 100,
            effects_volume: 100,
            custom_controller: false,
            bindings: InputButtonConfig::default().buttons,
            graphics: GraphicsPreferences::default(),
            language: Language::default(),
            game_path: None,
            stream_api: StreamApiPreferences::default(),
        }
    }
}

/// Stores the settings of the stream API server.
///
/// The API plugin starts, stops and moves the server when they change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct StreamApiPreferences {
    /// What connected programs can do.
    pub access: StreamApiAccess,
    /// TCP port on the local computer. Options does not show it.
    pub port: u16,
}

impl Default for StreamApiPreferences {
    /// Starts without a server.
    fn default() -> Self {
        Self {
            access: StreamApiAccess::Off,
            port: 7778,
        }
    }
}

/// Selects what programs can do through the stream API.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StreamApiAccess {
    /// No server runs.
    Off,
    /// Programs read the game state and events.
    ReadOnly,
    /// Programs also request actions.
    Actions,
}

impl StreamApiAccess {
    /// Every value in the order of the Options row.
    pub const ALL: [Self; 3] = [Self::Off, Self::ReadOnly, Self::Actions];
}

/// Asks the API plugin to copy the access token of the stream API to the clipboard.
///
/// Options writes it, so the token never shows on the screen.
#[derive(Message, Debug, Clone)]
pub struct CopyStreamApiToken;

/// Stores the window presentation and multisampling the player selected in Options.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GraphicsPreferences {
    /// Window presentation on the desktop.
    pub display: DisplayMode,
    /// Aspect ratio of the window area that shows the game; the rest of the window is black.
    pub aspect_ratio: AspectRatio,
    /// Windowed size in physical pixels.
    ///
    /// Loading clamps both dimensions to `1..=`[`Resolution::MAX`]. Borderless
    /// fullscreen ignores the value but keeps it for a return to windowed mode.
    pub resolution: Resolution,
    /// Multisampling of the window cameras.
    ///
    /// Graphics consumers fall back to 4x samples when the GPU does not support the selection.
    pub anti_aliasing: AntiAliasing,
    /// Limit of the drawn frames per second.
    pub frame_rate: FrameRate,
}

impl Default for GraphicsPreferences {
    /// Starts windowed at 1280 by 960 physical pixels in 4:3 with 2x multisampling and no frame limit.
    fn default() -> Self {
        Self {
            display: DisplayMode::Windowed,
            aspect_ratio: AspectRatio::Standard,
            resolution: Resolution::new(1280, 960),
            anti_aliasing: AntiAliasing::X2,
            frame_rate: FrameRate::Unlimited,
        }
    }
}

/// Stores a window size in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Resolution {
    /// Width in physical pixels.
    pub width: u32,
    /// Height in physical pixels.
    pub height: u32,
}

impl Resolution {
    /// Largest width and height that loading accepts, in physical pixels.
    pub const MAX: u32 = 16384;

    /// Returns the resolution of `width` by `height` physical pixels.
    pub const fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }
}

/// Selects the aspect ratio of the window area that shows the game.
///
/// | Variant | Ratio | Windowed resolutions |
/// | --- | --- | --- |
/// | [`Standard`](Self::Standard) | 4:3 | 640x480 to 2048x1536 |
/// | [`Wide16x10`](Self::Wide16x10) | 16:10 | 1280x800 to 2560x1600 |
/// | [`Wide16x9`](Self::Wide16x9) | 16:9 | 1280x720 to 3840x2160 |
/// | [`Ultrawide21x9`](Self::Ultrawide21x9) | 64:27, sold as 21:9 | 2560x1080 to 5120x2160 |
/// | [`Ultrawide32x9`](Self::Ultrawide32x9) | 32:9 | 3840x1080 and 5120x1440 |
/// | [`Monitor`](Self::Monitor) | Ratio of the window | Consumer-defined |
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AspectRatio {
    /// 4:3, the ratio of the original game.
    Standard,
    /// 16:10.
    Wide16x10,
    /// 16:9.
    Wide16x9,
    /// 64:27, the ratio of 2560 by 1080 ultrawide monitors.
    Ultrawide21x9,
    /// 32:9.
    Ultrawide32x9,
    /// Uses the whole window, so the game area follows the monitor in borderless mode.
    Monitor,
}

impl AspectRatio {
    /// Ratios in the order that Options shows them.
    pub const ALL: [Self; 6] = [
        Self::Standard,
        Self::Wide16x10,
        Self::Wide16x9,
        Self::Ultrawide21x9,
        Self::Ultrawide32x9,
        Self::Monitor,
    ];

    /// Returns width and height of the ratio, or `None` for [`AspectRatio::Monitor`].
    pub fn ratio(&self) -> Option<(u32, u32)> {
        match self {
            Self::Standard => Some((4, 3)),
            Self::Wide16x10 => Some((16, 10)),
            Self::Wide16x9 => Some((16, 9)),
            Self::Ultrawide21x9 => Some((64, 27)),
            Self::Ultrawide32x9 => Some((32, 9)),
            Self::Monitor => None,
        }
    }

    /// Returns the windowed resolutions of the ratio in ascending size.
    ///
    /// Every entry has the exact ratio. [`AspectRatio::Monitor`] returns no entries.
    pub fn resolutions(&self) -> &'static [Resolution] {
        match self {
            Self::Standard => &[
                Resolution {
                    width: 640,
                    height: 480,
                },
                Resolution {
                    width: 800,
                    height: 600,
                },
                Resolution {
                    width: 960,
                    height: 720,
                },
                Resolution {
                    width: 1024,
                    height: 768,
                },
                Resolution {
                    width: 1280,
                    height: 960,
                },
                Resolution {
                    width: 1400,
                    height: 1050,
                },
                Resolution {
                    width: 1600,
                    height: 1200,
                },
                Resolution {
                    width: 2048,
                    height: 1536,
                },
            ],
            Self::Wide16x10 => &[
                Resolution {
                    width: 1280,
                    height: 800,
                },
                Resolution {
                    width: 1440,
                    height: 900,
                },
                Resolution {
                    width: 1680,
                    height: 1050,
                },
                Resolution {
                    width: 1920,
                    height: 1200,
                },
                Resolution {
                    width: 2560,
                    height: 1600,
                },
            ],
            Self::Wide16x9 => &[
                Resolution {
                    width: 1280,
                    height: 720,
                },
                Resolution {
                    width: 1600,
                    height: 900,
                },
                Resolution {
                    width: 1920,
                    height: 1080,
                },
                Resolution {
                    width: 2560,
                    height: 1440,
                },
                Resolution {
                    width: 3200,
                    height: 1800,
                },
                Resolution {
                    width: 3840,
                    height: 2160,
                },
            ],
            Self::Ultrawide21x9 => &[
                Resolution {
                    width: 2560,
                    height: 1080,
                },
                Resolution {
                    width: 3840,
                    height: 1620,
                },
                Resolution {
                    width: 5120,
                    height: 2160,
                },
            ],
            Self::Ultrawide32x9 => &[
                Resolution {
                    width: 3840,
                    height: 1080,
                },
                Resolution {
                    width: 5120,
                    height: 1440,
                },
            ],
            Self::Monitor => &[],
        }
    }
}

/// Selects how the game window covers the desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DisplayMode {
    /// Decorated window with the size of [`GraphicsPreferences::resolution`].
    Windowed,
    /// Undecorated window that covers its current monitor at the desktop resolution.
    Borderless,
}

/// Selects the multisample count of the window cameras.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AntiAliasing {
    /// One sample per pixel.
    Off,
    /// Two samples per pixel.
    X2,
    /// Four samples per pixel; every GPU supports this count.
    X4,
    /// Eight samples per pixel.
    X8,
}

impl AntiAliasing {
    /// Levels in ascending sample count.
    pub const ALL: [Self; 4] = [Self::Off, Self::X2, Self::X4, Self::X8];

    /// Returns the samples per pixel.
    pub fn samples(&self) -> u32 {
        match self {
            Self::Off => 1,
            Self::X2 => 2,
            Self::X4 => 4,
            Self::X8 => 8,
        }
    }
}

/// Selects the limit of the drawn frames per second.
///
/// The limit changes only how often the window shows a new picture. Game logic
/// keeps its fixed tick rate with either value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FrameRate {
    /// Draws as often as the display synchronization allows.
    Unlimited,
    /// Draws 15 frames per second in battles before the result screen and 30 frames per second elsewhere.
    Original,
}

/// Retains the preference path and last successful encoding for write suppression.
#[derive(Resource)]
struct PreferenceFile {
    /// User-owned configuration destination resolved during plugin registration.
    path: PathBuf,
    /// Last loaded or written JSON bytes; failures leave this value unchanged.
    saved: Vec<u8>,
    /// Whether edits still await publication; failures retain this latch.
    pending: bool,
    /// Earliest retry time in real elapsed seconds, owned by preference persistence.
    retry_after: Duration,
}

/// Loads preferences and registers persistence after all frame consumers.
pub fn register(app: &mut App) {
    let directory = user_dirs::config_dir().unwrap_or_else(|| {
        warn!("No user configuration directory is set; preferences use ./lifestream");
        PathBuf::from("lifestream")
    });
    let path = directory.join("preferences.json");
    let mut preferences = match fs::read(&path) {
        Ok(bytes) => match serde_json::from_slice::<Preferences>(&bytes) {
            Ok(value) => value,
            Err(error) => {
                warn!("Cannot read preferences {}: {error}", path.display());
                Preferences::default()
            }
        },
        Err(error) => {
            if error.kind() != std::io::ErrorKind::NotFound {
                warn!("Cannot read preferences {}: {error}", path.display());
            }
            Preferences::default()
        }
    };
    preferences.music_volume = preferences.music_volume.min(100);
    preferences.effects_volume = preferences.effects_volume.min(100);
    let resolution = &mut preferences.graphics.resolution;
    resolution.width = resolution.width.clamp(1, Resolution::MAX);
    resolution.height = resolution.height.clamp(1, Resolution::MAX);
    // Actions without a binding, such as those newer than the file, get their defaults.
    let mut missing = InputButtonConfig::default().buttons;
    missing.retain(|default| {
        preferences
            .bindings
            .iter()
            .all(|binding| binding.target != default.target)
    });
    preferences.bindings.extend(missing);
    let saved = match serde_json::to_vec_pretty(&preferences) {
        Ok(bytes) => bytes,
        Err(error) => {
            warn!("Cannot encode initial preferences: {error}");
            Vec::new()
        }
    };
    app.add_message::<CopyStreamApiToken>()
        .insert_resource(preferences)
        .insert_resource(PreferenceFile {
            path,
            saved,
            pending: false,
            retry_after: Duration::ZERO,
        })
        .add_systems(Last, persist);
}

/// Persists edited settings in Last and retries failures at most once per real second.
fn persist(preferences: Res<Preferences>, mut file: ResMut<PreferenceFile>, time: Res<Time<Real>>) {
    if preferences.is_changed() {
        file.pending = true;
    }
    if !file.pending || time.elapsed() < file.retry_after {
        return;
    }
    file.retry_after = time.elapsed() + Duration::from_secs(1);
    let bytes = match serde_json::to_vec_pretty(&*preferences) {
        Ok(bytes) => bytes,
        Err(error) => {
            warn!("Cannot encode preferences: {error}");
            return;
        }
    };
    if bytes == file.saved {
        file.pending = false;
        return;
    }
    let Some(parent) = file.path.parent() else {
        return;
    };
    let result = fs::create_dir_all(parent)
        .context("create preferences directory")
        .and_then(|()| {
            publish_file(&file.path, Publication::Replace, |output| {
                Ok(output.write_all(&bytes)?)
            })
        });
    match result {
        Ok(()) => {
            file.saved = bytes;
            file.pending = false;
        }
        Err(error) => warn!("Cannot save preferences {}: {error}", file.path.display()),
    }
}
