//! Native saves and autosave snapshots encode memory-owned state.
//!
//! Loading validates data before replacing memory. Restoration preserves saved
//! bytes; gameplay preparation is an explicit host operation. Filesystem access
//! and destination activation belong to callers.

pub mod autosave;
pub(crate) mod config_serde;
pub(crate) mod extension;
pub(crate) mod language_text;
mod native_capture;
pub(crate) mod native_view;
pub(crate) mod pc_save;
#[cfg(test)]
mod pc_save_tests;
pub(crate) mod savemap_snapshot;
pub(crate) mod snapshot;
