//! Groups the field data commands.

mod akao_scan;
mod debug;
mod music;
mod text_scan;
mod tile_overlap;

use crate::data::DataPath;

use anyhow::Result;
use clap::Subcommand;

/// Commands of the group.
#[derive(Subcommand)]
pub enum Command {
    /// Reports AKAO block layout across every field in `flevel.lgp`.
    AkaoScan(akao_scan::Options),
    /// Prints field metadata, walkmesh, encounters or model lighting, or exports background layers and tiles.
    Debug(debug::Options),
    /// Prints layer 1 background tiles that share a screen position side by side.
    TileOverlap(tile_overlap::Options),
    /// Lists or changes field AKAO song identifiers in `flevel.lgp`.
    Music(music::Options),
    /// Scans field dialogs and kernel text for extended character codes `0xFA` through `0xFD`.
    TextScan(text_scan::Options),
}

impl Command {
    /// Runs the selected command.
    pub fn run(self, data: &DataPath) -> Result<()> {
        match self {
            Self::AkaoScan(options) => akao_scan::run(options, data),
            Self::Debug(options) => debug::run(options, data),
            Self::TileOverlap(options) => tile_overlap::run(options, data),
            Self::Music(options) => music::run(options, data),
            Self::TextScan(options) => text_scan::run(options, data),
        }
    }
}
