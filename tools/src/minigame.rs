//! Groups the minigame commands.
//!
//! `bike`, `chocobo`, `coaster`, `condor` and `snowboard` print the course tables of their minigame
//! and parse every model, animation and texture member of its archive.

use crate::data::DataPath;

use anyhow::{Context, Result};
use clap::{Args, Subcommand};
use lifestream_formats::{
    minigame::{
        bike::{BikeCourse, BikeData},
        chocobo::{ChocoboCourse, ChocoboData},
        coaster::CoasterData,
        condor::{CondorCamera, CondorData, CondorWalkmesh},
    },
    Parsable, A, HRC, LGP, P, RSD, TEX, TIM, TMD,
};
use std::path::PathBuf;

/// Commands of the group.
#[derive(Subcommand)]
pub enum Command {
    /// Prints the bike course tables and parses every member of `high-us.lgp`.
    Bike(BikeOptions),
    /// Prints the chocobo race courses and parses every member of `chocobo.lgp`.
    Chocobo(ChocoboOptions),
    /// Prints the Speed Square ride tables and parses every member of `coaster.lgp`.
    Coaster(CoasterOptions),
    /// Prints the Fort Condor tables and parses every member of `condor.lgp`.
    Condor(CondorOptions),
    /// Prints the snowboard TMD summaries and parses every member of `snowboard-us.lgp`.
    Snowboard(SnowboardOptions),
}

/// Options of the snowboard command.
#[derive(Args)]
pub struct SnowboardOptions {
    /// Snowboard archive; defaults to `minigame/snowboard-us.lgp` under the data path.
    #[arg(long)]
    archive: Option<PathBuf>,
}

/// Options of the condor command.
#[derive(Args)]
pub struct CondorOptions {
    /// Fort Condor archive; defaults to `minigame/condor.lgp` under the data path.
    #[arg(long)]
    archive: Option<PathBuf>,
    /// Prints every unit type, path, script and wave record.
    #[arg(long)]
    verbose: bool,
}

/// Options of the coaster command.
#[derive(Args)]
pub struct CoasterOptions {
    /// Speed Square archive; defaults to `minigame/coaster.lgp` under the data path.
    #[arg(long)]
    archive: Option<PathBuf>,
}

/// Options of the chocobo command.
#[derive(Args)]
pub struct ChocoboOptions {
    /// Chocobo archive; defaults to `minigame/chocobo.lgp` under the data path.
    #[arg(long)]
    archive: Option<PathBuf>,
}

/// Options of the bike command.
#[derive(Args)]
pub struct BikeOptions {
    /// Bike archive; defaults to `minigame/high-us.lgp` under the data path.
    #[arg(long)]
    archive: Option<PathBuf>,
    /// Prints every segment, event and lane record.
    #[arg(long)]
    verbose: bool,
}

impl Command {
    /// Runs the selected command.
    pub fn run(self, data: &DataPath) -> Result<()> {
        match self {
            Self::Bike(options) => bike(options, data),
            Self::Chocobo(options) => chocobo(options, data),
            Self::Coaster(options) => coaster(options, data),
            Self::Condor(options) => condor(options, data),
            Self::Snowboard(options) => snowboard(options, data),
        }
    }
}

/// Prints the course tables and parses the archive members.
fn bike(options: BikeOptions, data: &DataPath) -> Result<()> {
    let path = options
        .archive
        .unwrap_or_else(|| data.data_path.join("minigame/high-us.lgp"));
    let lgp = LGP::from_path(&path).with_context(|| format!("cannot open {}", path.display()))?;
    let courses = BikeData::parse(&lgp.get("aaaa.adr")?, &lgp.get("baaa.bin")?)?;
    print_course("story", &courses.story, options.verbose);
    print_course("G-Bike", &courses.g_bike, options.verbose);
    for (index, path) in courses.paths.iter().enumerate() {
        println!("path {index}: {} points", path.points.len());
    }
    parse_members(&lgp)
}

/// Prints the chocobo courses and parses the archive members.
fn chocobo(options: ChocoboOptions, data: &DataPath) -> Result<()> {
    let path = options
        .archive
        .unwrap_or_else(|| data.data_path.join("minigame/chocobo.lgp"));
    let lgp = LGP::from_path(&path).with_context(|| format!("cannot open {}", path.display()))?;
    let courses = ChocoboData::parse(&lgp.get("chocobo.wat")?)?;
    print_chocobo_course("long", &courses.long);
    print_chocobo_course("short", &courses.short);
    parse_members(&lgp)
}

/// Prints the Speed Square table sizes and parses the archive members.
fn coaster(options: CoasterOptions, data: &DataPath) -> Result<()> {
    let path = options
        .archive
        .unwrap_or_else(|| data.data_path.join("minigame/coaster.lgp"));
    let lgp = LGP::from_path(&path).with_context(|| format!("cannot open {}", path.display()))?;
    let ride = CoasterData::parse(&lgp.get("xbinadr.bin")?, &lgp.get("xbin.bin")?)?;
    println!(
        "{} models, {} triangles, rails of {} and {} points, {} rotations",
        ride.models.len(),
        ride.triangles.len(),
        ride.rails[0].len(),
        ride.rails[1].len(),
        ride.rotations.len()
    );
    println!(
        "{} world add steps, {} world remove steps, {} rail add steps, {} rail remove steps",
        ride.world_add.len(),
        ride.world_remove.len(),
        ride.rail_add.len(),
        ride.rail_remove.len()
    );
    println!(
        "{} paths, {} spawn steps, {} spawn records",
        ride.paths.len(),
        ride.spawn_counts.len(),
        ride.spawns.len()
    );
    parse_members(&lgp)
}

/// Prints the Fort Condor table sizes and parses the archive members.
fn condor(options: CondorOptions, data: &DataPath) -> Result<()> {
    let path = options
        .archive
        .unwrap_or_else(|| data.data_path.join("minigame/condor.lgp"));
    let lgp = LGP::from_path(&path).with_context(|| format!("cannot open {}", path.display()))?;
    let tables = CondorData::parse(&lgp.get("data.bin")?)?;
    let walkmesh = CondorWalkmesh::parse(&lgp.get("id.bin")?, &lgp.get("vert.bin")?)?;
    let camera = CondorCamera::parse(&lgp.get("camera.bin")?)?;
    let scripts = tables.animations.iter().flatten().flatten().count();
    println!(
        "{} unit types, {} paths, {scripts} animation scripts, {} start units, waves {:?}",
        tables.unit_types.len(),
        tables.paths.len(),
        tables.start_units.len(),
        tables.waves.iter().map(Vec::len).collect::<Vec<_>>()
    );
    println!(
        "{} walkmesh triangles, camera focal length {}, repair amount {}",
        walkmesh.triangles.len(),
        camera.focal_length,
        tables.repair_amount
    );
    if options.verbose {
        for (index, unit_type) in tables.unit_types.iter().enumerate() {
            println!("  type {index}: {unit_type:?}");
        }
        for (index, path) in tables.paths.iter().enumerate() {
            println!("  path {index}: {path:?}");
        }
        for (index, scripts) in tables.animations.iter().enumerate() {
            println!("  animations {index}: {scripts:?}");
        }
        println!("  start units: {:?}", tables.start_units);
        for (battle, wave) in tables.waves.iter().enumerate() {
            println!("  battle {battle}: {wave:?}");
        }
    }
    for member in ["ehelp.tim", "ehelp1.tim"] {
        let tim = TIM::from_bytes(&lgp.get(member)?).with_context(|| member.to_string())?;
        tim.decode_rgba(0).with_context(|| member.to_string())?;
        println!("{member}: {} by {} pixels", tim.width, tim.height);
    }
    parse_members(&lgp)
}

/// Prints the TMD summaries and parses the archive members.
fn snowboard(options: SnowboardOptions, data: &DataPath) -> Result<()> {
    let path = options
        .archive
        .unwrap_or_else(|| data.data_path.join("minigame/snowboard-us.lgp"));
    let lgp = LGP::from_path(&path).with_context(|| format!("cannot open {}", path.display()))?;
    for member in ["for_ev.tmd", "for_gs.tmd"] {
        let tmd = TMD::from_bytes(&lgp.get(member)?).with_context(|| member.to_string())?;
        let primitives: usize = tmd
            .objects
            .iter()
            .map(|object| object.primitives.len())
            .sum();
        let vertices: usize = tmd.objects.iter().map(|object| object.vertices.len()).sum();
        println!(
            "{member}: {} objects, {vertices} vertices, {primitives} primitives",
            tmd.objects.len()
        );
    }
    parse_members(&lgp)
}

/// Prints the section sizes of a chocobo course.
fn print_chocobo_course(name: &str, course: &ChocoboCourse) {
    println!(
        "{name}: {} waypoints, {} visibility groups, {} sky triangles, {} triangles, {} quads, {} sprites",
        course.waypoints.len(),
        course.groups.len(),
        course.sky.len(),
        course.triangles.len(),
        course.quads.len(),
        course.sprites.len()
    );
}

/// Parses every model, animation and texture member of an archive.
fn parse_members(lgp: &LGP) -> Result<()> {
    let mut parsed = 0;
    for member in lgp.file_list() {
        let bytes = lgp.get(member)?;
        let extension = member.rsplit('.').next().unwrap_or("");
        let result = match extension {
            "hrc" => HRC::from_bytes(&bytes).map(|_| ()),
            "rsd" => RSD::from_bytes(&bytes).map(|_| ()),
            "p" => P::from_bytes(&bytes).map(|_| ()),
            "a" => A::from_bytes(&bytes).map(|_| ()),
            "tex" => TEX::from_bytes(&bytes).map(|_| ()),
            "tmd" => TMD::from_bytes(&bytes).map(|_| ()),
            _ => continue,
        };
        result.with_context(|| format!("member {member} does not parse"))?;
        parsed += 1;
    }
    println!("parsed {parsed} model, animation and texture members");
    Ok(())
}

/// Prints a course summary and, if requested, every record.
fn print_course(name: &str, course: &BikeCourse, verbose: bool) {
    let slices: u32 = course
        .segments
        .iter()
        .map(|segment| u32::from(segment.length))
        .sum();
    println!(
        "{name}: {} segments ({slices} slices), {} style patterns, {} scenery patterns, {} events",
        course.segments.len(),
        course.style_patterns.len(),
        course.scenery_patterns.len(),
        course.events.len()
    );
    if !verbose {
        return;
    }
    for segment in &course.segments {
        println!("  segment {segment:?}");
    }
    for event in &course.events {
        println!("  event {event:?}");
    }
    for (lane, records) in course.scenery_lanes.iter().enumerate() {
        println!("  lane {lane}: {} records", records.len());
    }
}
