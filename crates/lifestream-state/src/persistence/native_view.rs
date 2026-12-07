//! Native-save presentation and resume requests describe saved state.
//!
//! Browsers consume preview data independently of gameplay restoration. Hosts
//! resolve resume requests against their supported runtimes and assets.

use lifestream_formats::{SavePreview, WindowCornerColors};

/// Contains saved presentation and integrity independently of gameplay state.
#[derive(Debug, Clone)]
pub struct PcSavePreview {
    /// Saved labels, portraits, vitals, gil, and time owned by the slot.
    pub values: SavePreview,
    /// Saved RGB corner colors used only for this preview's windows.
    pub colors: WindowCornerColors,
    /// Whether the slot payload matches its stored checksum.
    pub checksum_valid: bool,
}

/// Describes the destination requested by a native save.
#[derive(Debug, Clone, Copy)]
pub enum NativeResumeDestination {
    /// Module 0 or 1 resumes a field, with zero normalized to the field module.
    Field {
        /// Saved zero-based maplist identity.
        map_id: u16,
        /// Saved X position in field units.
        x: i16,
        /// Saved Y position in field units.
        y: i16,
        /// Saved zero-based walkmesh triangle, used only when movement is enabled.
        triangle: u16,
        /// Saved facing in 256 units per full turn.
        direction: u8,
    },
    /// Module 3 resumes the world family encoded in the persistent world snapshot.
    World,
    /// A module without an implemented native resume path.
    Unsupported {
        /// Raw saved module request outside the supported field and world modules.
        module: u16,
    },
}
