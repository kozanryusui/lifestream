//! Groups the commands that survey game data for the randomizer.
//!
//! The commands print reports for the randomizer survey. They read game data
//! or save files and write nothing back.

mod apworld;
mod build;
mod compare;
mod generate;
mod graph;
mod patch;
mod reach;
mod refresh;
mod scan;
mod sites;
mod terrain;
mod timeline;
mod world;

use crate::data::DataPath;

use anyhow::Result;
use clap::Subcommand;

/// Commands of the group.
#[derive(Subcommand)]
pub enum Command {
    /// Lists reward, party, battle and shop sites of all field scripts with their guarding conditions.
    Scan(scan::Options),
    /// Prints game moment, field and inventory changes across autosaves in time order.
    Timeline(timeline::Options),
    /// Prints field connections from gateways and map jumps with their guarding conditions.
    Graph(graph::Options),
    /// Compares the field scripts of two data sets per entity: same bytes, other operands or other opcodes.
    Compare(compare::Options),
    /// Applies field patch files to the data set, prints fingerprints, reward dialogs and the patched code.
    Patch(patch::Options),
    /// Validates the randomizer definition against the data set and writes its JSON for the APWorld.
    Build(build::Options),
    /// Packs the Archipelago world and the definition JSON into a `.apworld` file.
    Apworld(apworld::Options),
    /// Generates seeds over default and random option sets and reports failures and unbeatable placements.
    Generate(generate::Options),
    /// Prints the locations that the logic reaches with an item set, for comparison with the APWorld.
    Reach(reach::Options),
    /// Builds the game, regenerates the world, checks the definition and
    /// generation, packs the APWorld and installs it for Archipelago.
    Refresh(refresh::Options),
    /// Lists the terrain triangles of a world map mesh with their centers in world units.
    Terrain(terrain::Options),
    /// Generates the world map regions and exits of the logic from the terrain, or checks or compares them.
    World(world::Options),
}

impl Command {
    /// Runs the selected command.
    pub fn run(self, data: &DataPath) -> Result<()> {
        match self {
            Self::Scan(options) => scan::run(options, data),
            Self::Timeline(options) => timeline::run(options, data),
            Self::Graph(options) => graph::run(options, data),
            Self::Compare(options) => compare::run(options, data),
            Self::Patch(options) => patch::run(options, data),
            Self::Build(options) => build::run(options, data),
            Self::Apworld(options) => apworld::run(options),
            Self::Generate(options) => generate::run(options),
            Self::Reach(options) => reach::run(options),
            Self::Refresh(options) => refresh::run(options, data),
            Self::Terrain(options) => terrain::run(options, data),
            Self::World(options) => world::run(options, data),
        }
    }
}
