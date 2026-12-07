//! Prints the battle configuration, cameras and enemy slots of formations.
//!
//! The command reads `scene.bin` through the VFS. For each selected formation
//! it prints the battle location (stage), the chained formation, the arena
//! rounds, the escape counter and flags, the layout, the pre-battle camera,
//! the four camera poses and the occupied enemy slots with their names.

use crate::data::DataPath;

use lifestream_formats::Scene;
use lifestream_vfs::VFSPath;

use anyhow::{Context, Result};
use clap::Args;

/// Selects the formations to print.
#[derive(Args)]
pub struct Options {
    /// Formation ids, 0 to 1023.
    #[arg(required = true)]
    formations: Vec<u16>,
}

/// Prints the selected formations.
pub fn run(args: Options, data: &DataPath) -> Result<()> {
    let vfs = data.vfs()?;
    let scene = vfs.get_parsed::<Scene>(&VFSPath::from("ff7/data/lang-en/battle/scene.bin"))?;
    for formation in args.formations {
        let collection = scene
            .battle_collections
            .get(usize::from(formation / 4))
            .with_context(|| format!("formation {formation} has no collection"))?;
        let slot = usize::from(formation % 4);
        let config = collection
            .battle_configs
            .get(slot)
            .context("missing battle configuration")?;
        println!(
            "formation {formation}: stage {:?} next {:?} arena {:?} escape counter {} escapable {} victory pose {} preemptive {} layout {:?} pre-battle camera {}",
            config.location_id,
            config.next_battle_id,
            config.next_battle_arena_ids,
            config.escape_counter,
            config.escapable,
            config.victory_pose,
            config.preemptive_allowed,
            config.layout,
            config.camera_id_pre_battle,
        );
        if let Some(cameras) = collection.camera_data.get(slot) {
            for (index, pose) in cameras.poses.iter().enumerate() {
                println!(
                    "  camera {index}: position ({}, {}, {}) focus ({}, {}, {})",
                    pose.position.x,
                    pose.position.y,
                    pose.position.z,
                    pose.focus.x,
                    pose.focus.y,
                    pose.focus.z
                );
            }
        }
        for enemy in collection.formations.get(slot).into_iter().flatten() {
            let Some(id) = enemy.enemy_id else {
                continue;
            };
            let name = collection
                .enemy_ids
                .iter()
                .position(|other| *other == id)
                .and_then(|index| collection.enemy_data.get(index))
                .map(|data| data.name.to_string())
                .unwrap_or_default();
            println!(
                "  enemy {id} {name}: position ({}, {}, {}) row {} visible {} targetable {} main script {}",
                enemy.position.x,
                enemy.position.y,
                enemy.position.z,
                enemy.row,
                enemy.visible,
                enemy.targetable,
                enemy.main_script_active,
            );
        }
    }
    Ok(())
}
