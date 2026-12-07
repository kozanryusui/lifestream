//! Defines world camera intent in native angle and distance units.
//!
//! The host applies requests synchronously and advances camera state only in its
//! scheduled simulation phase. Interpolated render transforms are not query state.

use anyhow::{bail, Result};

/// Selects the world camera's scripted framing and movement axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CameraMode {
    /// Mode 0 uses distant framing and fixed world axes.
    Distant,
    /// Mode 1 uses close framing and fixed world axes.
    Fixed,
    /// Mode 2 rotates input around camera yaw.
    Rotating,
    /// Mode 3 uses flight framing.
    Flight,
}

impl CameraMode {
    /// Decodes the low two camera mode bits.
    pub fn from_raw(raw: u8) -> Result<Self> {
        Ok(match raw {
            0 => Self::Distant,
            1 => Self::Fixed,
            2 => Self::Rotating,
            3 => Self::Flight,
            _ => bail!("camera mode outside 0..=3"),
        })
    }

    /// Encodes the camera mode for a script query or world save.
    pub fn to_raw(&self) -> u8 {
        match self {
            Self::Distant => 0,
            Self::Fixed => 1,
            Self::Rotating => 2,
            Self::Flight => 3,
        }
    }
}

/// Selects the script-visible navigation overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MinimapMode {
    /// Mode 0 displays the compact map.
    Compact,
    /// Mode 1 displays the expanded map.
    Expanded,
    /// Mode 2 hides the map.
    Hidden,
    /// Mode 3 hides the map with a distinct saved selector.
    HiddenAlternate,
}

impl MinimapMode {
    /// Decodes the two navigation mode bits.
    pub fn from_raw(raw: u8) -> Result<Self> {
        Ok(match raw {
            0 => Self::Compact,
            1 => Self::Expanded,
            2 => Self::Hidden,
            3 => Self::HiddenAlternate,
            _ => bail!("minimap mode outside 0..=3"),
        })
    }

    /// Encodes the navigation mode for a script query or world save.
    pub fn to_raw(&self) -> u8 {
        match self {
            Self::Compact => 0,
            Self::Expanded => 1,
            Self::Hidden => 2,
            Self::HiddenAlternate => 3,
        }
    }
}

/// Selects scripted camera target automation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CameraAutomation {
    /// Selector 0 follows ground-mode defaults.
    Follow,
    /// Selector 1 advances manual pitch and distance targets.
    Manual,
    /// Selector 2 freezes targets and smoothing.
    Frozen,
}

impl CameraAutomation {
    /// Decodes a script automation selector.
    pub fn from_raw(raw: i32) -> Result<Self> {
        Ok(match raw {
            0 => Self::Follow,
            1 => Self::Manual,
            2 => Self::Frozen,
            _ => bail!("camera automation outside 0..=2"),
        })
    }
}

/// Selects a camera operation and its converted arguments.
#[derive(Debug, Clone)]
pub enum CameraCommand {
    /// Sets camera and minimap modes from the low four script bits.
    Modes {
        /// Selected world camera mode.
        camera: CameraMode,
        /// Selected navigation overlay mode.
        minimap: MinimapMode,
    },
    /// Selects manual update behavior, initializing defaults for mode 1.
    Automation(
        /// Script-selected automation behavior.
        CameraAutomation,
    ),
    /// Sets target yaw and optionally snaps the current yaw.
    Yaw {
        /// Native heading units in 0..0x1000.
        angle: u16,
        /// Whether current yaw changes together with its target.
        snap: bool,
    },
    /// Sets the yaw increment applied per world tick.
    YawStep(
        /// Signed native heading units per world tick.
        i32,
    ),
    /// Sets the tilt increment applied per world tick.
    TiltStep(
        /// Signed native tilt units per world tick.
        i32,
    ),
    /// Sets the camera-distance increment applied per world tick.
    DistanceStep(
        /// Signed native world units per world tick.
        i32,
    ),
    /// Enables shake whose offsets consume the world RNG stream.
    Shake(
        /// Whether the world camera-shake latch is enabled.
        bool,
    ),
}
