//! Generates the world map regions and exits of the randomizer logic from the terrain.
//!
//! The command reads the surface terrain through the VFS at the stage of
//! `randomizer/data/world.toml` and the underwater map of the submarine,
//! floods them per travel mode and writes
//! `randomizer/data/world.generated.toml`: the start region, land regions,
//! vehicle and chocobo networks, the exits with their rules, the field side
//! exits of the entrances and the encounter areas per region. The randomizer
//! definition loads the file next to `regions.toml`. The graph does not
//! depend on the start region; vehicle placements and the farm exit are
//! inputs.
//!
//! From the regions with random encounters and the fields that
//! `regions.toml` lists per region, [`enemies`] writes
//! `randomizer/data/enemies.generated.toml`: the formations of the random
//! encounters with their enemies, slot kinds and regions, and
//! `randomizer/data/locations/enemies.generated.toml`: drops, steals and Morph rewards
//! grouped by enemy name. `tools randomizer build` runs [`check`] on
//! the three files.
//!
//! | Mode | Action |
//! | --- | --- |
//! | default | Writes the generated files |
//! | `--check` | Fails when a generated file differs from a new generation |
//! | `--explain` | Also prints an example stop and landing for every network exit and the enemies without a source |
//! | `--triangles` | Also prints the plain triangle edge flood on foot and how the footprint changes it |
//!
//! # Footprints
//!
//! The world map accepts a position when the centre and four probes at 200
//! units (350 for the Tiny Bronco) lie on terrain of the travel mode. The
//! [`grid`] samples these probes every 64 units, so a gap narrower than a
//! footprint stays closed. [`triangles`] reports the plain edge flood for
//! comparison.

mod encounters;
mod enemies;
mod flood;
mod gates;
mod graph;
mod grid;
mod input;
mod network;
mod reveal;
mod surface;
mod triangles;
mod trigger;
mod write;

use crate::data::DataPath;
use enemies::Enemies;
use graph::WorldGraph;
use grid::Grid;
use input::WorldInput;
use network::Underwater;
use surface::Surface;

use anyhow::{bail, Context, Result};
use clap::Args;
use lifestream_formats::world::terrain::stage::TerrainStage;
use lifestream_randomizer_logic::definition::FILES;
use lifestream_vfs::{Language, STEAM, VFS};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Default input file.
const INPUT: &str = "randomizer/data/world.toml";
/// Default generated file.
const OUTPUT: &str = "randomizer/data/world.generated.toml";
/// Regions file, whose regions list their fields.
const REGIONS: &str = "randomizer/data/regions.toml";
/// Generated enemies file.
const ENEMIES: &str = "randomizer/data/enemies.generated.toml";
/// Generated enemy locations file.
const ENEMY_LOCATIONS: &str = "randomizer/data/locations/enemies.generated.toml";

/// World command line arguments.
#[derive(Args)]
pub struct Options {
    /// Hand-written input file.
    #[arg(long, default_value = INPUT)]
    input: PathBuf,
    /// Generated file.
    #[arg(long, default_value = OUTPUT)]
    output: PathBuf,
    /// Regions file, whose regions list their fields.
    #[arg(long, default_value = REGIONS)]
    regions: PathBuf,
    /// Generated enemies file.
    #[arg(long, default_value = ENEMIES)]
    enemies: PathBuf,
    /// Generated enemy locations file.
    #[arg(long, default_value = ENEMY_LOCATIONS)]
    enemy_locations: PathBuf,
    /// Fails when a generated file is out of date instead of writing it.
    #[arg(long)]
    check: bool,
    /// Prints the plain triangle edge flood on foot.
    #[arg(long)]
    triangles: bool,
    /// Prints an example stop and landing for every network exit and the
    /// enemies without a source.
    #[arg(long)]
    explain: bool,
}

/// Generates or checks the world graph and the enemies.
pub fn run(args: Options, data: &DataPath) -> Result<()> {
    let (input, surface, grid, underwater) = load(&args.input, data)?;
    let graph = graph::build(&input, &surface, &grid, &underwater)?;
    for note in &graph.notes {
        eprintln!("{note}");
    }
    if args.explain {
        for example in &graph.examples {
            println!("{example}");
        }
    }
    if args.triangles {
        triangles::report(&input, &surface, &grid)?;
    }
    // The scene and field data that the enemies read are the same in every
    // language.
    let vfs = VFS::localized(&data.data_path, &STEAM, Language::En)?;
    let enemies = enemies::collect(&vfs, &input, &graph.random, &args.regions)?;
    if args.explain {
        enemies.explain();
    }
    let [world, formations, locations] = generate(&input, &graph, &enemies)?;
    let files = [
        (&args.output, world),
        (&args.enemies, formations),
        (&args.enemy_locations, locations),
    ];
    for (path, text) in &files {
        if args.check {
            compare_file(path, text)?;
            println!("{} is up to date", path.display());
        } else {
            fs::write(path, text).with_context(|| format!("cannot write {}", path.display()))?;
            println!("wrote {}", path.display());
        }
    }
    if !args.check {
        println!("{} regions", graph.regions.len());
    }
    Ok(())
}

/// Fails when a default generated file or the copy embedded in the
/// definition differs from a new generation of the default inputs.
///
/// `vfs` is the localized data set that supplies the scene and field data.
pub fn check(data: &DataPath, vfs: &VFS) -> Result<()> {
    let (input, surface, grid, underwater) = load(Path::new(INPUT), data)?;
    let graph = graph::build(&input, &surface, &grid, &underwater)?;
    let enemies = enemies::collect(vfs, &input, &graph.random, Path::new(REGIONS))?;
    let [world, formations, locations] = generate(&input, &graph, &enemies)?;
    for (path, text) in [
        (OUTPUT, world),
        (ENEMIES, formations),
        (ENEMY_LOCATIONS, locations),
    ] {
        compare_file(Path::new(path), &text)?;
        let embedded = FILES
            .iter()
            .find(|(file, _)| path.strip_prefix("randomizer/data/") == Some(*file))
            .map(|(_, text)| *text)
            .with_context(|| format!("the definition embeds no {path}"))?;
        if embedded != text {
            bail!("the definition embeds an old {path}; build the tools again");
        }
    }
    Ok(())
}

/// Returns the texts of the generated world, formations and enemy locations
/// files.
///
/// A first pass without character needs gives the definition that
/// [`gates::analyze`] reaches with; the second pass writes the pool rules of
/// the formations and the enemy locations.
fn generate(input: &WorldInput, graph: &WorldGraph, enemies: &Enemies) -> Result<[String; 3]> {
    let world = write::to_toml(graph, input);
    let draft = [
        ("world.generated.toml", world.as_str()),
        (
            "enemies.generated.toml",
            &enemies.to_toml(input, &BTreeMap::new()),
        ),
        (
            "locations/enemies.generated.toml",
            &enemies.locations_toml(input, &BTreeMap::new())?,
        ),
    ];
    let gates = gates::analyze(&draft)?;
    Ok([
        world,
        enemies.to_toml(input, &gates.formations),
        enemies.locations_toml(input, &gates.locations)?,
    ])
}

/// Reads the input and samples the surface terrain of its stage and the
/// underwater map.
fn load(path: &Path, data: &DataPath) -> Result<(WorldInput, Surface, Grid, Underwater)> {
    let input = WorldInput::load(path)?;
    let surface = Surface::load(
        data,
        TerrainStage::from_raw(input.stage),
        &input.base_blocks,
    )?;
    let grid = Grid::build(&surface)?;
    eprintln!("grid nodes: {}", grid.nodes.len());
    let below = Surface::load_underwater(data)?;
    let underwater = Underwater {
        grid: Grid::build(&below)?,
        surface: below,
    };
    Ok((input, surface, grid, underwater))
}

/// Fails when a generated file differs from the given text.
fn compare_file(path: &Path, text: &str) -> Result<()> {
    let current =
        fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    if current != text {
        bail!(
            "{} is out of date; run `tools randomizer world`",
            path.display()
        );
    }
    Ok(())
}
