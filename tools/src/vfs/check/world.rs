//! Checks world resource structure and reports corpus measurements.
//!
//! This utility consumes production parsers. Measurements describe the selected
//! data set without imposing vanilla resource counts on modded installations.
//! Terrain files and tables also pass a lossless roundtrip: their writers must
//! give the stock bytes back.

use super::compare;
use super::report::CheckOutcome;

use anyhow::{bail, ensure, Context, Result};
use lifestream_formats::world::events::WorldEventRecord;
use lifestream_formats::world::field_destination::WorldFieldDestination;
use lifestream_formats::{
    Parsable, WorldAngleTable, WorldEncounters, WorldEvents, WorldFieldDestinations, WorldMessages,
    WorldTerrainBootstrap, WorldTerrainMap, WorldTextureAnimationFile, WorldTextureAnimations,
};
use lifestream_vfs::{VFSPath, VFS};

/// Recognizes world terrain and script extensions.
pub(super) fn matches_extension(extension: &str) -> bool {
    WorldTerrainMap::is_supported_file_extension(extension)
        || WorldTerrainBootstrap::is_supported_file_extension(extension)
        || WorldEvents::is_supported_file_extension(extension)
}

/// Recognizes auxiliary world resources without claiming other binary tables.
pub(super) fn matches_name(filename: &str) -> bool {
    WorldAngleTable::is_supported_file_name(filename)
        || WorldEncounters::is_supported_file_name(filename)
        || WorldFieldDestinations::is_supported_file_name(filename)
        || WorldMessages::is_supported_file_name(filename)
        || WorldTextureAnimations::is_supported_file_name(filename)
}

/// Reports a world inspection failure through the ordinary compatibility summary.
pub(super) fn check(vfs: &VFS, path: &VFSPath) -> CheckOutcome {
    match inspect(vfs, path) {
        Ok(()) => CheckOutcome::Passed,
        Err(error) => CheckOutcome::Failed(error),
    }
}

/// Parses the selected resource and checks relationships available in this VFS.
fn inspect(vfs: &VFS, path: &VFSPath) -> Result<()> {
    let name = path.filename();
    let extension = path.extension();
    if WorldTerrainMap::is_supported_file_extension(extension) {
        let map = vfs.get_parsed::<WorldTerrainMap>(path)?;
        compare(&vfs.get(path)?, &map.to_bytes()?)?;
        let mut triangles = 0;
        let mut vertices = 0;
        for mesh in map.blocks.iter().flat_map(|block| &block.meshes) {
            triangles += mesh.triangles.len();
            vertices += mesh.positions.len();
        }
        println!(
            "{name}: {} blocks, {} meshes, {triangles} triangles, {vertices} vertices",
            map.blocks.len(),
            map.blocks.len() * 16
        );
    } else if WorldTerrainBootstrap::is_supported_file_extension(extension) {
        let bot = vfs.get_parsed::<WorldTerrainBootstrap>(path)?;
        compare(&vfs.get(path)?, &bot.to_bytes()?)?;
        let (prefix, _) = path.as_str().rsplit_once('.').context("BOT extension")?;
        let map_path = VFSPath::from(format!("{prefix}.map"));
        if vfs.file_exists(&map_path) {
            let map = vfs.get_parsed::<WorldTerrainMap>(&map_path)?;
            for (packet, blocks) in bot.packets.iter().enumerate() {
                for (index, block) in blocks.iter().enumerate() {
                    ensure!(
                        map.blocks.contains(block),
                        "{name} packet {packet}, block {index} has no decoded MAP match"
                    );
                }
            }
            println!(
                "{name}: {} packets; all blocks match MAP geometry and attributes",
                bot.packets.len()
            );
        } else {
            println!(
                "{name}: {} packets; companion MAP unavailable for comparison",
                bot.packets.len()
            );
        }
    } else if WorldEvents::is_supported_file_extension(extension) {
        let events = vfs.get_parsed::<WorldEvents>(path)?;
        let active = events
            .directory
            .iter()
            .filter(|record| matches!(record, WorldEventRecord::Event { entry: Some(_), .. }))
            .count();
        println!(
            "{name}: {active} active directory entries, {} retained code words",
            events.words.len()
        );
    } else if WorldTextureAnimations::is_supported_file_name(name) {
        let animations = vfs.get_parsed::<WorldTextureAnimations>(path)?;
        let stock = vfs.get(path)?;
        compare(
            &stock,
            &WorldTextureAnimationFile::from_bytes(&stock)?.to_bytes()?,
        )?;
        let frames: usize = animations
            .entries
            .iter()
            .map(|entry| usize::from(entry.frame_count.get()))
            .sum();
        println!(
            "{name}: {} sequences, {frames} frames",
            animations.entries.len()
        );
        for (index, entry) in animations.entries.iter().enumerate() {
            println!(
                "  sequence {index}: {} frames, {} timer ticks per frame",
                entry.frame_count, entry.clock_divisor
            );
        }
    } else if WorldFieldDestinations::is_supported_file_name(name) {
        let destinations = vfs.get_parsed::<WorldFieldDestinations>(path)?;
        compare(&vfs.get(path)?, &destinations.to_bytes()?)?;
        let destination = WorldFieldDestination::try_from(0x0100)?;
        let placement = destinations
            .resolve(&destination)
            .context("first field destination")?;
        println!("{name}: 64 destination pairs; first field {}, position ({}, {}), triangle {}, facing {}",
            placement.field, placement.x, placement.y, placement.triangle, placement.facing);
    } else if WorldEncounters::is_supported_file_name(name) {
        let encounters = vfs.get_parsed::<WorldEncounters>(path)?;
        compare(&vfs.get(path)?, &encounters.to_bytes()?)?;
        let enabled = encounters
            .areas
            .iter()
            .flatten()
            .filter(|table| table.enabled())
            .count();
        println!(
            "{name}: {} Yuffie thresholds, {} chocobo ratings, {enabled}/64 enabled tables",
            encounters.yuffie.len(),
            encounters.chocobo.len()
        );
        println!("  table slots: 6 normal, 2 alternate, 1 party-dependent, 1 alternate, 4 chocobo");
    } else if WorldAngleTable::is_supported_file_name(name) {
        let table = vfs.get_parsed::<WorldAngleTable>(path)?;
        compare(&vfs.get(path)?, &WorldAngleTable::generate().to_bytes()?)?;
        for index in [0, 256, 511] {
            let angle = table.angles.get(index).context("angle inspection index")?;
            println!("{name}: sample {index} = {angle} native angle units");
        }
    } else if WorldMessages::is_supported_file_name(name) {
        let messages = vfs.get_parsed::<WorldMessages>(path)?;
        println!(
            "{name}: {} decoded messages, {} source bytes",
            messages.messages.len(),
            messages.source.len()
        );
    } else {
        bail!("unrecognized world resource {}", path.as_str());
    }
    Ok(())
}
